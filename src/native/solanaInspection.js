import { invoke } from "@tauri-apps/api/core";
import { assertNativeProtocol } from "./client.js";
export async function startSolanaInspection({ endpoint, expectedGenesisHash, query, requestId = globalThis.crypto.randomUUID() }) {
  const protocol = await assertNativeProtocol();
  if (!protocol.capabilities?.includes("solana-inspection")) throw new Error("This application version does not support Solana inspection.");
  try { return await invoke("start_solana_inspection", { request: { request_id: requestId, endpoint, expected_genesis_hash: expectedGenesisHash, query } }); }
  catch (cause) { const error = new Error(cause?.message || "Solana inspection failed."); error.code = cause?.code; error.detail = cause?.detail; throw error; }
}
