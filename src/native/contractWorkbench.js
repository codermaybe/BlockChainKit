import { invoke } from "@tauri-apps/api/core";
import { assertNativeProtocol } from "./client.js";

async function local(command, request) {
  const protocol = await assertNativeProtocol();
  if (!protocol.capabilities?.includes("evm-contract-workbench")) throw new Error("Restart with a Native Core that supports contract simulation.");
  try { return await invoke(command, { request }); }
  catch (cause) { const error = new Error(cause?.message || "Contract draft could not be processed"); error.code = cause?.code; error.detail = cause?.detail; throw error; }
}
const abiText = abi => typeof abi === "string" ? abi : JSON.stringify(abi);
export const encodeContractCalldata = ({ abi, functionName, args }) => local("encode_contract_calldata", { abi: abiText(abi), function: functionName, args });
export const prepareContractSimulation = ({ abi, functionName, args, address, from = null, block = "latest", value = "0", stateOverrides = [] }) => local("prepare_contract_simulation", { abi: abiText(abi), function: functionName, args, address, from, block, value, state_overrides: stateOverrides });
export const decodeContractOutput = (signature, data) => local("decode_contract_output", { signature, data });
export const decodeContractRevert = (abi, data) => local("decode_contract_revert", { abi: abiText(abi), data });
