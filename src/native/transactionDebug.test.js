// @vitest-environment node
import { beforeEach, expect, it, vi } from "vitest";
import { invoke } from "@tauri-apps/api/core";
import { assertNativeProtocol } from "./client.js";
import { startTransactionDebug } from "./transactionDebug.js";
import fixture from "../../fixtures/ipc/transaction-debug.json";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
vi.mock("./client.js", () => ({ assertNativeProtocol: vi.fn() }));
const draft = {
  endpoint: "http://rpc.test", expectedNetwork: "9007199254740993", hash: `0x${"11".repeat(32)}`,
  focusAddress: `0x${"22".repeat(20)}`, abiSelection: { scanId: "scan-current", relativePath: "Token.json", expectedFileDigest: "file-digest" }, requestId: "debug-1",
};
beforeEach(() => {
  vi.clearAllMocks();
  assertNativeProtocol.mockResolvedValue({ capabilities: ["evm-transaction-debug"] });
  invoke.mockResolvedValue({ id: 7, state: "prepared" });
});

it("passes a pinned directory choice and exact network, without requesting trace by default", async () => {
  expect(await startTransactionDebug(draft)).toEqual({ id: 7, state: "prepared" });
  expect(invoke).toHaveBeenCalledExactlyOnceWith("start_transaction_debug", { request: {
    request_id: "debug-1", endpoint: "http://rpc.test", credential_ref: null, expected_network: "0x20000000000001",
    hash: draft.hash, focus_address: draft.focusAddress,
    abi: { scan_id: "scan-current", relative_path: "Token.json", expected_file_digest: "file-digest" }, trace: false,
  } });
});

it("requests original transaction tracing only for an explicit new operation", async () => {
  await startTransactionDebug({ ...draft, trace: true, requestId: "debug-trace-2", credentialRef: "session-ref" });
  expect(invoke.mock.calls[0][1].request).toMatchObject({ trace: true, request_id: "debug-trace-2", credential_ref: "session-ref" });
});

it("preserves stale-file errors and does not retry a request", async () => {
  invoke.mockRejectedValue({ code: "invalid_request", message: "Scan is stale", detail: { kind: "stale" } });
  await expect(startTransactionDebug(draft)).rejects.toMatchObject({ code: "invalid_request", detail: { kind: "stale" } });
  expect(invoke).toHaveBeenCalledTimes(1);
});

it("fails before invoking when Native does not support debugging", async () => {
  assertNativeProtocol.mockResolvedValue({ capabilities: [] });
  await expect(startTransactionDebug(draft)).rejects.toMatchObject({ code: "unsupported" });
  expect(invoke).not.toHaveBeenCalled();
});

it("uses the shared Rust request and typed result contract without interpreting ABI data", async () => {
  const request = fixture.request;
  const operation = { id: 21, state: "succeeded", result: { transaction_debug: fixture.result } };
  invoke.mockResolvedValue(operation);
  expect(await startTransactionDebug({
    endpoint: request.endpoint, expectedNetwork: "1", hash: request.hash, focusAddress: request.focus_address,
    abiSelection: { scanId: request.abi.scan_id, relativePath: request.abi.relative_path, expectedFileDigest: request.abi.expected_file_digest },
    requestId: request.request_id,
  })).toEqual(operation);
  expect(invoke).toHaveBeenCalledExactlyOnceWith("start_transaction_debug", { request });
});

it("passes inline ABI for preset, pasted, single-file and saved contract drafts", async () => {
  await startTransactionDebug({ ...draft, abiSelection: undefined, abi: '["function foo()"]' });
  expect(invoke.mock.calls[0][1].request.abi).toEqual({ abi: '["function foo()"]' });
});
