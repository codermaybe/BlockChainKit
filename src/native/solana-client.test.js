// @vitest-environment node
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import fixture from "../../fixtures/ipc/solana-batch-start.json";
import { startSolanaReadBatch, getSolanaReadBatch, watchSolanaReadBatch } from "./client.js";
vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn(), isTauri: () => true }));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn() }));
let close;
beforeEach(() => {
  vi.resetAllMocks();
  invoke.mockImplementation(async (command) => command === "handshake" ? { protocol: 16, core: "blockchainkit-native-core" } : { operation: { id: 7 }, rows: [] });
  listen.mockResolvedValue(vi.fn());
});
afterEach(() => { close?.(); close = null; });
it("matches the reviewed Solana request without EVM chain-id coercion or secret fields", async () => {
  await startSolanaReadBatch({ requestId: fixture.request_id, endpoint: fixture.endpoint, expectedGenesisHash: fixture.expected_genesis_hash, addresses: fixture.addresses, asset: fixture.asset, concurrency: fixture.concurrency });
  expect(invoke.mock.calls.at(-1)).toEqual(["start_solana_read_batch", { request: fixture }]);
});
it("queries a durable batch without restarting execution", async () => {
  await getSolanaReadBatch(7);
  expect(invoke.mock.calls.at(-1)).toEqual(["get_solana_read_batch", { operationId: 7 }]);
});
it("releases a late listener registration without hydrating a closed view", async () => {
  let register;
  const unsubscribe = vi.fn(), onSnapshot = vi.fn(), onError = vi.fn();
  listen.mockReturnValueOnce(new Promise(resolve => { register = resolve; }));
  close = watchSolanaReadBatch({ operationId: 7, onSnapshot, onError });
  await vi.waitFor(() => expect(listen).toHaveBeenCalledExactlyOnceWith("engine://operation", expect.any(Function)));
  close();
  register(unsubscribe);
  await vi.waitFor(() => expect(unsubscribe).toHaveBeenCalledTimes(1));
  expect(invoke.mock.calls.some(([command]) => command === "get_solana_read_batch")).toBe(false);
  expect(onSnapshot).not.toHaveBeenCalled();
  expect(onError).not.toHaveBeenCalled();
});
