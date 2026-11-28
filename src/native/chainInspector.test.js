// @vitest-environment node
import { beforeEach, expect, it, vi } from "vitest";
import { invoke } from "@tauri-apps/api/core";
import { assertNativeProtocol } from "./client.js";
import { decodeReceiptLog, inspectAccountCode, normalizeAccountQuery } from "./chainInspector.js";
vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
vi.mock("./client.js", () => ({ assertNativeProtocol: vi.fn() }));
beforeEach(() => { vi.resetAllMocks(); assertNativeProtocol.mockResolvedValue({ capabilities: ["evm-chain-inspector"] }); invoke.mockResolvedValue({}); });
it("passes local evidence unchanged and never starts a network operation", async () => {
  const log = { address: "raw", topics: ["topic"], data: "bytes" };
  await decodeReceiptLog("Paid(address indexed sender)", log);
  expect(invoke).toHaveBeenLastCalledWith("decode_receipt_log", { request: { signature: "Paid(address indexed sender)", log } });
  await normalizeAccountQuery({ address: "raw", block: "9007199254740993", slot: "0xffff" });
  expect(invoke).toHaveBeenLastCalledWith("normalize_account_query", { request: { address: "raw", block: "9007199254740993", slot: "0xffff" } });
  await inspectAccountCode("0xef0100");
  expect(invoke).toHaveBeenLastCalledWith("inspect_account_code", { request: { code: "0xef0100" } });
});
it("rejects an older Native Core before sending commands", async () => {
  assertNativeProtocol.mockResolvedValueOnce({ capabilities: [] });
  await expect(inspectAccountCode("0x")).rejects.toThrow("Restart");
  expect(invoke).not.toHaveBeenCalled();
});
