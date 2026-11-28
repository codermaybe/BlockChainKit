import { beforeEach, expect, it, vi } from "vitest";
import { assertNativeProtocol, prepareEvmWrite } from "./client.js";
import { prepareAdvancedTransfer, prepareTransactionReplacement } from "./advancedTransfer.js";
vi.mock("./client.js", () => ({ assertNativeProtocol: vi.fn(), prepareEvmWrite: vi.fn() }));
beforeEach(() => { vi.resetAllMocks(); assertNativeProtocol.mockResolvedValue({ capabilities: ["evm-advanced-transfers"] }); });
it("passes exact advanced quantities without number conversion", async () => {
  const request = { intent: { kind: "advanced_transfer", options: { nonce: "9007199254740993", max_fee_per_gas_gwei: "1.000000001" } } };
  await prepareAdvancedTransfer(request);
  expect(prepareEvmWrite).toHaveBeenCalledWith(request, undefined);
});
it("prepares a replacement against the original endpoint and operation", async () => {
  const operation = { id: 7, plan_snapshot: { endpoint: "https://rpc.example/__bk_session_credential__", transaction: { chain_id: "1" } } };
  await prepareTransactionReplacement({ operation, identityRef: "identity", action: "cancel", feeIncreasePercent: "20", requestId: "claim" });
  expect(prepareEvmWrite).toHaveBeenCalledWith({ endpoint: "https://rpc.example/{credential}", expectedNetwork: "1", identityRef: "identity", requestId: "claim",
    intent: { kind: "replace_transaction", source_operation_id: 7, action: "cancel", fee_increase_percent: "20" } }, undefined);
});
it("refuses an older native core before preparation", async () => {
  assertNativeProtocol.mockResolvedValue({ capabilities: [] });
  await expect(prepareAdvancedTransfer({})).rejects.toThrow("advanced transfers");
  expect(prepareEvmWrite).not.toHaveBeenCalled();
});
