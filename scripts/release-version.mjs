import { readFileSync, writeFileSync } from 'node:fs';
import { dirname, resolve } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';

const defaultRoot = resolve(dirname(fileURLToPath(import.meta.url)), '..');
const stableVersion = /^(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)$/;

function requireStable(value, label) {
  if (typeof value !== 'string' || value.trim() !== value || !stableVersion.test(value)) {
    throw new Error(`${label} must be a stable SemVer (X.Y.Z); got ${JSON.stringify(value)}`);
  }
  return value;
}

function requireEqual(actual, expected, label) {
  requireStable(actual, label);
  if (actual !== expected) {
    throw new Error(`${label} is ${actual}; expected ${expected}`);
  }
}

// Track strings so a header or assignment inside a multiline TOML value cannot
// masquerade as a package record. Offsets always refer to the original text.
function tomlLines(text) {
  const lines = [];
  let quote = null;
  let multiline = false;
  let offset = 0;
  for (const raw of text.split('\n')) {
    const active = quote === null;
    for (let i = 0; i < raw.length; i += 1) {
      if (quote !== null) {
        if (quote === '"' && raw[i] === '\\') {
          i += 1;
        } else if (multiline && raw.startsWith(quote.repeat(3), i)) {
          i += 2;
          quote = null;
          multiline = false;
        } else if (!multiline && raw[i] === quote) {
          quote = null;
        }
      } else if (raw[i] === '#') {
        break;
      } else if (raw[i] === '"' || raw[i] === "'") {
        quote = raw[i];
        multiline = raw.startsWith(quote.repeat(3), i);
        if (multiline) i += 2;
      }
    }
    if (quote !== null && !multiline) {
      throw new Error('Unterminated single-line TOML string');
    }
    lines.push({ raw, offset, active });
    offset += raw.length + 1;
  }
  if (quote !== null) throw new Error('Unterminated multiline TOML string');
  return lines;
}

function tomlTables(text) {
  const tables = [];
  let table;
  for (const line of tomlLines(text)) {
    if (!line.active) continue;
    const header = line.raw.match(/^[ \t]*(\[\[?[^\r\n]*?\]\]?)[ \t]*(?:#.*)?\r?$/);
    if (header) {
      table = { header: header[1].replace(/[ \t]/g, ''), lines: [] };
      tables.push(table);
    } else if (table) {
      table.lines.push(line);
    }
  }
  return tables;
}

function stringField(table, key, label, required = true) {
  const keyPattern = new RegExp(`^[ \\t]*(?:${key}|"${key}"|'${key}')[ \\t]*=[ \\t]*`);
  const matches = table.lines.flatMap((line) => {
    const prefix = line.raw.match(keyPattern);
    if (!prefix) return [];
    const value = line.raw.slice(prefix[0].length).match(/^("(?:[^"\\\r\n]|\\.)*"|'[^'\r\n]*')[ \t]*(?:#.*)?\r?$/);
    if (!value) throw new Error(`${label} must be a single-line TOML string`);
    const literal = value[1];
    let decoded;
    try {
      decoded = literal[0] === '"' ? JSON.parse(literal) : literal.slice(1, -1);
    } catch {
      throw new Error(`${label} contains an unsupported TOML string escape`);
    }
    return [{ value: decoded, start: line.offset + prefix[0].length, end: line.offset + prefix[0].length + literal.length }];
  });
  if (matches.length > 1 || (required && matches.length !== 1)) {
    throw new Error(`${label} must occur exactly once; found ${matches.length}`);
  }
  return matches[0];
}

function localLockVersion(text) {
  const local = [];
  for (const table of tomlTables(text)) {
    if (table.header !== '[[package]]') continue;
    const name = stringField(table, 'name', 'Cargo.lock package.name');
    if (name.value !== 'blockchainkit') continue;
    const source = stringField(table, 'source', 'Cargo.lock blockchainkit.source', false);
    if (!source) local.push(stringField(table, 'version', 'Cargo.lock local blockchainkit.version'));
  }
  if (local.length !== 1) {
    throw new Error(`Cargo.lock must contain exactly one local blockchainkit package without source; found ${local.length}`);
  }
  requireStable(local[0].value, 'Cargo.lock local blockchainkit.version');
  return local[0];
}

/** Replace only the unique source-free blockchainkit version literal. */
export function updateLockVersion(text, version) {
  requireStable(version, 'Application version');
  const current = localLockVersion(text);
  if (current.value === version) return text;
  const quote = text[current.start];
  return text.slice(0, current.start) + quote + version + quote + text.slice(current.end);
}

function inspectRelease(root, tag, allowStaleLock) {
  const read = (name) => readFileSync(resolve(root, name), 'utf8');
  const pkg = JSON.parse(read('package.json'));
  const version = requireStable(pkg.version, 'package.json version');
  const npmLock = JSON.parse(read('package-lock.json'));
  requireEqual(npmLock.version, version, 'package-lock.json version');
  requireEqual(npmLock.packages?.['']?.version, version, 'package-lock.json packages[""] version');

  const packages = tomlTables(read('src-tauri/Cargo.toml')).filter((table) => table.header === '[package]');
  if (packages.length !== 1) throw new Error('Cargo.toml must contain exactly one [package] table');
  requireEqual(stringField(packages[0], 'version', 'Cargo.toml package.version').value, version, 'Cargo.toml package.version');

  const tauri = JSON.parse(read('src-tauri/tauri.conf.json'));
  if (tauri.version !== '../package.json') {
    requireEqual(tauri.version, version, 'tauri.conf.json version');
  }
  if (tag !== undefined && tag !== `v${version}`) {
    throw new Error(`Release tag must be v${version}; got ${JSON.stringify(tag)}`);
  }
  const lockPath = resolve(root, 'src-tauri/Cargo.lock');
  const lockText = read('src-tauri/Cargo.lock');
  const lockVersion = localLockVersion(lockText).value;
  if (!allowStaleLock) requireEqual(lockVersion, version, 'Cargo.lock local blockchainkit.version');
  return { version, lockPath, lockText };
}

/** Validate release metadata without writing files. */
export function checkRelease({ root = defaultRoot, tag } = {}) {
  return inspectRelease(root, tag, false).version;
}

/** Synchronize the local application lock entry before committing a version bump. */
export function prepareLock({ root = defaultRoot, tag } = {}) {
  const { version, lockPath, lockText } = inspectRelease(root, tag, true);
  const updated = updateLockVersion(lockText, version);
  const changed = updated !== lockText;
  if (changed) writeFileSync(lockPath, updated, 'utf8');
  return { version, changed };
}

export function main(args = process.argv.slice(2), environment = process.env) {
  const options = environment.RELEASE_TAG ? { tag: environment.RELEASE_TAG } : {};
  let prepare = false;
  const seen = new Set();
  for (let index = 0; index < args.length; index += 1) {
    const arg = args[index];
    if (!['--root', '--tag', '--prepare-lock'].includes(arg) || seen.has(arg)) {
      throw new Error(`Unknown or duplicate argument: ${arg}`);
    }
    seen.add(arg);
    if (arg === '--prepare-lock') {
      prepare = true;
    } else {
      const value = args[++index];
      if (!value || value.startsWith('--')) throw new Error(`${arg} requires a value`);
      options[arg.slice(2)] = value;
    }
  }
  if (prepare) {
    const { version, changed } = prepareLock(options);
    console.log(`Release ${version}: Cargo.lock ${changed ? 'prepared' : 'already current'}`);
  } else {
    console.log(`Release ${checkRelease(options)}: versions match`);
  }
}

if (process.argv[1] && pathToFileURL(resolve(process.argv[1])).href === import.meta.url) {
  try {
    main();
  } catch (error) {
    console.error(`release-version: ${error.message}`);
    process.exitCode = 1;
  }
}
