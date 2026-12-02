import { hasEmbeddedRpcCredential } from "../config/settingsPersistence.js";
import { rpcRead } from "./client.js";

// One user-selected endpoint; Native probes eth_chainId before the block read.
export async function inspectPublicRpc({ endpoint, chainId }, { signal } = {}) {
  signal?.throwIfAborted();
  if (!Number.isSafeInteger(chainId) || chainId < 1) throw new Error("Invalid EVM Chain ID");
  const url = new URL(endpoint);
  if (url.protocol !== "https:" || url.username || url.password || url.search || url.hash || /[{}<>$\s]/.test(endpoint) || hasEmbeddedRpcCredential(endpoint)) {
    throw new Error("RPC test requires a credential-free HTTPS endpoint");
  }
  const started = performance.now();
  const block = await rpcRead({ endpoint, expectedNetwork: chainId, method: "eth_blockNumber", params: [] }, { signal });
  signal?.throwIfAborted();
  if (typeof block !== "string" || !/^0x(?:0|[1-9a-f][0-9a-f]*)$/i.test(block)) throw new Error("RPC returned an invalid block number");
  return { elapsedMs: Math.max(0, Math.round(performance.now() - started)), blockNumber: BigInt(block).toString() };
}
