import { invoke } from "@tauri-apps/api/core";
import { assertNativeProtocol, convertEvmUnits, prepareEvmWrite } from "./client.js";

async function requireRescue(signal) {
  const protocol = await assertNativeProtocol();
  if (!protocol.capabilities?.includes("evm-transaction-rescue")) {
    throw new Error("Native Core does not support transaction rescue. Restart with matching application files.");
  }
  if (signal?.aborted) throw new DOMException("View is inactive", "AbortError");
}

export async function startTransactionRescue({ endpoint, expectedNetwork, query, credentialRef = null, requestId = globalThis.crypto.randomUUID() }, { signal } = {}) {
  await requireRescue(signal);
  try {
    return await invoke("start_transaction_rescue", { request: {
      request_id: requestId, endpoint, credential_ref: credentialRef,
      expected_network: `0x${BigInt(expectedNetwork).toString(16)}`, query,
    } });
  } catch (cause) {
    const error = new Error(cause?.message || "Transaction rescue request failed.");
    error.code = cause?.code; error.detail = cause?.detail; error.sources = cause?.sources;
    throw error;
  }
}

const sourceConnection = operation => ({
  endpoint: operation.plan_snapshot.endpoint.replaceAll("__bk_session_credential__", "{credential}"),
  expectedNetwork: operation.plan_snapshot.expected_network,
});

export async function previewTransactionRescue({ sourceOperation, action, feesGwei, gasLimit, block, requestId }, options = {}) {
  await requireRescue(options.signal);
  const source = sourceOperation.result?.transaction_rescue?.source;
  if (!source) throw new Error("A transaction source is required before previewing.");
  const convert = async value => (await convertEvmUnits(value, "gwei")).wei;
  let fees;
  if (source.transaction.fees.kind === "legacy") {
    fees = { kind: "legacy", gas_price: await convert(feesGwei.gas_price) };
  } else {
    const [maximum, priority] = await Promise.all([convert(feesGwei.max_fee_per_gas), convert(feesGwei.max_priority_fee_per_gas)]);
    fees = { kind: "eip1559", max_fee_per_gas: maximum, max_priority_fee_per_gas: priority };
  }
  return startTransactionRescue({ ...sourceConnection(sourceOperation), requestId,
    query: { kind: "preview", source_operation_id: sourceOperation.id, source_digest: source.digest,
      action, fees, gas_limit: gasLimit.trim() || null, block },
  }, options);
}

export async function prepareTransactionRescue({ previewOperation, identityRef, requestId }, options = {}) {
  await requireRescue(options.signal);
  const preview = previewOperation.result?.transaction_rescue?.preview;
  if (!preview?.ready) throw new Error("A ready transaction preview is required before preparation.");
  return prepareEvmWrite({ ...sourceConnection(previewOperation), identityRef, requestId,
    intent: { kind: "replace_observed_transaction", preview_operation_id: previewOperation.id, preview_digest: preview.digest },
  }, options);
}
