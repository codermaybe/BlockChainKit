import { invoke } from "@tauri-apps/api/core";
import { assertNativeProtocol } from "./client.js";
async function call(command, request) {
  const protocol = await assertNativeProtocol();
  if (!protocol.capabilities?.includes("local-address-labels")) throw new Error("Address labels require a matching Native Core.");
  try { return await invoke(command, request ? { request } : {}); }
  catch (cause) { throw Object.assign(new Error(cause?.message || "Address book request failed"), { code: cause?.code, detail: cause?.detail }); }
}
export const listAddressLabels = () => call("address_labels");
export const saveAddressLabel = request => call("save_address_label", { ...request, chain_id: `0x${BigInt(request.chain_id).toString(16)}` });
export const deleteAddressLabel = request => call("delete_address_label", { ...request, chain_id: `0x${BigInt(request.chain_id).toString(16)}` });
export const labelNetworkKey = network => { try { return `0x${BigInt(network).toString(16)}`; } catch { return null; } };
