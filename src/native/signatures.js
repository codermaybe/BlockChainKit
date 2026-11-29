import { invoke } from "@tauri-apps/api/core";
import { assertNativeProtocol } from "./client.js";

async function local(command, request, { signal } = {}) {
  const protocol = await assertNativeProtocol();
  if (!protocol.capabilities?.includes("evm-message-signatures")) throw new Error("Restart with a Native Core that supports message signatures.");
  if (signal?.aborted) throw new DOMException("View is inactive", "AbortError");
  try { return await invoke(command, { request }); }
  catch (cause) { const error = new Error(cause?.message || "Local signature request failed"); error.code = cause?.code; error.detail = cause?.detail; throw error; }
}
export const inspectSignatureMessage = (intent, options) => local("inspect_signature_message", intent, options);
export const recoverMessageSigner = (request, options) => local("recover_message_signer", request, options);
export const prepareMessageSignature = ({ intent, identityRef, requestId }, options) => local("prepare_message_signature", { intent, identity_ref: identityRef, request_id: requestId }, options);
export const executeMessageSignature = (operation, options) => local("execute_message_signature", { operation_id: operation.id, plan_digest: operation.plan_digest, confirmed: true }, options);
