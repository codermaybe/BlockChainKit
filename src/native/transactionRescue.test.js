import { beforeEach, expect, it, vi } from "vitest";
import { invoke } from "@tauri-apps/api/core";
import { assertNativeProtocol, convertEvmUnits, prepareEvmWrite } from "./client.js";
import { prepareTransactionRescue, previewTransactionRescue, startTransactionRescue } from "./transactionRescue.js";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
vi.mock("./client.js", () => ({ assertNativeProtocol: vi.fn(), convertEvmUnits: vi.fn(), prepareEvmWrite: vi.fn() }));
beforeEach(() => { vi.resetAllMocks(); assertNativeProtocol.mockResolvedValue({ capabilities: ["evm-transaction-rescue"] }); });

it("imports a transaction without a signing identity and preserves a large network ID", async () => {
  await startTransactionRescue({ endpoint: "http://localhost:8545", expectedNetwork: "9007199254740993", query: { kind: "source", hash: `0x${"ab".repeat(32)}` }, requestId: "claim" });
  expect(invoke).toHaveBeenCalledWith("start_transaction_rescue", { request: {
    request_id: "claim", endpoint: "http://localhost:8545", credential_ref: null,
    expected_network: "0x20000000000001", query: { kind: "source", hash: `0x${"ab".repeat(32)}` },
  } });
});

it("previews exact Native-converted Gwei against the frozen source connection and digest", async () => {
  convertEvmUnits.mockImplementation(async value => ({ wei: value === "9007199.254740993" ? "9007199254740993" : "1000000001" }));
  const sourceOperation = { id: 7, plan_snapshot: { endpoint: "https://rpc.example/__bk_session_credential__", expected_network: "0x1" }, result: { transaction_rescue: { kind: "source", source: { digest: "source-digest", transaction: { fees: { kind: "eip1559" } } } } } };
  await previewTransactionRescue({ sourceOperation, action: "speed_up", feesGwei: { max_fee_per_gas: "9007199.254740993", max_priority_fee_per_gas: "1.000000001" }, gasLimit: "9007199254740993", block: "latest", requestId: "preview" });
  expect(convertEvmUnits).toHaveBeenCalledWith("9007199.254740993", "gwei");
  expect(invoke).toHaveBeenCalledWith("start_transaction_rescue", { request: {
    request_id: "preview", endpoint: "https://rpc.example/{credential}", expected_network: "0x1", credential_ref: null,
    query: { kind: "preview", source_operation_id: 7, source_digest: "source-digest", action: "speed_up", fees: { kind: "eip1559", max_fee_per_gas: "9007199254740993", max_priority_fee_per_gas: "1000000001" }, gas_limit: "9007199254740993", block: "latest" },
  } });
});

it("prepares only the immutable ready preview and never broadcasts", async () => {
  const previewOperation = { id: 9, plan_snapshot: { endpoint: "http://localhost:8545", expected_network: "0x1" }, result: { transaction_rescue: { kind: "preview", preview: { ready: true, digest: "preview-digest" } } } };
  await prepareTransactionRescue({ previewOperation, identityRef: "identity", requestId: "prepare" });
  expect(prepareEvmWrite).toHaveBeenCalledWith({ endpoint: "http://localhost:8545", expectedNetwork: "0x1", identityRef: "identity", requestId: "prepare", intent: { kind: "replace_observed_transaction", preview_operation_id: 9, preview_digest: "preview-digest" } }, {});
  expect(invoke).not.toHaveBeenCalled();
  previewOperation.result.transaction_rescue.preview.ready = false;
  await expect(prepareTransactionRescue({ previewOperation, identityRef: "identity" })).rejects.toThrow("ready");
  expect(prepareEvmWrite).toHaveBeenCalledTimes(1);
});

it("rejects unsupported cores and does not dispatch after cancellation during conversion", async () => {
  assertNativeProtocol.mockResolvedValueOnce({ capabilities: [] });
  await expect(startTransactionRescue({})).rejects.toThrow("transaction rescue");
  const controller = new AbortController();
  convertEvmUnits.mockImplementation(async () => { controller.abort(); return { wei: "1000000000" }; });
  const sourceOperation = { id: 7, plan_snapshot: { endpoint: "http://localhost:8545", expected_network: "0x1" }, result: { transaction_rescue: { kind: "source", source: { digest: "source", transaction: { fees: { kind: "legacy" } } } } } };
  await expect(previewTransactionRescue({ sourceOperation, action: "cancel", feesGwei: { gas_price: "1" }, gasLimit: "", block: "pending" }, { signal: controller.signal })).rejects.toThrow("inactive");
  expect(invoke).not.toHaveBeenCalled();
});
