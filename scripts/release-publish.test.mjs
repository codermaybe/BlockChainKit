import { test } from 'node:test';
import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { mkdtemp, mkdir, readFile, readdir, rm, symlink, writeFile } from 'node:fs/promises';
import os from 'node:os';
import path from 'node:path';
import { assembleAssets } from './release-assets.mjs';
import { inspectReleaseTarget, publishRelease, requireReleaseConfirmation } from './release-publish.mjs';

const sha = 'a'.repeat(40);
const tag = 'v0.5.0';
const repo = { owner: 'owner', repo: 'toolkit' };
const confirmation = {
  GITHUB_REF: 'refs/heads/main', GITHUB_REPOSITORY_OWNER: 'owner',
  GITHUB_ACTOR: 'owner', GITHUB_TRIGGERING_ACTOR: 'owner', RELEASE_CONFIRMED: 'true',
};

async function fixture(t) {
  const root = await mkdtemp(path.join(os.tmpdir(), 'release-publish-'));
  t.after(() => rm(root, { recursive: true, force: true }));
  const input = path.join(root, 'installers');
  const directory = path.join(root, 'release-assets');
  for (const [platform, extensions] of Object.entries({
    'linux-x64': ['deb', 'AppImage'], 'windows-x64': ['exe'],
    'macos-arm64': ['dmg'], 'macos-x64': ['dmg'],
  })) {
    const folder = path.join(input, `installers-${sha}-${platform}`);
    await mkdir(folder, { recursive: true });
    for (const extension of extensions) await writeFile(path.join(folder, `app.${extension}`), `${platform}:${extension}`);
  }
  await assembleAssets(input, directory, { sha, tag });
  const state = { reference: undefined, release: undefined, assets: [], nextId: 1, writes: [], failUpload: false, afterUpload: undefined };
  const github = {
    paginate: async (method, args) => (await method(args)).data,
    rest: {
      git: {
        getRef: async () => {
          if (!state.reference) throw Object.assign(new Error('Not Found'), { status: 404 });
          return { data: { object: state.reference } };
        },
        getTag: async () => ({ data: { object: { type: 'commit', sha } } }),
        createRef: async (args) => {
          state.writes.push('createRef');
          assert.equal(state.reference, undefined, 'existing tags must not be recreated');
          assert.equal(args.ref, `refs/tags/${tag}`);
          state.reference = { type: 'commit', sha: args.sha };
        },
      },
      repos: {
        listReleases: async () => ({ data: state.release ? [{ ...state.release }] : [] }),
        createRelease: async (args) => {
          state.writes.push('createRelease');
          assert.equal(args.draft, true, 'assets must be staged privately');
          state.release = { ...args, id: 1, html_url: 'https://example.test/releases/1' };
          return { data: { ...state.release } };
        },
        getRelease: async () => ({ data: { ...state.release } }),
        listReleaseAssets: async () => ({ data: state.assets.map(asset => ({ ...asset })) }),
        deleteReleaseAsset: async ({ asset_id }) => {
          state.writes.push('deleteReleaseAsset');
          assert.equal(state.release.draft, true);
          state.assets = state.assets.filter(asset => asset.id !== asset_id);
        },
        uploadReleaseAsset: async ({ name, data }) => {
          state.writes.push('uploadReleaseAsset');
          assert.equal(state.release.draft, true);
          if (state.failUpload) throw new Error('Upload failed');
          const asset = { id: state.nextId++, name, data, state: 'uploaded', size: data.length, digest: `sha256:${createHash('sha256').update(data).digest('hex')}` };
          state.assets.push(asset);
          state.afterUpload?.(asset);
          return { data: asset };
        },
        updateRelease: async (args) => {
          state.writes.push('updateRelease');
          state.release = { ...state.release, ...args };
          return { data: { ...state.release } };
        },
      },
    },
  };
  return { state, github, repo, sha, tag, directory };
}

test('confirmation rejects other actors, rerun actors, branches and missing consent', () => {
  requireReleaseConfirmation(confirmation);
  for (const override of [
    { GITHUB_ACTOR: 'collaborator' }, { GITHUB_TRIGGERING_ACTOR: 'collaborator' },
    { GITHUB_REF: 'refs/heads/feature' }, { GITHUB_REF: 'refs/tags/v0.5.0' },
    { RELEASE_CONFIRMED: 'false' }, { RELEASE_CONFIRMED: undefined },
    { GITHUB_REPOSITORY_OWNER: undefined },
  ]) assert.throws(() => requireReleaseConfirmation({ ...confirmation, ...override }));
});

test('publishes the pinned commit with all installer bytes, checksums and source metadata', async (t) => {
  const f = await fixture(t);
  const release = await publishRelease(f);
  assert.equal(release.draft, false);
  assert.equal(release.prerelease, false);
  assert.equal(release.tag_name, tag);
  assert.equal(release.target_commitish, sha);
  assert.deepEqual(f.state.reference, { type: 'commit', sha });
  assert.deepEqual(f.state.assets.map(asset => asset.name).sort(), (await readdir(f.directory)).sort());
  for (const asset of f.state.assets) assert.deepEqual(asset.data, await readFile(path.join(f.directory, asset.name)));
});

test('published releases and tags pointing elsewhere are untouched', async (t) => {
  const f = await fixture(t);
  await publishRelease(f);
  const assets = [...f.state.assets];
  await assert.rejects(publishRelease(f), /cannot be overwritten/);
  assert.deepEqual(f.state.assets, assets);
  f.state.release = undefined;
  f.state.reference = { type: 'commit', sha: 'b'.repeat(40) };
  await assert.rejects(publishRelease(f), /different source/);
  assert.equal(f.state.release, undefined);
  assert.deepEqual(f.state.assets, assets);
});

test('upload failure stays unpublished and rerunning replaces the incomplete draft assets', async (t) => {
  const f = await fixture(t);
  f.state.afterUpload = () => { f.state.failUpload = true; };
  await assert.rejects(publishRelease(f), /Upload failed/);
  assert.equal(f.state.release.draft, true);
  assert.equal(f.state.assets.length, 1);
  const releaseId = f.state.release.id;
  f.state.assets.push({ id: f.state.nextId++, name: 'obsolete.exe', state: 'uploaded', size: 1 });
  f.state.failUpload = false;
  f.state.afterUpload = undefined;
  const published = await publishRelease(f);
  assert.equal(published.id, releaseId);
  assert.equal(published.draft, false);
  assert.deepEqual(f.state.assets.map(asset => asset.name).sort(), (await readdir(f.directory)).sort());
});

test('incomplete uploaded assets and a tag moved during upload prevent publication', async (t) => {
  const f = await fixture(t);
  f.state.afterUpload = asset => { asset.size += 1; };
  await assert.rejects(publishRelease(f), /Incomplete release assets/);
  assert.equal(f.state.release.draft, true);
  f.state.afterUpload = () => { f.state.reference = { type: 'commit', sha: 'b'.repeat(40) }; };
  await assert.rejects(publishRelease(f), /different source/);
  assert.equal(f.state.release.draft, true);
});

test('external publication during upload prevents further draft mutation', async (t) => {
  const f = await fixture(t);
  f.state.afterUpload = () => { f.state.release.draft = false; };
  await assert.rejects(publishRelease(f), /Release changed during upload/);
  assert.equal(f.state.assets.length, 1);
});

test('assets from another commit are rejected before creating a tag or release', async (t) => {
  const f = await fixture(t);
  await assert.rejects(publishRelease({ ...f, sha: 'b'.repeat(40) }), /assets do not match/);
  assert.equal(f.state.reference, undefined);
  assert.equal(f.state.release, undefined);
});

test('preflight accepts matching annotated tags but rejects prereleases and unbound drafts', async (t) => {
  const f = await fixture(t);
  f.state.reference = { type: 'tag', sha: 'c'.repeat(40) };
  assert.equal((await inspectReleaseTarget(f)).tagExists, true);
  f.state.release = { id: 1, tag_name: tag, draft: true, prerelease: true };
  await assert.rejects(inspectReleaseTarget(f), /cannot be overwritten/);
  f.state.release.prerelease = false;
  f.state.reference = undefined;
  await assert.rejects(inspectReleaseTarget(f), /draft must have a tag/);
});

test('duplicate tag releases cannot hide a published release or select an arbitrary draft', async t => {
  for (const drafts of [[true, true], [true, false], [false, true]]) {
    const f = await fixture(t);
    f.state.reference = { type: 'commit', sha };
    f.state.release = { id: 1, tag_name: tag, draft: true, prerelease: false };
    f.state.assets = [{ id: 1, name: 'keep.exe', state: 'uploaded', size: 4 }];
    const assets = [...f.state.assets];
    f.github.rest.repos.listReleases = async () => ({ data: drafts.map((draft, index) => ({
      id: index + 1, tag_name: tag, draft, prerelease: false,
    })) });
    await assert.rejects(inspectReleaseTarget(f), /Multiple releases match this tag/);
    await assert.rejects(publishRelease(f), /Multiple releases match this tag/);
    assert.deepEqual(f.state.writes, []);
    assert.deepEqual(f.state.assets, assets);
  }
});

test('permission errors are not mistaken for an absent tag', async (t) => {
  const f = await fixture(t);
  f.github.rest.git.getRef = async () => { throw Object.assign(new Error('Forbidden'), { status: 403 }); };
  await assert.rejects(publishRelease(f), /Forbidden/);
  assert.equal(f.state.reference, undefined);
  assert.equal(f.state.release, undefined);
});

const installer = `BlockchainKit-${tag}-linux-x64.deb`;

for (const [name, invalidate, error] of [
  ['same-size installer corruption', async directory => {
    const file = path.join(directory, installer);
    const bytes = await readFile(file);
    bytes[0] ^= 1;
    await writeFile(file, bytes);
  }, /Checksum mismatch/],
  ['missing installer', directory => rm(path.join(directory, installer)), /Exactly five/],
  ['extra installer', directory => writeFile(path.join(directory, 'unexpected.exe'), 'extra'), /Exactly five/],
  ['missing source metadata', directory => rm(path.join(directory, 'SOURCE.json')), /Exactly five/],
  ['missing checksum manifest', directory => rm(path.join(directory, 'SHA256SUMS')), /Exactly five/],
  ['missing checksum', async directory => {
    const file = path.join(directory, 'SHA256SUMS');
    await writeFile(file, (await readFile(file, 'utf8')).split('\n').slice(1).join('\n'));
  }, /cover exactly five/],
  ['extra checksum', async directory => {
    const file = path.join(directory, 'SHA256SUMS');
    await writeFile(file, `${await readFile(file, 'utf8')}${'a'.repeat(64)}  extra.exe\n`);
  }, /unexpected SHA256SUMS/],
  ['duplicate checksum', async directory => {
    const file = path.join(directory, 'SHA256SUMS');
    const text = await readFile(file, 'utf8');
    await writeFile(file, `${text}${text.split('\n')[0]}\n`);
  }, /unexpected SHA256SUMS/],
  ['malformed checksum', async directory => {
    const file = path.join(directory, 'SHA256SUMS');
    await writeFile(file, (await readFile(file, 'utf8')).replace(/^[a-f0-9]/, 'z'));
  }, /Malformed/],
  ['missing checksum terminator', async directory => {
    const file = path.join(directory, 'SHA256SUMS');
    await writeFile(file, (await readFile(file, 'utf8')).trimEnd());
  }, /Malformed/],
  ['malformed source', directory => writeFile(path.join(directory, 'SOURCE.json'), '{'), /JSON/],
  ['null source', directory => writeFile(path.join(directory, 'SOURCE.json'), 'null'), /assets do not match/],
  ['wrong source tag', directory => writeFile(path.join(directory, 'SOURCE.json'), JSON.stringify({ sha, tag: 'v0.5.1' })), /assets do not match/],
  ['wrong source commit', directory => writeFile(path.join(directory, 'SOURCE.json'), JSON.stringify({ tag, sha: 'b'.repeat(40) })), /assets do not match/],
  ['empty installer with matching checksum', async directory => {
    await writeFile(path.join(directory, installer), '');
    const file = path.join(directory, 'SHA256SUMS');
    await writeFile(file, (await readFile(file, 'utf8')).replace(new RegExp(`^[a-f0-9]{64}  ${installer.replaceAll('.', '\\.')}$`, 'm'), `${createHash('sha256').digest('hex')}  ${installer}`));
  }, /nonempty regular/],
  ['directory installer', async directory => {
    const file = path.join(directory, installer);
    await rm(file);
    await mkdir(file);
  }, /Exactly five/],
  ['symlink installer', async directory => {
    const file = path.join(directory, installer);
    const target = path.join(directory, '..', 'original.deb');
    await writeFile(target, await readFile(file));
    await rm(file);
    await symlink(target, file);
  }, /Exactly five/],
  ['symlink metadata', async directory => {
    const file = path.join(directory, 'SOURCE.json');
    const target = path.join(directory, '..', 'original.json');
    await writeFile(target, await readFile(file));
    await rm(file);
    await symlink(target, file);
  }, /Exactly five/],
]) {
  test(`${name} prevents all remote writes, including deletion of prior draft assets`, async t => {
    for (const existingDraft of [false, true]) {
      const f = await fixture(t);
      if (existingDraft) {
        f.state.reference = { type: 'commit', sha };
        f.state.release = { id: 1, tag_name: tag, draft: true, prerelease: false };
        f.state.assets = [{ id: 1, name: 'previous.exe', data: Buffer.from('keep'), state: 'uploaded', size: 4 }];
      }
      const reference = f.state.reference;
      const release = f.state.release;
      const assets = [...f.state.assets];
      await invalidate(f.directory);
      await assert.rejects(publishRelease(f), error);
      assert.deepEqual(f.state.writes, []);
      assert.deepEqual(f.state.assets, assets);
      assert.equal(f.state.reference, reference);
      assert.equal(f.state.release, release);
    }
  });
}

for (const [name, alter] of [
  ['same-size remote corruption', asset => { asset.digest = `sha256:${'0'.repeat(64)}`; }],
  ['malformed remote digest', asset => { asset.digest = 'sha512:unexpected'; }],
  ['missing remote digest field', asset => { delete asset.digest; }],
  ['unfinished upload', asset => { asset.state = 'starter'; }],
  ['open upload', asset => { asset.state = 'open'; }],
  ['missing upload', (_asset, state) => { state.assets.pop(); }],
  ['extra upload', (_asset, state) => { state.assets.push({ id: state.nextId++, name: 'foreign.exe', state: 'uploaded', size: 1 }); }],
]) {
  test(`${name} prevents publication`, async t => {
    const f = await fixture(t);
    f.state.afterUpload = asset => alter(asset, f.state);
    await assert.rejects(publishRelease(f), /Incomplete release assets/);
    assert.equal(f.state.release.draft, true);
    assert.equal(f.state.writes.includes('updateRelease'), false);
  });
}

test('documented nullable remote digests do not invent a hash or block a valid release', async t => {
  const f = await fixture(t);
  f.state.afterUpload = asset => { asset.digest = null; };
  assert.equal((await publishRelease(f)).draft, false);
});

test('installer replacement after preflight is rejected before upload', async t => {
  const f = await fixture(t);
  const createRelease = f.github.rest.repos.createRelease;
  f.github.rest.repos.createRelease = async args => {
    const result = await createRelease(args);
    const file = path.join(f.directory, installer);
    const bytes = await readFile(file);
    bytes[0] ^= 1;
    await writeFile(file, bytes);
    return result;
  };
  await assert.rejects(publishRelease(f), /changed after validation/);
  assert.equal(f.state.release.draft, true);
  assert.equal(f.state.assets.some(asset => asset.name === installer), false);
  assert.equal(f.state.writes.includes('updateRelease'), false);
});

test('symlink substitution after preflight is rejected without following its target', async t => {
  const f = await fixture(t);
  const createRelease = f.github.rest.repos.createRelease;
  f.github.rest.repos.createRelease = async args => {
    const result = await createRelease(args);
    const file = path.join(f.directory, installer);
    const target = path.join(f.directory, '..', 'replacement.deb');
    await writeFile(target, await readFile(file));
    await rm(file);
    await symlink(target, file);
    return result;
  };
  await assert.rejects(publishRelease(f), { code: 'ELOOP' });
  assert.equal(f.state.release.draft, true);
  assert.equal(f.state.assets.some(asset => asset.name === installer), false);
  assert.equal(f.state.writes.includes('updateRelease'), false);
});

test('external publication before deleting existing assets preserves those assets', async t => {
  const f = await fixture(t);
  f.state.reference = { type: 'commit', sha };
  f.state.release = { id: 1, tag_name: tag, draft: true, prerelease: false };
  f.state.assets = [{ id: 1, name: 'keep.exe', state: 'uploaded', size: 4 }];
  const assets = [...f.state.assets];
  f.github.rest.repos.listReleaseAssets = async () => {
    f.state.release.draft = false;
    return { data: f.state.assets.map(asset => ({ ...asset })) };
  };
  await assert.rejects(publishRelease(f), /Release changed during upload/);
  assert.deepEqual(f.state.assets, assets);
  assert.deepEqual(f.state.writes, []);
});

test('external publication just before the final update prevents publication writes', async t => {
  const f = await fixture(t);
  let inspections = 0;
  const listReleases = f.github.rest.repos.listReleases;
  f.github.rest.repos.listReleases = async () => {
    const result = await listReleases();
    if (++inspections === 2) f.state.release.draft = false;
    return result;
  };
  await assert.rejects(publishRelease(f), /Release changed during upload/);
  assert.equal(f.state.assets.length, 7);
  assert.equal(f.state.writes.includes('updateRelease'), false);
});
