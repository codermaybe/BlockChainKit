import { beforeEach, expect, it, vi } from "vitest";
import { invoke } from "@tauri-apps/api/core";
import { assertNativeProtocol } from "./client.js";
import { decodeBase64 } from "./base64.js";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
vi.mock("./client.js", () => ({ assertNativeProtocol: vi.fn() }));
beforeEach(() => { vi.clearAllMocks(); assertNativeProtocol.mockResolvedValue({ capabilities: ["local-base64-decode"] }); });
it("sends unchanged input to the explicit local command", async () => {
  const result = { byte_length: 1, hex: "0x66", content: { kind: "utf8", text: "f" } };
  invoke.mockResolvedValue(result);
  expect(await decodeBase64(" Zg==\n")).toEqual(result);
  expect(invoke).toHaveBeenCalledExactlyOnceWith("decode_base64", { request: { input: " Zg==\n" } });
});
it("requires the advertised capability", async () => {
  assertNativeProtocol.mockResolvedValue({ capabilities: [] });
  await expect(decodeBase64("Zg==")).rejects.toMatchObject({ code: "unsupported" });
  expect(invoke).not.toHaveBeenCalled();
});
it("preserves structured field errors", async () => {
  invoke.mockRejectedValue({ code: "invalid_request", message: "Invalid Base64", detail: { field: "input", reason: "invalid_base64" }, sources: [] });
  await expect(decodeBase64("bad")).rejects.toMatchObject({ code: "invalid_request", detail: { field: "input", reason: "invalid_base64" } });
});
