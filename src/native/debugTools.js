import { invoke } from "@tauri-apps/api/core";
import { assertNativeProtocol, waitForOperation } from "./client.js";
import { startRpcConsole } from "./rpcConsole.js";

export async function durableDebugRead(chain, method, params, signal) {
  const operation = await startRpcConsole({ endpoint: chain.rpc, expectedNetwork: chain.chainId, method, paramsJson: JSON.stringify(params) }, { signal });
  const completed = await waitForOperation(operation, { signal });
  if (completed.error) throw new Error(completed.error.message);
  const result = completed.result;
  // RPC console results retain their validated JSON value in the durable operation.
  const raw = result?.value ?? result?.result_json ?? result?.response_json;
  if (typeof raw !== "string") throw new Error("RPC evidence is not an inline JSON result. Open the operation for details.");
  const envelope = JSON.parse(raw);
  const parsed = envelope.response_json ? JSON.parse(envelope.response_json) : envelope;
  if (parsed?.error) throw new Error(parsed.error.message || "RPC request failed");
  return { value: Object.hasOwn(parsed, "result") ? parsed.result : parsed, operation: completed };
}
async function simulationInvoke(command, request, { signal } = {}) {
  await assertNativeProtocol(); signal?.throwIfAborted();
  try { return await invoke(command, { request }); }
  catch (cause) { throw new Error(cause?.message || "Debug simulation failed"); }
}
export const prepareDebugSimulation = (request, options) => simulationInvoke("prepare_debug_simulation", request, options);
export const readDebugSimulation = (request, options) => simulationInvoke("read_debug_simulation", request, options);
