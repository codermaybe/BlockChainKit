import { invoke } from "@tauri-apps/api/core";
import { assertNativeProtocol } from "./client.js";

export async function powerRequest(command, request, { signal } = {}) {
  await assertNativeProtocol();
  if (signal?.aborted) throw new DOMException("View is inactive", "AbortError");
  try { return await invoke(command, { request }); }
  catch (cause) { throw new Error(cause?.message || "Local tool request failed"); }
}
export const computePowerTool = (request, options) => powerRequest("power_tool", request, options);
export const inspectSignatureComponents = (request, options) => powerRequest("signature_components", request, options);
export const deriveEphemeralAccounts = (request, options) => powerRequest("derive_ephemeral_accounts", request, options);
export const startVanity = (request, options) => powerRequest("vanity_start", request, options);
export const pollVanity = jobId => invoke("vanity_poll", { jobId });
export const cancelVanity = jobId => invoke("vanity_cancel", { jobId });
