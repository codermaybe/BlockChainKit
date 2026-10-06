import { getEvmChainByKey } from "../../config/chainRegistry.js";
import { startExplorerRead, waitForOperation } from "../../native/client.js";

async function explorerRead({ chainKey, address, query, signal, onOperation }) {
  if (signal?.aborted) throw new DOMException("View closed", "AbortError");
  const chain = getEvmChainByKey(chainKey);
  if (!chain.explorerApiBase) throw new Error(`${chain.name}: Explorer API unavailable`);
  const operation = await startExplorerRead({ endpoint: chain.explorerApiBase, chainId: chain.chainId, address, query });
  if (signal?.aborted) throw new DOMException("View closed", "AbortError");
  onOperation?.(operation);
  const completed = await waitForOperation(operation, { signal });
  if (completed.result?.kind !== "explorer") throw new Error("Native Core returned no Explorer result");
  const value = JSON.parse(completed.result.value);
  if (value.kind !== query.kind) throw new Error("Native Core Explorer result kind mismatch");
  return { chain, value, operation: completed };
}
export async function fetchTxList({ chainKey, address, page = 1, offset = 50, signal, onOperation }) {
  const data = await explorerRead({ chainKey, address, query: { kind: "transactions", page, limit: offset }, signal, onOperation });
  return { chain: data.chain, result: data.value.rows, operation: data.operation };
}
export async function fetchNativeBalance({ chainKey, address, signal, onOperation }) {
  const data = await explorerRead({ chainKey, address, query: { kind: "balance" }, signal, onOperation });
  return { chain: data.chain, result: data.value.amount, operation: data.operation };
}
