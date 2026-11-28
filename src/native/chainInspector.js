import { invoke } from "@tauri-apps/api/core";
import { assertNativeProtocol } from "./client.js";

async function local(command, request) {
  const protocol = await assertNativeProtocol();
  if (!protocol.capabilities?.includes("evm-chain-inspector")) throw new Error("Restart with a Native Core that supports chain inspection helpers.");
  try { return await invoke(command, { request }); }
  catch (cause) {
    const error = new Error(cause?.message || "Chain inspection failed");
    error.code = cause?.code;
    error.detail = cause?.detail;
    throw error;
  }
}

export const decodeReceiptLog = (signature, log) => local("decode_receipt_log", { signature, log });
export const inspectAccountCode = (code) => local("inspect_account_code", { code });
export const normalizeAccountQuery = ({ address, block, slot = null }) => local("normalize_account_query", { address, block, slot });
