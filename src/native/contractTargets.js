import { invoke } from "@tauri-apps/api/core";
import { assertNativeProtocol } from "./client.js";
async function call(command, args) {
  const protocol = await assertNativeProtocol();
  if (!protocol.capabilities?.includes("saved-contract-targets")) throw new Error("Saved contracts require a matching Native Core.");
  try { return await invoke(command, args); }
  catch (cause) { throw Object.assign(new Error(cause?.message || "Saved contract request failed"), { code: cause?.code }); }
}
export const listContractTargets = ({ chainId, endpoint }) => call("contract_targets", { request: { chain_id: `0x${BigInt(chainId).toString(16)}`, endpoint } });
export const saveContractTarget = ({ chainId, endpoint, address, name, abi }) => call("save_contract_target", { request: { chain_id: `0x${BigInt(chainId).toString(16)}`, endpoint, address, name, abi: typeof abi === "string" ? abi : JSON.stringify(abi) } });
export const deleteContractTarget = id => call("delete_contract_target", { id });
