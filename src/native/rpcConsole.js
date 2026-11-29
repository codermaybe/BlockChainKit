import { invoke } from "@tauri-apps/api/core";
import { assertNativeProtocol } from "./client.js";

async function consoleInvoke(command, request, signal) {
  signal?.throwIfAborted();
  const protocol = await assertNativeProtocol();
  if (!protocol.capabilities?.includes("evm-rpc-console")) {
    const error = new Error("This application version does not support the RPC Console.");
    error.code = "unsupported";
    throw error;
  }
  signal?.throwIfAborted();
  try { return await invoke(command, request === undefined ? {} : { request }); }
  catch (cause) {
    const error = new Error(cause?.message || "RPC Console request failed.");
    error.code = cause?.code; error.detail = cause?.detail; error.sources = cause?.sources;
    throw error;
  }
}

export function describeRpcConsole({ method, paramsJson }, { signal } = {}) {
  return consoleInvoke("describe_rpc_console", { method, params_json: paramsJson }, signal);
}

export function startRpcConsole({ endpoint, expectedNetwork, method, paramsJson, confirmed = false, credentialRef = null, requestId = globalThis.crypto.randomUUID() }, { signal } = {}) {
  return consoleInvoke("start_rpc_console", {
    request_id: requestId, endpoint, credential_ref: credentialRef,
    expected_network: `0x${BigInt(expectedNetwork).toString(16)}`,
    method, params_json: paramsJson, confirmed,
  }, signal);
}

const quote = value => `'${String(value).replaceAll("'", "'\\''")}'`;
// An authenticated URL is supplied by the operator's shell session; a
// Connection Credential never crosses this boundary or enters the clipboard.
export function rpcConsoleCurl(endpoint, requestJson) {
  const url = endpoint.includes("{credential}") ? '"$RPC_URL"' : quote(endpoint);
  return `curl --silent --show-error --request POST ${url} \\\n  --header 'Content-Type: application/json' \\\n  --data-raw ${quote(requestJson)}`;
}

export const describeDevNodeAction = (action, { signal } = {}) => consoleInvoke("describe_dev_node_action", action, signal);
export const inspectRpcJson = (json, { signal } = {}) => consoleInvoke("inspect_rpc_json", { json }, signal);
export const recentRpcConsole = ({ signal } = {}) => consoleInvoke("recent_rpc_console", undefined, signal);
export const startDevNodeAction = ({ endpoint, expectedNetwork, action, requestId, confirmed }, { signal } = {}) => consoleInvoke("start_dev_node_action", {
  request_id: requestId, endpoint, expected_network: `0x${BigInt(expectedNetwork).toString(16)}`, action, confirmed,
}, signal);

export function rpcConsoleScope(endpoint, network) {
  try { endpoint = new URL(endpoint).toString(); } catch { /* Draft URL remains visible until Native validation. */ }
  try { return `${endpoint}\n${BigInt(network).toString(16)}`; } catch { return `${endpoint}\n${network}`; }
}
