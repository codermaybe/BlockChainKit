// @vitest-environment node
import { beforeEach, expect, it, vi } from "vitest";
import { invoke } from "@tauri-apps/api/core";
import fixture from "../../fixtures/ipc/solana-batch-start.json";
import { startSolanaReadBatch, getSolanaReadBatch, watchSolanaReadBatch } from "./client.js";
vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn(), isTauri: () => true }));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn(async () => vi.fn()) }));
beforeEach(() => { vi.resetAllMocks(); invoke.mockImplementation(async (command) => command === "handshake" ? { protocol: 16, core: "blockchainkit-native-core" } : { operation: { id: 7 }, rows: [] }); });
it("matches the reviewed Solana request without EVM chain-id coercion or secret fields", async () => {
  await startSolanaReadBatch({ requestId: fixture.request_id, endpoint: fixture.endpoint, expectedGenesisHash: fixture.expected_genesis_hash, addresses: fixture.addresses, asset: fixture.asset, concurrency: fixture.concurrency });
  expect(invoke.mock.calls.at(-1)).toEqual(["start_solana_read_batch", { request: fixture }]);
});
it("queries a durable batch without restarting execution", async () => {
  await getSolanaReadBatch(7);
  expect(invoke.mock.calls.at(-1)).toEqual(["get_solana_read_batch", { operationId: 7 }]);
});
it("cleans up hydration callbacks after the view closes", async () => {
  const onSnapshot = vi.fn(); const stop = watchSolanaReadBatch({ operationId: 7, onSnapshot, onError: vi.fn() });
  stop(); await new Promise((resolve) => setTimeout(resolve, 0));
  expect(onSnapshot).not.toHaveBeenCalled();
});
