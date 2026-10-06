// Read-only commit gate. Pass the exact approved paths as arguments.
const { execFileSync } = require("node:child_process");
const allowed = new Set(process.argv.slice(2));
const paths = execFileSync("git", ["diff", "--cached", "--name-only", "--diff-filter=ACMRTUXB", "-z"], { encoding: "utf8" }).split("\0").filter(Boolean);
const allPaths = execFileSync("git", ["diff", "--cached", "--name-only", "-z"], { encoding: "utf8" }).split("\0").filter(Boolean);
const forbidden = /(^|\/)(node_modules|target|dist|build|coverage|records|\.aws|\.codex|\.agents)(\/|$)|\.(db|sqlite|sqlite3)(-(wal|shm))?$|\.(log|pem|key)$/i;
const secret = /-----BEGIN (?:RSA |EC |OPENSSH )?PRIVATE KEY-----|\b(?:sk-proj-[A-Za-z0-9_-]{24,}|ghp_[A-Za-z0-9]{30,}|github_pat_[A-Za-z0-9_]{30,}|AKIA[A-Z0-9]{16})\b/;
const failures = [];
for (const path of allPaths) {
  if (!allowed.has(path)) failures.push(`Path outside the stage allowlist: ${path}`);
}
for (const path of paths) {
  if (forbidden.test(path) || (/(^|\/)\.env(?:\.|$)/.test(path) && path !== ".env.example")) {
    failures.push(`Local configuration or generated data: ${path}`);
    continue;
  }
  const content = execFileSync("git", ["show", `:${path}`], { encoding: "utf8", maxBuffer: 8 * 1024 * 1024 });
  if (secret.test(content)) failures.push(`Credential material detected: ${path}`);
}
if (failures.length) {
  process.stderr.write(failures.join("\n") + "\n");
  process.exit(1);
}
execFileSync("git", ["diff", "--cached", "--check"], { stdio: "inherit" });
process.stdout.write(`Reviewed stage allowlist: ${allPaths.length} paths; whitespace and credential-pattern checks passed.\n`);
