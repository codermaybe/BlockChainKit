import { invoke } from "@tauri-apps/api/core";
import { assertNativeProtocol } from "./client.js";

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
