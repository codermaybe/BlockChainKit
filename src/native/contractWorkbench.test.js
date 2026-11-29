// @vitest-environment node
import { beforeEach, expect, it, vi } from "vitest";
import { invoke } from "@tauri-apps/api/core";
import { assertNativeProtocol } from "./client.js";
import { prepareContractSimulation, encodeContractCalldata, decodeContractOutput, decodeContractRevert } from "./contractWorkbench.js";
vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
vi.mock("./client.js", () => ({ assertNativeProtocol: vi.fn() }));
beforeEach(() => { vi.resetAllMocks(); assertNativeProtocol.mockResolvedValue({ capabilities: ["evm-contract-workbench"] }); invoke.mockResolvedValue({}); });
it("sends exact draft strings through local Native methods without an identity", async () => {
  await prepareContractSimulation({ abi: ["function test(uint256)"], functionName: "test(uint256)", args: ["9007199254740993"], address: "to", from: "multisig", block: "9007199254740993", value: "0.000000000000000001" });
  expect(invoke).toHaveBeenLastCalledWith("prepare_contract_simulation", { request: { abi: '["function test(uint256)"]', function: "test(uint256)", args: ["9007199254740993"], address: "to", from: "multisig", block: "9007199254740993", value: "0.000000000000000001", state_overrides: [] } });
  await encodeContractCalldata({ abi: "abi", functionName: "test()", args: [] });
  expect(invoke).toHaveBeenLastCalledWith("encode_contract_calldata", { request: { abi: "abi", function: "test()", args: [] } });
  await decodeContractOutput("test()(uint256)", "0xff");
  expect(invoke).toHaveBeenLastCalledWith("decode_contract_output", { request: { signature: "test()(uint256)", data: "0xff" } });
  await decodeContractRevert("abi", { data: "0xdeadbeef" });
  expect(invoke).toHaveBeenLastCalledWith("decode_contract_revert", { request: { abi: "abi", data: { data: "0xdeadbeef" } } });
});
it("does not invoke unsupported Native versions", async () => {
  assertNativeProtocol.mockResolvedValueOnce({ capabilities: [] });
  await expect(encodeContractCalldata({ abi: "[]", functionName: "test()", args: [] })).rejects.toThrow("Restart");
  expect(invoke).not.toHaveBeenCalled();
});
