import { EVM_CHAIN_REGISTRY } from "../../config/chainRegistry.js";

// Navigation carries only a draft. Native revalidates the endpoint, network,
// transaction recipient, and selected ABI before performing an analysis.
export function transactionDebugHandoff(payload) {
  if (payload?.kind !== "transaction-debug" || !/^0x[\da-f]{64}$/i.test(payload.hash || "")
    || !/^0x[\da-f]{40}$/i.test(payload.address || "") || typeof payload.endpoint !== "string") return null;
  const connection = transactionConnection(payload);
  return connection ? { hash: payload.hash, address: payload.address, connection } : null;
}

export function transactionConnection(payload) {
  const network = payload.expectedNetwork;
  if (typeof network !== "string" && !(typeof network === "number" && Number.isSafeInteger(network))) return null;
  if (!/^(?:0x[\da-f]+|\d+)$/i.test(String(network))) return null;
  const chainId = BigInt(network);
  if (chainId > 18446744073709551615n) return null;
  if (typeof payload.endpoint !== "string") return null;
  const rpc = payload.endpoint.replaceAll("__bk_session_credential__", "{credential}");
  let endpoint;
  try { endpoint = new URL(rpc); } catch { return null; }
  if (!["http:", "https:"].includes(endpoint.protocol)) return null;
  const known = EVM_CHAIN_REGISTRY.find(chain => BigInt(chain.chainId) === chainId);
  return { chainKey: known?.key || `transaction-chain-${chainId}`, chainId: chainId.toString(), rpc, symbol: known?.symbol || "native", name: known?.name || `Chain ${chainId}` };
}
