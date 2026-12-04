import { createHash } from 'node:crypto';
import { constants } from 'node:fs';
import { copyFile, mkdir, open, readdir, writeFile } from 'node:fs/promises';
import path from 'node:path';
import { pathToFileURL } from 'node:url';

const platforms = {
  'linux-x64': ['.deb', '.AppImage'],
  'windows-x64': ['.exe'],
  'macos-arm64': ['.dmg'],
  'macos-x64': ['.dmg'],
};

async function filesUnder(directory) {
  const files = [];
  for (const item of await readdir(directory, { withFileTypes: true })) {
    const file = path.join(directory, item.name);
    if (item.isDirectory()) files.push(...await filesUnder(file));
    else if (item.isFile()) files.push(file);
    else throw new Error(`Unsupported artifact entry: ${file}`);
  }
  return files;
}

function requireIdentity({ sha, tag }) {
  if (!/^[0-9a-f]{40}$/.test(sha || '')) throw new Error('A full source commit SHA is required');
  if (!/^v(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)$/.test(tag || '')) throw new Error('A stable version tag is required');
}

const installerName = (tag, platform, extension) => `BlockchainKit-${tag}-${platform}${extension}`;

async function openAsset(file) {
  // Do not follow a replaced entry or block on a substituted FIFO.
  const handle = await open(file, constants.O_RDONLY | constants.O_NOFOLLOW | constants.O_NONBLOCK);
  try {
    const info = await handle.stat();
    if (!info.isFile()) throw new Error(`Expected a regular release asset: ${file}`);
    return handle;
  } catch (error) {
    await handle.close();
    throw error;
  }
}

async function assetInfo(file) {
  const handle = await openAsset(file);
  try {
    const hash = createHash('sha256');
    let size = 0;
    for await (const chunk of handle.createReadStream({ autoClose: false })) {
      hash.update(chunk);
      size += chunk.length;
    }
    if (size === 0) throw new Error(`Expected a nonempty regular release asset: ${file}`);
    return { size, digest: `sha256:${hash.digest('hex')}` };
  } finally {
    await handle.close();
  }
}

export async function readReleaseAsset(file, expected) {
  const handle = await openAsset(file);
  try {
    const data = await handle.readFile();
    if (data.length === 0) throw new Error(`Expected a nonempty regular release asset: ${file}`);
    const digest = `sha256:${createHash('sha256').update(data).digest('hex')}`;
    if (expected && (data.length !== expected.size || digest !== expected.digest)) {
      throw new Error(`Release asset changed after validation: ${file}`);
    }
    return { data, size: data.length, digest };
  } finally {
    await handle.close();
  }
}

export async function validateAssets(directory, { sha, tag }) {
  requireIdentity({ sha, tag });
  const installers = Object.entries(platforms).flatMap(([platform, extensions]) =>
    extensions.map(extension => installerName(tag, platform, extension))).sort();
  const names = [...installers, 'SHA256SUMS', 'SOURCE.json'].sort();
  const entries = await readdir(directory, { withFileTypes: true });
  if (entries.some(entry => !entry.isFile()) || JSON.stringify(entries.map(entry => entry.name).sort()) !== JSON.stringify(names)) {
    throw new Error('Exactly five regular installer files, SHA256SUMS and SOURCE.json are required');
  }
  const source = await readReleaseAsset(path.join(directory, 'SOURCE.json'));
  const identity = JSON.parse(source.data.toString('utf8'));
  if (identity?.tag !== tag || identity?.sha !== sha) throw new Error('Release assets do not match the requested source and tag');
  const sums = await readReleaseAsset(path.join(directory, 'SHA256SUMS'));
  const records = new Map();
  const text = sums.data.toString('utf8');
  // Match the exact sha256sum format emitted by assembleAssets, including its final newline.
  for (const line of text.slice(0, -1).split('\n')) {
    const match = /^([0-9a-f]{64})  (.+)$/.exec(line);
    if (!text.endsWith('\n') || !match || !installers.includes(match[2]) || records.has(match[2])) {
      throw new Error('Malformed or unexpected SHA256SUMS record');
    }
    records.set(match[2], `sha256:${match[1]}`);
  }
  if (records.size !== installers.length) throw new Error('SHA256SUMS must cover exactly five installers');
  const assets = new Map();
  for (const name of names) {
    const info = name === 'SOURCE.json' ? source : name === 'SHA256SUMS' ? sums : await assetInfo(path.join(directory, name));
    if (records.has(name) && records.get(name) !== info.digest) throw new Error(`Checksum mismatch for ${name}`);
    assets.set(name, { size: info.size, digest: info.digest });
  }
  return assets;
}

export async function assembleAssets(input, output, { sha, tag }) {
  requireIdentity({ sha, tag });
  const expected = Object.keys(platforms).map(platform => `installers-${sha}-${platform}`).sort();
  const entries = await readdir(input, { withFileTypes: true });
  if (entries.some(entry => !entry.isDirectory()) || JSON.stringify(entries.map(entry => entry.name).sort()) !== JSON.stringify(expected)) {
    throw new Error('Exactly the four source-matched platform artifacts are required');
  }
  const plan = [];
  for (const [platform, extensions] of Object.entries(platforms)) {
    const files = await filesUnder(path.join(input, `installers-${sha}-${platform}`));
    for (const extension of extensions) {
      const matching = files.filter(file => file.endsWith(extension));
      if (matching.length !== 1) throw new Error(`Expected exactly one ${extension} installer for ${platform}`);
      plan.push({ source: matching[0], name: installerName(tag, platform, extension) });
    }
    if (files.length !== extensions.length) throw new Error(`Unexpected installer files for ${platform}`);
  }
  // Never merge a new release into an old output directory.
  await mkdir(output);
  const sums = [];
  for (const item of plan.sort((a, b) => a.name.localeCompare(b.name, 'en'))) {
    const destination = path.join(output, item.name);
    await copyFile(item.source, destination);
    sums.push(`${(await assetInfo(destination)).digest.slice('sha256:'.length)}  ${item.name}`);
  }
  await writeFile(path.join(output, 'SHA256SUMS'), `${sums.join('\n')}\n`);
  await writeFile(path.join(output, 'SOURCE.json'), `${JSON.stringify({ tag, sha }, null, 2)}\n`);
  return plan.map(item => item.name);
}

if (process.argv[1] && import.meta.url === pathToFileURL(path.resolve(process.argv[1])).href) {
  const [input, output, ...extra] = process.argv.slice(2);
  try {
    if (!input || !output || extra.length) throw new Error('Usage: node scripts/release-assets.mjs INPUT OUTPUT');
    const names = await assembleAssets(input, output, { sha: process.env.SOURCE_SHA, tag: process.env.RELEASE_TAG });
    console.log(`Prepared ${names.length} installers, SHA256SUMS and SOURCE.json`);
  } catch (error) {
    console.error(error.message);
    process.exitCode = 1;
  }
}
