// @vitest-environment node
import { beforeEach, expect, it, vi } from "vitest";
import { invoke } from "@tauri-apps/api/core";
import { startTransactionInspection, startPendingTransactions, getPendingTransactions, resumePendingTransactions } from "./client.js";
vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn(), isTauri: () => true }));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn() }));
beforeEach(() => { vi.resetAllMocks(); invoke.mockImplementation(async (command) => command === "handshake" ? { protocol: 16, core: "blockchainkit-native-core" } : { id: 7 }); });
it("preserves exact transaction hash and chain identity at the finite boundary", async () => {
  const hash = `0x${"ab".repeat(32)}`;
  await startTransactionInspection({ endpoint: "http://rpc.test", expectedNetwork: "9007199254740993", hash, requestId: "inspect" });
  expect(invoke).toHaveBeenCalledWith("start_account_inspection", { request: {
    request_id: "inspect", adapter: { kind: "json_rpc", endpoint: "http://rpc.test", credential_ref: null }, method: { kind: "transaction_inspection", hash }, expected_network: "0x20000000000001", source_operation_id: null,
  } });
});
it("passes frozen pending budgets and resumes only by durable source identity", async () => {
  await startPendingTransactions({ endpoint: "http://rpc.test", expectedNetwork: "1", requestId: "observe", pollIntervalMs: 1000, maxDurationMs: 30000, maxHashes: 20 });
  expect(invoke).toHaveBeenCalledWith("start_pending_transactions", { request: { request_id: "observe", endpoint: "http://rpc.test", credential_ref: null, expected_network: "0x1", poll_interval_ms: 1000, max_duration_ms: 30000, max_hashes: 20 } });
  await getPendingTransactions(7);
  expect(invoke).toHaveBeenCalledWith("get_pending_transactions", { operationId: 7 });
  await resumePendingTransactions({ id: 7, plan_digest: "digest" }, "credential-ref");
  expect(invoke).toHaveBeenCalledWith("resume_pending_transactions", { request: { operation_id: 7, plan_digest: "digest", credential_ref: "credential-ref" } });
});
