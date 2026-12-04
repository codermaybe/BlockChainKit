import { readReleaseAsset, validateAssets } from './release-assets.mjs';
import path from 'node:path';

export function requireReleaseConfirmation(env = process.env) {
  if (env.GITHUB_REF !== 'refs/heads/main') throw new Error('Releases must run from main');
  if (!env.GITHUB_REPOSITORY_OWNER || env.GITHUB_ACTOR !== env.GITHUB_REPOSITORY_OWNER || env.GITHUB_TRIGGERING_ACTOR !== env.GITHUB_REPOSITORY_OWNER) {
    throw new Error('Only the repository owner may start or rerun a release');
  }
  if (env.RELEASE_CONFIRMED !== 'true') throw new Error('Confirm publication before running the release');
}

export async function inspectReleaseTarget({ github, repo, tag, sha }) {
  let reference;
  try {
    ({ data: reference } = await github.rest.git.getRef({ ...repo, ref: `tags/${tag}` }));
  } catch (error) {
    if (error.status !== 404) throw error;
  }
  if (reference) {
    let object = reference.object;
    while (object.type === 'tag') {
      const { data } = await github.rest.git.getTag({ ...repo, tag_sha: object.sha });
      object = data.object;
    }
    if (object.type !== 'commit' || object.sha !== sha) throw new Error('Release tag points to a different source commit; tags are never moved');
  }
  const releases = await github.paginate(github.rest.repos.listReleases, { ...repo, per_page: 100 });
  const matching = releases.filter(item => item.tag_name === tag);
  if (matching.length > 1) throw new Error('Multiple releases match this tag; resolve the ambiguous target before retrying');
  const [release] = matching;
  if (release && (!release.draft || release.prerelease)) throw new Error('Published releases and prereleases cannot be overwritten');
  if (release && !reference) throw new Error('Existing draft must have a tag matching the source commit');
  return { tagExists: Boolean(reference), release };
}

export async function publishRelease({ github, repo, tag, sha, directory }) {
  const assets = await validateAssets(directory, { sha, tag });
  let { tagExists, release } = await inspectReleaseTarget({ github, repo, tag, sha });
  if (!tagExists) await github.rest.git.createRef({ ...repo, ref: `refs/tags/${tag}`, sha });
  if (!release) {
    ({ data: release } = await github.rest.repos.createRelease({
      ...repo, tag_name: tag, target_commitish: sha, name: tag,
      draft: true, prerelease: false, generate_release_notes: true,
    }));
  }
  const releaseArgs = { ...repo, release_id: release.id };
  const requireDraft = async () => {
    const { data: current } = await github.rest.repos.getRelease(releaseArgs);
    if (!current.draft || current.prerelease || current.tag_name !== tag) throw new Error('Release changed during upload; refusing to modify it');
  };
  const existing = await github.paginate(github.rest.repos.listReleaseAssets, { ...releaseArgs, per_page: 100 });
  for (const asset of existing) {
    await requireDraft();
    await github.rest.repos.deleteReleaseAsset({ ...repo, asset_id: asset.id });
  }
  for (const [name, expected] of assets) {
    const { data } = await readReleaseAsset(path.join(directory, name), expected);
    await requireDraft();
    await github.rest.repos.uploadReleaseAsset({
      ...releaseArgs, name, data,
      headers: { 'content-type': 'application/octet-stream', 'content-length': data.length },
    });
  }
  const uploaded = await github.paginate(github.rest.repos.listReleaseAssets, { ...releaseArgs, per_page: 100 });
  if (uploaded.length !== assets.size || new Set(uploaded.map(asset => asset.name)).size !== assets.size || uploaded.some(asset => {
    const expected = assets.get(asset.name);
    return !expected || asset.state !== 'uploaded' || expected.size !== asset.size || (asset.digest !== null && asset.digest !== expected.digest);
  })) {
    throw new Error('Incomplete release assets; leaving the release unpublished');
  }
  const current = await inspectReleaseTarget({ github, repo, tag, sha });
  if (current.release?.id !== release.id) throw new Error('Release changed before publication');
  await requireDraft();
  const { data: published } = await github.rest.repos.updateRelease({
    ...releaseArgs, draft: false, make_latest: 'legacy',
  });
  return published;
}
