import { existsSync, rmSync } from 'node:fs'
import { dirname, isAbsolute, relative, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'

const prototypeRoot = resolve(dirname(fileURLToPath(import.meta.url)), '..')
const buildTargets = ['target', 'dist', 'src-tauri/target', 'src-tauri/gen']
const targets = process.argv.includes('--all')
  ? [...buildTargets, 'node_modules']
  : buildTargets

for (const entry of targets) {
  const target = resolve(prototypeRoot, entry)
  const withinRoot = relative(prototypeRoot, target)

  // Refuse an empty, absolute, or upward path even if this allowlist is
  // changed later. Cleanup must never escape this disposable prototype.
  if (withinRoot === '' || isAbsolute(withinRoot) || withinRoot.startsWith('..')) {
    throw new Error(`refusing unsafe cleanup target: ${target}`)
  }

  if (!existsSync(target)) {
    console.log(`skip ${entry} (not present)`)
    continue
  }

  rmSync(target, { recursive: true, force: true, maxRetries: 3, retryDelay: 100 })
  console.log(`removed ${entry}`)
}
