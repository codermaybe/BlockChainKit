// @vitest-environment node
import { beforeEach, expect, it, vi } from "vitest";
import { invoke } from "@tauri-apps/api/core";
import { assertNativeProtocol } from "./client.js";
import { describeRpcConsole, rpcConsoleCurl, startRpcConsole, startDevNodeAction } from "./rpcConsole.js";
vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
vi.mock("./client.js", () => ({ assertNativeProtocol: vi.fn() }));
beforeEach(() => { vi.resetAllMocks(); assertNativeProtocol.mockResolvedValue({ capabilities: ["evm-rpc-console"] }); invoke.mockResolvedValue({ id: 1 }); });

it("preserves exact JSON text and makes confirmation explicit at the Native boundary", async () => {
  const paramsJson = "[18446744073709551615]";
  await describeRpcConsole({ method: "evm_increaseTime", paramsJson });
  expect(invoke).toHaveBeenLastCalledWith("describe_rpc_console", { request: { method: "evm_increaseTime", params_json: paramsJson } });
  await startRpcConsole({ endpoint: "http://localhost:8545", expectedNetwork: "31337", method: "evm_increaseTime", paramsJson, requestId: "once", confirmed: true });
  expect(invoke).toHaveBeenLastCalledWith("start_rpc_console", { request: { request_id: "once", endpoint: "http://localhost:8545", expected_network: "0x7a69", credential_ref: null, method: "evm_increaseTime", params_json: paramsJson, confirmed: true } });
});

it("requires the Console capability and preserves structured errors", async () => {
  assertNativeProtocol.mockResolvedValueOnce({ capabilities: [] });
  await expect(describeRpcConsole({ method: "x", paramsJson: "[]" })).rejects.toMatchObject({ code: "unsupported" });
  expect(invoke).not.toHaveBeenCalled();
  invoke.mockRejectedValueOnce({ code: "invalid_request", message: "Not an array", detail: { field: "params" } });
  await expect(describeRpcConsole({ method: "x", paramsJson: "{}" })).rejects.toMatchObject({ code: "invalid_request", detail: { field: "params" } });
});

it("quotes shell metacharacters as data and leaves authenticated endpoints in a shell variable", () => {
  const command = rpcConsoleCurl("http://localhost:8545/a'b", '{"value":"$(echo unsafe)`uname`a\'b"}');
  expect(command).toContain("'http://localhost:8545/a'\\''b'");
  expect(command).toContain("--data-raw '{\"value\":\"$(echo unsafe)`uname`a'\\''b\"}'");
  expect(command).not.toContain("\n+");
  const credential = rpcConsoleCurl("http://node/{credential}", "[]");
  expect(credential).toContain('POST "$RPC_URL"');
  expect(credential).not.toContain("{credential}");
});

it("does not dispatch after a view aborts during handshake", async () => {
  let resolve; assertNativeProtocol.mockReturnValueOnce(new Promise(done => { resolve = done; }));
  const controller = new AbortController();
  const promise = startRpcConsole({ endpoint: "http://localhost:8545", expectedNetwork: 31337, method: "eth_blockNumber", paramsJson: "[]" }, { signal: controller.signal });
  controller.abort(); resolve({ capabilities: ["evm-rpc-console"] });
  await expect(promise).rejects.toMatchObject({ name: "AbortError" });
  expect(invoke).not.toHaveBeenCalled();
});

it("normalizes decimal chain IDs for typed development actions at the same IPC boundary", async () => {
  await startDevNodeAction({ endpoint: "http://localhost:8545", expectedNetwork: "31337", action: { kind: "snapshot" }, requestId: "snapshot-once", confirmed: true });
  expect(invoke).toHaveBeenLastCalledWith("start_dev_node_action", { request: { endpoint: "http://localhost:8545", expected_network: "0x7a69", action: { kind: "snapshot" }, request_id: "snapshot-once", confirmed: true } });
});
