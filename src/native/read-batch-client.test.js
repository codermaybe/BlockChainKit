// @vitest-environment node
import { beforeEach, expect, it, vi } from "vitest";
import { invoke } from "@tauri-apps/api/core";
import { getEvmReadBatch, startEvmReadBatch } from "./client.js";
import fixture from "../../fixtures/ipc/read-batch-start.json";
vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn(), isTauri: () => true }));
vi.mock("@tauri-apps/api/event", () => ({ listen:vi.fn() }));
beforeEach(() => { vi.resetAllMocks(); invoke.mockImplementation(async (command) => command === "handshake" ? {protocol: 16,core:"blockchainkit-native-core"} : {}); });
it("matches the Rust fixed read-batch fixture and queries records without reexecution", async () => {
  await startEvmReadBatch({endpoint:fixture.endpoint,expectedNetwork:1,addresses:fixture.addresses,asset:fixture.asset,concurrency:2,requestId:fixture.request_id});
  expect(invoke).toHaveBeenLastCalledWith("start_evm_read_batch",{request:fixture});
  await getEvmReadBatch(7);
  expect(invoke).toHaveBeenLastCalledWith("get_evm_read_batch",{operationId:7});
});
