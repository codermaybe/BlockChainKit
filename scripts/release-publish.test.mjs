import { test } from 'node:test';
import assert from 'node:assert/strict';
import { mkdtemp, mkdir, readFile, readdir, rm, writeFile } from 'node:fs/promises';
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
  const state = { reference: undefined, release: undefined, assets: [], nextId: 1, failUpload: false, afterUpload: undefined };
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
          assert.equal(state.reference, undefined, 'existing tags must not be recreated');
          assert.equal(args.ref, `refs/tags/${tag}`);
          state.reference = { type: 'commit', sha: args.sha };
        },
      },
      repos: {
        listReleases: async () => ({ data: state.release ? [{ ...state.release }] : [] }),
        createRelease: async (args) => {
          assert.equal(args.draft, true, 'assets must be staged privately');
          state.release = { ...args, id: 1, html_url: 'https://example.test/releases/1' };
          return { data: { ...state.release } };
        },
        getRelease: async () => ({ data: { ...state.release } }),
        listReleaseAssets: async () => ({ data: state.assets.map(asset => ({ ...asset })) }),
        deleteReleaseAsset: async ({ asset_id }) => {
          assert.equal(state.release.draft, true);
          state.assets = state.assets.filter(asset => asset.id !== asset_id);
        },
        uploadReleaseAsset: async ({ name, data }) => {
          assert.equal(state.release.draft, true);
          if (state.failUpload) throw new Error('Upload failed');
          const asset = { id: state.nextId++, name, data, state: 'uploaded', size: data.length };
          state.assets.push(asset);
          state.afterUpload?.(asset);
          return { data: asset };
        },
        updateRelease: async (args) => {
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

test('permission errors are not mistaken for an absent tag', async (t) => {
  const f = await fixture(t);
  f.github.rest.git.getRef = async () => { throw Object.assign(new Error('Forbidden'), { status: 403 }); };
  await assert.rejects(publishRelease(f), /Forbidden/);
  assert.equal(f.state.reference, undefined);
  assert.equal(f.state.release, undefined);
});
