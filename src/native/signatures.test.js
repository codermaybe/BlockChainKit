import { beforeEach, expect, it, vi } from "vitest";
import { invoke } from "@tauri-apps/api/core";
import { assertNativeProtocol } from "./client.js";
import { inspectSignatureMessage, prepareMessageSignature, executeMessageSignature, recoverMessageSigner } from "./signatures.js";
vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
vi.mock("./client.js", () => ({ assertNativeProtocol: vi.fn() }));
beforeEach(() => { vi.resetAllMocks(); assertNativeProtocol.mockResolvedValue({ capabilities: ["evm-message-signatures"] }); });
it("sends the original typed JSON text and exact integer strings to Native", async () => {
  const intent = { kind: "typed_data", json: '{"message":{"value":"9007199254740993"}}' };
  await inspectSignatureMessage(intent);
  expect(invoke).toHaveBeenCalledWith("inspect_signature_message", { request: intent });
  await prepareMessageSignature({ intent, identityRef: "session", requestId: "claim" });
  expect(invoke).toHaveBeenLastCalledWith("prepare_message_signature", { request: { intent, identity_ref: "session", request_id: "claim" } });
});
it("confirms the immutable plan without exposing raw sign_hash", async () => {
  await executeMessageSignature({ id: 7, plan_digest: "digest" });
  expect(invoke).toHaveBeenCalledWith("execute_message_signature", { request: { operation_id: 7, plan_digest: "digest", confirmed: true } });
});
it("recovers locally and refuses missing capability or hidden invocations", async () => {
  const request = { intent: { kind: "personal", encoding: "utf8", message: "Hello" }, signature: "0x123", expected_address: null };
  await recoverMessageSigner(request); expect(invoke).toHaveBeenCalledWith("recover_message_signer", { request });
  invoke.mockClear(); assertNativeProtocol.mockResolvedValue({ capabilities: [] });
  await expect(inspectSignatureMessage(request.intent)).rejects.toThrow("message signatures"); expect(invoke).not.toHaveBeenCalled();
  assertNativeProtocol.mockResolvedValue({ capabilities: ["evm-message-signatures"] });
  await expect(inspectSignatureMessage(request.intent, { signal: AbortSignal.abort() })).rejects.toThrow("inactive"); expect(invoke).not.toHaveBeenCalled();
});
