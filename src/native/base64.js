import { invoke } from "@tauri-apps/api/core";
import { assertNativeProtocol } from "./client.js";

export async function decodeBase64(input) {
  const protocol = await assertNativeProtocol();
  if (!protocol.capabilities?.includes("local-base64-decode")) {
    const error = new Error("This application version does not support Base64 decoding.");
    error.code = "unsupported";
    throw error;
  }
  try { return await invoke("decode_base64", { request: { input } }); }
  catch (cause) {
    const error = new Error(cause?.message || "Base64 decoding failed.");
    error.code = cause?.code;
    error.detail = cause?.detail;
    error.sources = cause?.sources;
    throw error;
  }
}
