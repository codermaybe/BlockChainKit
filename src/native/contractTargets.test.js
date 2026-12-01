// @vitest-environment node
import { beforeEach, expect, it, vi } from "vitest";
import { invoke } from "@tauri-apps/api/core";
import { assertNativeProtocol } from "./client.js";
import { listContractTargets, saveContractTarget, deleteContractTarget } from "./contractTargets.js";
vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
vi.mock("./client.js", () => ({ assertNativeProtocol: vi.fn() }));
beforeEach(() => { vi.clearAllMocks(); assertNativeProtocol.mockResolvedValue({ capabilities: ["saved-contract-targets"] }); invoke.mockResolvedValue([]); });
it("normalizes exact chain IDs for saving and restoring a contract", async () => {
  const context = { chainId: "9007199254740993", endpoint: "http://local.test" };
  await listContractTargets(context);
  expect(invoke).toHaveBeenLastCalledWith("contract_targets", { request: { chain_id: "0x20000000000001", endpoint: context.endpoint } });
  await saveContractTarget({ ...context, address: "0xabc", name: "Token", abi: ["function foo()"] });
  expect(invoke).toHaveBeenLastCalledWith("save_contract_target", { request: { chain_id: "0x20000000000001", endpoint: context.endpoint, address: "0xabc", name: "Token", abi: '["function foo()"]' } });
  await deleteContractTarget("bookmark-v1:abc");
  expect(invoke).toHaveBeenLastCalledWith("delete_contract_target", { id: "bookmark-v1:abc" });
});
