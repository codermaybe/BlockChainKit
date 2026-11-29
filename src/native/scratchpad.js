import { invoke } from "@tauri-apps/api/core";
import { assertNativeProtocol } from "./client.js";

async function localEvm(command, request, { signal } = {}) {
  const protocol = await assertNativeProtocol();
  if (!protocol.capabilities?.includes("local-evm-inspection")) throw new Error("This application version does not support local EVM inspection.");
  if (signal?.aborted) throw new DOMException("View is inactive", "AbortError");
  try { return await invoke(command, { request }); }
  catch (cause) {
    const error = new Error(cause?.message || "Local EVM calculation failed.");
    error.code = cause?.code; error.detail = cause?.detail;
    throw error;
  }
}
export const calculateStorageSlot = (request, options) => localEvm("calculate_storage_slot", request, options);
export const decodeRawTransaction = (raw, options) => localEvm("decode_raw_transaction", { raw }, options);
export const predictDeploymentAddress = (request, options) => localEvm("predict_deployment_address", request, options);

export async function runScratchpad(request) {
  const protocol = await assertNativeProtocol();
  if (!protocol.capabilities?.includes("local-scratchpad")) throw new Error("This application version does not support the local scratchpad.");
  try { return await invoke("run_scratchpad", { request }); }
  catch (cause) {
    const error = new Error(cause?.message || "Local conversion failed.");
    error.code = cause?.code; error.detail = cause?.detail;
    throw error;
  }
}

export async function readDraftText(path) {
  const protocol = await assertNativeProtocol();
  if (!protocol.capabilities?.includes("local-draft-text")) throw new Error("This application version does not support text file import.");
  try { return await invoke("read_draft_text", { path }); }
  catch (cause) { throw new Error(cause?.message || "Could not read this text file."); }
}
