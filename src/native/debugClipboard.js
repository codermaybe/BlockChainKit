import { invoke } from "@tauri-apps/api/core";

// Call only inside the explicit Cmd/Ctrl-K handler; never during mount or focus.
export async function readDebugClipboard({ signal } = {}) {
  signal?.throwIfAborted();
  try {
    const value = await invoke("read_debug_clipboard");
    signal?.throwIfAborted();
    if (typeof value !== "string" || value.length > 131072) throw new Error("Clipboard exceeds the debugging input limit.");
    return value;
  } catch (cause) {
    if (cause?.name === "AbortError") throw cause;
    throw new Error("Clipboard unavailable. Paste manually.");
  }
}
