// @vitest-environment node
import { beforeEach, expect, it, vi } from "vitest";
import { invoke } from "@tauri-apps/api/core";
import { rpcRead, startRpcInspection, waitForOperation } from "./client.js";
import rpcFixture from "../../fixtures/ipc/rpc-start.json";
vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn(), isTauri: () => true }));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn() }));

beforeEach(() => {
  vi.resetAllMocks();
  invoke.mockImplementation(async (command) => command === "handshake" ? { protocol: 16, core: "blockchainkit-native-core" } : { id: 7, state: "succeeded", result: { kind: "rpc_read", value: '{"number":"0x20000000000001","transactions":[]}' } });
});

it("routes queries through durable Operations and preserves JSON objects and null receipts", async () => {
  expect(await rpcRead({ endpoint: "http://rpc.test", method: "eth_getBlockByNumber", params: ["latest", true], expectedNetwork: 1 })).toEqual({ number: "0x20000000000001", transactions: [] });
  const request = invoke.mock.calls.find(([command]) => command === "start_account_inspection")[1].request;
  expect(request.method).toEqual({ kind: "rpc_read", method: "eth_getBlockByNumber", params: ["latest", true] });
  expect(request.expected_network).toBe("0x1");
  expect(invoke.mock.calls.some(([command]) => command === "rpc_read")).toBe(false);
  invoke.mockResolvedValueOnce({ id: 8, state: "succeeded", result: { kind: "rpc_read", value: "null" } });
  expect(await rpcRead({ endpoint: "http://rpc.test", method: "eth_getTransactionReceipt", params: ["hash"] })).toBeNull();
});

it("keeps cancellation and interruption distinct from successful reads", async () => {
  for (const state of ["cancelled", "interrupted", "failed"]) {
    await expect(waitForOperation({ id: 7, state })).rejects.toMatchObject({ code: `operation_${state}` });
    invoke.mockResolvedValueOnce({ id: 7, state });
    await expect(rpcRead({ endpoint: "http://rpc.test", method: "eth_blockNumber" })).rejects.toThrow(state);
  }
  await expect(waitForOperation({ id: 7, state: "failed", error: { code: "rpc_rejected", message: "node rejected the read", detail: { code: -32000 }, sources: [] } })).rejects.toMatchObject({ code: "rpc_rejected", detail: { code: -32000 } });
});

it("preserves the caller's request identity and opaque connection credential", async () => {
  await startRpcInspection({ endpoint: "http://rpc.test/{credential}", method: "eth_getLogs", params: [{ fromBlock: "0x1", toBlock: "0x2" }], credentialRef: "opaque", requestId: "stable-request" });
  expect(invoke).toHaveBeenLastCalledWith("start_account_inspection", { request: {
    request_id: "stable-request", adapter: { kind: "json_rpc", endpoint: "http://rpc.test/{credential}", credential_ref: "opaque" }, method: { kind: "rpc_read", method: "eth_getLogs", params: [{ fromBlock: "0x1", toBlock: "0x2" }] }, expected_network: null, source_operation_id: null,
  } });
});

it("matches the reviewed Rust RPC request fixture", async () => {
  await startRpcInspection({ endpoint: "https://rpc.example", method: "eth_getBlockByNumber", params: ["latest", true], expectedNetwork: 1, requestId: "rpc-fixture" });
  expect(invoke.mock.calls.at(-1)[1].request).toEqual(rpcFixture);
});

it("refuses to silently round non-standard JSON quantities in the UI projection", async () => {
  invoke.mockImplementation(async (command) => command === "handshake" ? { protocol: 16, core: "blockchainkit-native-core" } : { id: 7, state: "succeeded", result: { kind: "rpc_read", value: '{"large":184467440737095516170}' } });
  await expect(rpcRead({ endpoint: "http://rpc.test", method: "eth_getBlockByNumber", params: ["latest", true] })).rejects.toThrow("numeric precision");
});
