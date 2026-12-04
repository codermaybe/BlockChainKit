import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { invoke, isTauri } from "@tauri-apps/api/core";
import { assertNativeProtocol, bindConnectionCredential, forgetConnectionCredential, getConnectionStatus } from "./client.js";
import { listAddressLabels } from "./addressBook.js";
import { inspectPublicRpc } from "./publicRpc.js";
import { isNativeRuntimeAvailable, nativeRuntimeRequiredMessage } from "./runtime.js";

// Keep the real runtime detector: jsdom is a browser preview with no Tauri bridge.
vi.mock("@tauri-apps/api/core", async (importOriginal) => ({ ...await importOriginal(), invoke: vi.fn() }));

const originalLanguage = document.documentElement.lang;
beforeEach(() => { vi.resetAllMocks(); });
afterEach(() => { document.documentElement.lang = originalLanguage; });

it("detects a browser without fabricating a Native bridge", () => {
  expect(isTauri()).toBe(false);
  expect(isNativeRuntimeAvailable()).toBe(false);
});

it.each([
  ["protocol handshake", () => assertNativeProtocol()],
  ["credential status / endpoint validation", () => getConnectionStatus({ family: "evm_rpc", endpoint: "https://rpc.example" })],
  ["credential binding", () => bindConnectionCredential({ family: "evm_rpc", endpoint: "https://rpc.example/{credential}" }, "session-secret")],
  ["credential forgetting", () => forgetConnectionCredential({ family: "evm_rpc", endpoint: "https://rpc.example/{credential}" })],
  ["manual public RPC test", () => inspectPublicRpc({ endpoint: "https://rpc.example", chainId: 1 })],
  ["address book loading", () => listAddressLabels()],
])("rejects %s explicitly before IPC in browser previews", async (_name, request) => {
  await expect(request()).rejects.toMatchObject({ code: "native_runtime_unavailable", message: nativeRuntimeRequiredMessage() });
  expect(invoke).not.toHaveBeenCalled();
});

it.each([
  ["zh-CN", "桌面应用的 Native 运行时"],
  ["en", "BlockchainKit desktop app's Native runtime"],
])("provides a clear desktop-required explanation in %s", (locale, explanation) => {
  expect(nativeRuntimeRequiredMessage(locale)).toContain(explanation);
});

it("uses the browser document language for a rejected Native request", async () => {
  document.documentElement.lang = "zh-CN";
  await expect(getConnectionStatus({ family: "evm_rpc", endpoint: "https://rpc.example" })).rejects.toMatchObject({
    code: "native_runtime_unavailable",
    message: nativeRuntimeRequiredMessage("zh-CN"),
  });
  expect(invoke).not.toHaveBeenCalled();
});
