// @vitest-environment node
import { beforeEach, expect, it, vi } from "vitest";
import { invoke } from "@tauri-apps/api/core";
import { executeEvmWriteBatch, prepareEvmWriteBatch, reconcileEvmWriteBatch } from "./client.js";
import fixture from "../../fixtures/ipc/batch-prepare.json";
vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn(), isTauri: () => true }));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn() }));
beforeEach(() => {
  vi.resetAllMocks();
  invoke.mockImplementation(async (command) => command === "handshake" ? { protocol: 16, core: "blockchainkit-native-core" } : command === "prepare_evm_write_batch" ? {id:8,state:"succeeded",plan_snapshot:{kind:"evm_write_preparation"},result:{kind:"write_preparation",value:JSON.stringify({operation_id:7,plan_digest:"frozen-parent"})}} : {operation:{id:7,source_operation_id:8,plan_digest:"frozen-parent"}});
});
it("matches the Rust batch fixture and authorizes the immutable parent digest once", async () => {
  await prepareEvmWriteBatch({ endpoint: fixture.endpoint, identityRef: fixture.identity_ref, expectedNetwork: 1, requestId: fixture.request_id, intents: fixture.intents });
  expect(invoke).toHaveBeenCalledWith("prepare_evm_write_batch", { request: fixture });
  await executeEvmWriteBatch({ id: 7, plan_digest: "frozen-parent" });
  expect(invoke).toHaveBeenLastCalledWith("execute_evm_write_batch", { request: { operation_id: 7, plan_digest: "frozen-parent", confirmed: true } });
  await reconcileEvmWriteBatch(7);
  expect(invoke).toHaveBeenLastCalledWith("reconcile_evm_write_batch", { operationId: 7, credentialRef: null });
  expect(invoke.mock.calls.some(([command]) => command === "send_evm_transaction")).toBe(false);
});
