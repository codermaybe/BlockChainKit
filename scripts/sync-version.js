/*
 Sync package metadata to the Tauri desktop shell:
 - src-tauri/tauri.conf.json (app version and product name)
 - src-tauri/Cargo.toml ([package] name/version and [lib] name)
 - src-tauri/Cargo.lock (local package name/version)
 - src-tauri/src/main.rs (library entrypoint)

 Usage: invoked by npm version lifecycle via package.json scripts.version
*/

const fs = require('fs');
const path = require('path');

function readJSON(p) {
  return JSON.parse(fs.readFileSync(p, 'utf8'));
}

function writeJSON(p, obj) {
  fs.writeFileSync(p, JSON.stringify(obj, null, 2) + '\n');
}

function toRustIdentifier(value) {
  return value
    .toLowerCase()
    .replace(/[^a-z0-9_]+/g, '_')
    .replace(/^_+|_+$/g, '');
}

function syncTauriConf(pkg) {
  const p = path.join('src-tauri', 'tauri.conf.json');
  if (!fs.existsSync(p)) return;
  const conf = readJSON(p);
  const productName = pkg.productName || pkg.name;
  conf.productName = productName;
  conf.version = pkg.version;
  if (conf.app?.windows) {
    conf.app.windows = conf.app.windows.map((window) => ({
      ...window,
      title: productName,
    }));
  }
  writeJSON(p, conf);
  console.log(`[sync-version] Updated ${p} -> ${productName} ${pkg.version}`);
}

function syncCargoToml(pkg) {
  const p = path.join('src-tauri', 'Cargo.toml');
  if (!fs.existsSync(p)) return;
  const rustName = toRustIdentifier(pkg.name);
  const libName = `${rustName}_lib`;
  const content = fs.readFileSync(p, 'utf8');
  const lines = content.split(/\r?\n/);
  let section = '';
  for (let i = 0; i < lines.length; i++) {
    const line = lines[i];
    if (line.trim() === '[package]') {
      section = 'package';
      continue;
    }
    if (line.trim() === '[lib]') {
      section = 'lib';
      continue;
    }
    if (line.startsWith('[')) {
      section = '';
      continue;
    }
    if (section === 'package' && /^name\s*=\s*"[^"]*"/.test(line)) {
      lines[i] = line.replace(/^name\s*=\s*"[^"]*"/, `name = "${rustName}"`);
    }
    if (section === 'package' && /^version\s*=\s*"[^"]*"/.test(line)) {
      lines[i] = line.replace(/^version\s*=\s*"[^"]*"/, `version = "${pkg.version}"`);
    }
    if (section === 'lib' && /^name\s*=\s*"[^"]*"/.test(line)) {
      lines[i] = line.replace(/^name\s*=\s*"[^"]*"/, `name = "${libName}"`);
    }
  }
  fs.writeFileSync(p, lines.join('\n'));
  console.log(`[sync-version] Updated ${p} -> ${rustName} ${pkg.version}`);
  return { rustName, libName };
}

function syncCargoLock(pkg, rustName) {
  const p = path.join('src-tauri', 'Cargo.lock');
  if (!fs.existsSync(p)) return;
  const content = fs.readFileSync(p, 'utf8');
  const localPackagePattern =
    /(\[\[package\]\]\nname = ")[^"]+("\nversion = ")[^"]+("\ndependencies = \[\n "tauri",\n "tauri-build",\n\])/;
  if (!localPackagePattern.test(content)) {
    console.warn(`[sync-version] Did not find local Tauri package entry in ${p}`);
    return;
  }
  const updated = content.replace(
    localPackagePattern,
    `$1${rustName}$2${pkg.version}$3`
  );
  if (updated === content) {
    console.log(`[sync-version] ${p} already current`);
    return;
  }
  fs.writeFileSync(p, updated);
  console.log(`[sync-version] Updated ${p} -> ${rustName} ${pkg.version}`);
}

function syncRustEntrypoint(libName) {
  const p = path.join('src-tauri', 'src', 'main.rs');
  if (!fs.existsSync(p)) return;
  const content = fs.readFileSync(p, 'utf8');
  const updated = content.replace(/[a-z0-9_]+_lib::run\(\)/, `${libName}::run()`);
  if (updated !== content) {
    fs.writeFileSync(p, updated);
    console.log(`[sync-version] Updated ${p} -> ${libName}::run()`);
  }
}

function main() {
  const pkg = readJSON('package.json');
  if (!pkg.name || !pkg.version) {
    console.error('No name/version found in package.json');
    process.exit(1);
  }
  syncTauriConf(pkg);
  const { rustName, libName } = syncCargoToml(pkg);
  syncCargoLock(pkg, rustName);
  syncRustEntrypoint(libName);
}

main();
