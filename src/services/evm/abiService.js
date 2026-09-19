import { ethers } from "ethers";

function normalizeAbi(abiInput) {
  if (typeof abiInput === "string") {
    return JSON.parse(abiInput);
  }
  if (Array.isArray(abiInput)) {
    return abiInput;
  }
  throw new Error("ABI 必须是 JSON 字符串或数组");
}

export function parseAbi(abiInput) {
  const abi = normalizeAbi(abiInput);
  const iface = new ethers.Interface(abi);
  const fragments = iface.fragments || [];

  return {
    abi,
    functions: fragments
      .filter((fragment) => fragment.type === "function")
      .map((fragment) => ({
        name: fragment.name,
        signature: fragment.format(),
        inputs: fragment.inputs.map((input) => ({
          name: input.name,
          type: input.type,
        })),
        outputs: fragment.outputs.map((output) => ({
          name: output.name,
          type: output.type,
        })),
        stateMutability: fragment.stateMutability,
        isReadOnly:
          fragment.stateMutability === "view" || fragment.stateMutability === "pure",
      })),
    events: fragments
      .filter((fragment) => fragment.type === "event")
      .map((fragment) => ({
        name: fragment.name,
        signature: fragment.format(),
        inputs: fragment.inputs.map((input) => ({
          name: input.name,
          type: input.type,
          indexed: input.indexed,
        })),
      })),
  };
}
