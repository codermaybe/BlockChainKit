import { expect, it } from "vitest";
import { normalizeCatalog, publicHttpsUrl } from "../../scripts/update-chainlist.mjs";

const chain = (changes = {}) => ({ chainId: 137, name: "Polygon", isTestnet: true, nativeCurrency: { symbol: "POL", decimals: 18 }, rpc: [{ url: "https://rpc.example/", tracking: "none" }, "https://rpc.example", "wss://rpc.example"], ...changes });

it("normalizes public candidates without treating metadata as availability or latency", () => {
  const result = normalizeCatalog([chain()], { fetchedAt: "2026-12-02T00:00:00Z", sourceSha256: "hash" });
  expect(result.chains).toEqual([{ chainId: 137, name: "Polygon", symbol: "POL", decimals: 18, testnet: true, explorerTx: null, rpcCandidates: [{ url: "https://rpc.example", tracking: "none" }] }]);
  expect(result).toMatchObject({ source: "ChainList", fetchedAt: "2026-12-02T00:00:00Z", sourceSha256: "hash" });
});

it.each(["http://rpc.example", "wss://rpc.example", "https://user:secret@rpc.example", "https://rpc.example/?key=secret", "https://rpc.example/{API_KEY}", "https://rpc.example/v3/secret", "https://127.0.0.1", "https://[::1]", "https://localhost", "https://rpc.localhost", "https://rpc.local", "https://rpc.example:8080"])("excludes unsuitable public directory URL %s", url => {
  expect(publicHttpsUrl(url)).toBeNull();
});

it("excludes retired, unsafe-ID, non-18-decimal and candidate-free networks", () => {
  const result = normalizeCatalog([null, chain({ chainId: 5 }), chain({ status: "retired" }), chain({ chainId: Number.MAX_SAFE_INTEGER + 1 }), chain({ nativeCurrency: { symbol: "X", decimals: 6 } }), chain({ rpc: ["https://rpc.example/{credential}"] })]);
  expect(result.chains).toEqual([]);
  expect(result.excludedDecimals).toBe(1);
});

it("rejects ambiguous chain IDs rather than silently replacing an earlier network", () => {
  expect(() => normalizeCatalog([chain(), chain({ name: "Other" })])).toThrow("Duplicate Chain ID: 137");
});

it("preserves a known default only if upstream still lists it, and caps candidates", () => {
  const rpc = Array.from({ length: 20 }, (_, i) => `https://rpc${i}.example`);
  const result = normalizeCatalog([chain({ chainId: 1, rpc: [...rpc, "https://eth.llamarpc.com"] })]);
  expect(result.chains[0].rpcCandidates).toHaveLength(12);
  expect(result.chains[0].rpcCandidates[0].url).toBe("https://eth.llamarpc.com");
  expect(normalizeCatalog([chain({ chainId: 1, rpc })]).chains[0].rpcCandidates[0].url).toBe(rpc[0]);
});
