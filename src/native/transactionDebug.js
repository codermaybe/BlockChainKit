import { invoke } from "@tauri-apps/api/core";
import { assertNativeProtocol } from "./client.js";

// The current directory selection is revalidated by Native and its actual ABI
// is frozen into the Operation. No client-supplied ABI provenance is trusted.
export async function startTransactionDebug({ endpoint, expectedNetwork, hash, focusAddress, abiSelection, trace = false, credentialRef = null, requestId = globalThis.crypto.randomUUID() }) {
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
      abi: {
        scan_id: abiSelection.scanId,
        relative_path: abiSelection.relativePath,
        expected_file_digest: abiSelection.expectedFileDigest,
      },
      trace,
    } });
  } catch (cause) {
    const error = new Error(cause?.message || "Transaction debug request failed.");
    error.code = cause?.code;
    error.detail = cause?.detail;
    error.sources = cause?.sources;
    throw error;
  }
}
