import { beforeEach, expect, it, vi } from "vitest";
import { invoke } from "@tauri-apps/api/core";
import { waitForOperation } from "./client.js";
import { startRpcConsole } from "./rpcConsole.js";
import { durableDebugRead, prepareDebugSimulation, readDebugSimulation } from "./debugTools.js";
import { readDebugClipboard } from "./debugClipboard.js";
vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
vi.mock("./client.js", () => ({ assertNativeProtocol: vi.fn().mockResolvedValue({ protocol: 16 }), waitForOperation: vi.fn() }));
vi.mock("./rpcConsole.js", () => ({ startRpcConsole: vi.fn() }));
beforeEach(() => vi.clearAllMocks());
it("unwraps durable console evidence without numeric coercion", async () => {
  startRpcConsole.mockResolvedValue({ id: 7 });
  waitForOperation.mockResolvedValue({ id: 7, result: { value: JSON.stringify({ response_json: JSON.stringify({ result: "0x20000000000001" }) }) } });
  const signal = new AbortController().signal;
  expect((await durableDebugRead({ rpc: "http://localhost:8545", chainId: "1" }, "eth_getStorageAt", ["address", "slot", "0x1"], signal)).value).toBe("0x20000000000001");
  expect(startRpcConsole).toHaveBeenCalledWith(expect.objectContaining({ method: "eth_getStorageAt", paramsJson: '["address","slot","0x1"]' }), { signal });
});
it("preserves simulation request names and bounded projection", async () => {
  await prepareDebugSimulation({ call: { function: "f()" }, mode: "state_diff" });
  expect(invoke).toHaveBeenLastCalledWith("prepare_debug_simulation", { request: { call: { function: "f()" }, mode: "state_diff" } });
  await readDebugSimulation({ operation_id: 7, offset: 50, limit: 50, watches: [] });
  expect(invoke).toHaveBeenLastCalledWith("read_debug_simulation", { request: { operation_id: 7, offset: 50, limit: 50, watches: [] } });
});
it("does not read clipboard for an already cancelled explicit invocation", async () => {
  const controller = new AbortController(); controller.abort();
  await expect(readDebugClipboard({ signal: controller.signal })).rejects.toHaveProperty("name", "AbortError");
  expect(invoke).not.toHaveBeenCalled();
});
it("redacts native clipboard errors rather than surfacing arbitrary content", async () => {
  invoke.mockRejectedValue({ message: "secret clipboard contents" });
  await expect(readDebugClipboard()).rejects.toThrow("Clipboard unavailable. Paste manually.");
});
