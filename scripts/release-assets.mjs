import { createHash } from 'node:crypto';
import { createReadStream } from 'node:fs';
import { copyFile, mkdir, readdir, writeFile } from 'node:fs/promises';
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

async function sha256(file) {
  const hash = createHash('sha256');
  for await (const chunk of createReadStream(file)) hash.update(chunk);
  return hash.digest('hex');
}

export async function assembleAssets(input, output, { sha, tag }) {
  if (!/^[0-9a-f]{40}$/.test(sha || '')) throw new Error('A full source commit SHA is required');
  if (!/^v(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)$/.test(tag || '')) throw new Error('A stable version tag is required');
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
      plan.push({ source: matching[0], name: `BlockchainKit-${tag}-${platform}${extension}` });
    }
    if (files.length !== extensions.length) throw new Error(`Unexpected installer files for ${platform}`);
  }
  // Never merge a new release into an old output directory.
  await mkdir(output);
  const sums = [];
  for (const item of plan.sort((a, b) => a.name.localeCompare(b.name, 'en'))) {
    const destination = path.join(output, item.name);
    await copyFile(item.source, destination);
    sums.push(`${await sha256(destination)}  ${item.name}`);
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
