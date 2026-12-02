import { readFile, writeFile } from 'node:fs/promises';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { createHash } from 'node:crypto';
import { hasEmbeddedRpcCredential } from '../src/config/settingsPersistence.js';

export const CHAINLIST_SOURCE = 'https://chainlist.org/rpcs.json';
const RETIRED = new Set([3, 4, 5, 42, 17000]);
const PREFERRED = new Map([
  [1, 'https://eth.llamarpc.com'],
  [11155111, 'https://ethereum-sepolia-rpc.publicnode.com'],
  [56, 'https://bsc-dataseed.binance.org'],
  [8453, 'https://base-rpc.publicnode.com'],
  [42161, 'https://arbitrum-one-rpc.publicnode.com'],
  [10, 'https://optimism-rpc.publicnode.com'],
]);

// Discovery data is untrusted. Native still validates the endpoint at use time.
export function publicHttpsUrl(value) {
  if (typeof value !== 'string' || value.length > 2048 || /[{}$<>\s]/.test(value)) return null;
  try {
    const url = new URL(value);
    if (url.protocol !== 'https:' || url.username || url.password || url.search || url.hash || (url.port && url.port !== '443')) return null;
    const host = url.hostname.toLowerCase();
    if (!host.includes('.') || host.endsWith('.localhost') || host.endsWith('.local') || host.endsWith('.internal') || /^[\d.]+$/.test(host) || host.includes(':')) return null;
    if (hasEmbeddedRpcCredential(url.href) || /\/(?:api[-_]?key|token|secret|auth)(?:\/|$)|[a-f\d]{24,}|[A-Za-z\d_-]{40,}/i.test(url.pathname)) return null;
    return url.href.replace(/\/$/, '');
  } catch { return null; }
}

export function normalizeCatalog(input, { fetchedAt, sourceSha256 } = {}) {
  if (!Array.isArray(input)) throw new Error('ChainList response must be an array');
  const chains = new Map();
  let excludedDecimals = 0;
  for (const entry of input) {
    if (!entry || typeof entry !== 'object') continue;
    if (!Number.isSafeInteger(entry.chainId) || entry.chainId < 1 || RETIRED.has(entry.chainId) || ['deprecated', 'retired', 'inactive'].includes(entry.status)) continue;
    if (entry.nativeCurrency?.decimals !== 18) { excludedDecimals++; continue; }
    if (typeof entry.name !== 'string' || !entry.name.trim() || entry.name.length > 160 || typeof entry.nativeCurrency.symbol !== 'string' || entry.nativeCurrency.symbol.length > 32) continue;
    const candidates = new Map();
    for (const rpc of Array.isArray(entry.rpc) ? entry.rpc : []) {
      const url = publicHttpsUrl(typeof rpc === 'string' ? rpc : rpc?.url);
      if (!url || candidates.has(url)) continue;
      candidates.set(url, { url, tracking: ['none', 'limited', 'yes'].includes(rpc?.tracking) ? rpc.tracking : 'unspecified' });
    }
    const preferred = PREFERRED.get(entry.chainId);
    const ordered = [...candidates.values()];
    if (preferred && candidates.has(preferred)) {
      ordered.splice(ordered.findIndex(item => item.url === preferred), 1);
      ordered.unshift(candidates.get(preferred));
    }
    if (!ordered.length) continue;
    const explorer = (Array.isArray(entry.explorers) ? entry.explorers : []).map(item => publicHttpsUrl(item.url)).find(Boolean);
    if (chains.has(entry.chainId)) throw new Error(`Duplicate Chain ID: ${entry.chainId}`);
    chains.set(entry.chainId, {
      chainId: entry.chainId,
      name: entry.name.trim(),
      symbol: entry.nativeCurrency.symbol,
      decimals: 18,
      testnet: entry.isTestnet === true,
      explorerTx: explorer ? `${explorer}/tx/` : null,
      rpcCandidates: ordered.slice(0, 12),
    });
  }
  return {
    source: 'ChainList', sourceUrl: 'https://chainlist.org', dataUrl: CHAINLIST_SOURCE,
    upstreamRepository: 'https://github.com/DefiLlama/chainlist',
    licenseUrl: 'https://github.com/DefiLlama/chainlist/blob/main/LICENCE.md',
    modifications: 'Normalized by BlockchainKit: filtered networks/endpoints, deduplicated HTTPS URLs, capped candidates, preserved existing defaults; upstream names and tracking metadata retained.',
    fetchedAt, sourceSha256,
    policy: '18-decimal EVM networks with credential-free HTTPS candidates; retired networks excluded; up to 12 candidates per network; not a latency ranking or availability guarantee.',
    excludedDecimals,
    chains: [...chains.values()].sort((a, b) => a.chainId - b.chainId),
  };
}

export async function main(args = process.argv.slice(2)) {
  if (args.length > 1) throw new Error('Usage: node scripts/update-chainlist.mjs [downloaded-rpcs.json]');
  let text;
  if (args[0]) text = await readFile(args[0], 'utf8');
  else {
    const response = await fetch(CHAINLIST_SOURCE, { signal: AbortSignal.timeout(15000) });
    if (!response.ok) throw new Error(`ChainList download failed: HTTP ${response.status}`);
    text = await response.text();
  }
  if (Buffer.byteLength(text) > 8 * 1024 * 1024) throw new Error('ChainList response exceeds 8 MiB');
  const catalog = normalizeCatalog(JSON.parse(text), { fetchedAt: new Date().toISOString(), sourceSha256: createHash('sha256').update(text).digest('hex') });
  for (const id of [1, 11155111, 56, 8453, 42161, 10]) {
    if (!catalog.chains.some(chain => chain.chainId === id)) throw new Error(`Required network missing: ${id}`);
  }
  const output = fileURLToPath(new URL('../src/config/chainlist.snapshot.json', import.meta.url));
  await writeFile(output, `${JSON.stringify(catalog, null, 2)}\n`);
  console.log(`ChainList snapshot: ${catalog.chains.length} networks; no RPC endpoints contacted`);
}

if (process.argv[1] && pathToFileURL(process.argv[1]).href === import.meta.url) {
  main().catch(error => { console.error(error.message); process.exitCode = 1; });
}
