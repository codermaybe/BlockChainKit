import { assertNativeProtocol, prepareEvmWrite } from "./client.js";

async function requireAdvancedTransfers() {
  const reply = await assertNativeProtocol();
  if (!reply.capabilities?.includes("evm-advanced-transfers")) {
    throw new Error("Native Core does not support advanced transfers. Restart with matching application files.");
  }
}

export async function prepareAdvancedTransfer(request, options) {
  await requireAdvancedTransfers();
  return prepareEvmWrite(request, options);
}

export async function prepareTransactionReplacement({ operation, identityRef, action, feeIncreasePercent, requestId }, options) {
  await requireAdvancedTransfers();
  return prepareEvmWrite({
    endpoint: operation.plan_snapshot.endpoint.replace("__bk_session_credential__", "{credential}"),
    expectedNetwork: operation.plan_snapshot.transaction.chain_id,
    identityRef,
    requestId,
    intent: { kind: "replace_transaction", source_operation_id: operation.id, action, fee_increase_percent: feeIncreasePercent },
  }, options);
}
