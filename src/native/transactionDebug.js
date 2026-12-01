import { invoke } from "@tauri-apps/api/core";
import { assertNativeProtocol } from "./client.js";

// Native revalidates directory selections or inline ABI, then freezes the
// actual document into the Operation without trusting client provenance.
export async function startTransactionDebug({ endpoint, expectedNetwork, hash, focusAddress, abiSelection, abi, trace = false, bindings = [], credentialRef = null, requestId = globalThis.crypto.randomUUID() }) {
  const protocol = await assertNativeProtocol();
  if (!protocol.capabilities?.includes("evm-transaction-debug")) {
    const error = new Error("This application version does not support transaction debugging.");
    error.code = "unsupported";
    throw error;
  }
  try {
    return await invoke("start_transaction_debug", { request: {
      request_id: requestId,
      endpoint,
      credential_ref: credentialRef,
      expected_network: `0x${BigInt(expectedNetwork).toString(16)}`,
      hash,
      focus_address: focusAddress,
      abi: debugAbi(abiSelection, abi),
      trace,
      ...(bindings.length ? { bindings: bindings.map(binding => ({ address: binding.address, abi: directorySelection(binding.abiSelection) })) } : {}),
    } });
  } catch (cause) {
    const error = new Error(cause?.message || "Transaction debug request failed.");
    error.code = cause?.code;
    error.detail = cause?.detail;
    error.sources = cause?.sources;
    throw error;
  }
}

const debugAbi = (selection, abi) => selection ? directorySelection(selection) : { abi: typeof abi === "string" ? abi : JSON.stringify(abi) };
const directorySelection = selection => ({ scan_id: selection.scanId, relative_path: selection.relativePath, expected_file_digest: selection.expectedFileDigest });
export async function startCallDebug({ endpoint, expectedNetwork, abiSelection, abi, functionName, args, address, from = null, block = "latest", value = "0", stateOverrides = [], bindings = [], credentialRef = null, requestId = globalThis.crypto.randomUUID() }) {
  const protocol = await assertNativeProtocol();
  if (!protocol.capabilities?.includes("evm-call-trace")) throw new Error("Restart with a Native Core that supports call trees.");
  try {
    return await invoke("start_call_debug", { request: {
      request_id: requestId, endpoint, credential_ref: credentialRef,
      expected_network: `0x${BigInt(expectedNetwork).toString(16)}`,
      abi: debugAbi(abiSelection, abi),
      call: { function: functionName, args, address, from: from || null, block, value, state_overrides: stateOverrides },
      bindings: bindings.map(binding => ({ address: binding.address, abi: directorySelection(binding.abiSelection) })),
    } });
  } catch (cause) {
    const error = new Error(cause?.message || "Call trace failed."); error.code = cause?.code; error.detail = cause?.detail; throw error;
  }
}
