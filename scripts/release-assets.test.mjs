import { test } from 'node:test';
import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { mkdtemp, mkdir, readFile, readdir, rm, symlink, writeFile } from 'node:fs/promises';
import os from 'node:os';
import path from 'node:path';
import { assembleAssets } from './release-assets.mjs';

const sha = 'a'.repeat(40);
const tag = 'v0.4.1';
async function fixture(run) {
  const root = await mkdtemp(path.join(os.tmpdir(), 'release-assets-'));
  const input = path.join(root, 'input');
  const output = path.join(root, 'output');
  await mkdir(input);
  const files = {
    'linux-x64': ['app.deb', 'app.AppImage'],
    'windows-x64': ['app.exe'],
    'macos-arm64': ['app.dmg'],
    'macos-x64': ['app.dmg'],
  };
  for (const [platform, names] of Object.entries(files)) {
    const directory = path.join(input, `installers-${sha}-${platform}`, 'nested');
    await mkdir(directory, { recursive: true });
    for (const name of names) await writeFile(path.join(directory, name), `${platform}:${name}`);
  }
  try { await run({ input, output }); } finally { await rm(root, { recursive: true, force: true }); }
}

test('all platform payloads survive flattening with distinct names and correct hashes', () => fixture(async ({ input, output }) => {
  const names = await assembleAssets(input, output, { sha, tag });
  assert.deepEqual(names, [
    'BlockchainKit-v0.4.1-linux-x64.AppImage',
    'BlockchainKit-v0.4.1-linux-x64.deb',
    'BlockchainKit-v0.4.1-macos-arm64.dmg',
    'BlockchainKit-v0.4.1-macos-x64.dmg',
    'BlockchainKit-v0.4.1-windows-x64.exe',
  ]);
  for (const platform of ['macos-arm64', 'macos-x64']) {
    assert.equal(await readFile(path.join(output, `BlockchainKit-${tag}-${platform}.dmg`), 'utf8'), `${platform}:app.dmg`);
  }
  for (const line of (await readFile(path.join(output, 'SHA256SUMS'), 'utf8')).trim().split('\n')) {
    const [sum, name] = line.split('  ');
    assert.equal(sum, createHash('sha256').update(await readFile(path.join(output, name))).digest('hex'));
  }
  assert.deepEqual(JSON.parse(await readFile(path.join(output, 'SOURCE.json'), 'utf8')), { tag, sha });
  await assert.rejects(assembleAssets(input, output, { sha, tag }), { code: 'EEXIST' });
}));

test('missing platform prevents staging a partial release', () => fixture(async ({ input, output }) => {
  await rm(path.join(input, `installers-${sha}-macos-x64`), { recursive: true });
  await assert.rejects(assembleAssets(input, output, { sha, tag }), /four source-matched/);
  await assert.rejects(readdir(output), { code: 'ENOENT' });
}));

test('duplicate or unexpected installer payloads are rejected before copying', () => fixture(async ({ input, output }) => {
  await writeFile(path.join(input, `installers-${sha}-windows-x64`, 'another.exe'), 'unexpected');
  await assert.rejects(assembleAssets(input, output, { sha, tag }), /exactly one .exe/);
  await assert.rejects(readdir(output), { code: 'ENOENT' });
}));

test('artifacts from another source and prerelease tags cannot enter stable staging', () => fixture(async ({ input, output }) => {
  await assert.rejects(assembleAssets(input, output, { sha: 'b'.repeat(40), tag }), /source-matched/);
  await assert.rejects(assembleAssets(input, output, { sha, tag: 'v0.4.1-rc.1' }), /stable version/);
  await assert.rejects(assembleAssets(input, output, { sha: '../main', tag }), /source commit/);
}));

test('symlinked input artifacts cannot enter staging', () => fixture(async ({ input, output }) => {
  const artifact = path.join(input, `installers-${sha}-windows-x64`, 'nested', 'app.exe');
  await rm(artifact);
  await symlink(path.join(input, `installers-${sha}-linux-x64`, 'nested', 'app.deb'), artifact);
  await assert.rejects(assembleAssets(input, output, { sha, tag }), /Unsupported artifact entry/);
  await assert.rejects(readdir(output), { code: 'ENOENT' });
}));

test('empty installer payloads cannot produce a release manifest', () => fixture(async ({ input, output }) => {
  await writeFile(path.join(input, `installers-${sha}-windows-x64`, 'nested', 'app.exe'), '');
  await assert.rejects(assembleAssets(input, output, { sha, tag }), /nonempty regular release asset/);
  await assert.rejects(readFile(path.join(output, 'SHA256SUMS')), { code: 'ENOENT' });
}));
