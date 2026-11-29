// @vitest-environment node
import { beforeEach, expect, it, vi } from "vitest";
import { invoke } from "@tauri-apps/api/core";
import { assertNativeProtocol } from "./client.js";
import { calculateStorageSlot, decodeRawTransaction, predictDeploymentAddress, readDraftText, runScratchpad } from "./scratchpad.js";
vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
vi.mock("./client.js", () => ({ assertNativeProtocol: vi.fn() }));
beforeEach(() => { vi.resetAllMocks(); assertNativeProtocol.mockResolvedValue({ capabilities: ["local-scratchpad", "local-draft-text"] }); });
it("keeps scratch input and file access at explicit Native capability boundaries", async () => {
  const request = { kind: "hash", encoding: "function", input: "transfer(address,uint256)" };
  await runScratchpad(request);
  expect(invoke).toHaveBeenLastCalledWith("run_scratchpad", { request });
  await readDraftText("/tmp/addresses.csv");
  expect(invoke).toHaveBeenLastCalledWith("read_draft_text", { path: "/tmp/addresses.csv" });
  assertNativeProtocol.mockResolvedValue({ capabilities: [] });
  await expect(runScratchpad(request)).rejects.toThrow("does not support");
  expect(invoke).toHaveBeenCalledTimes(2);
});

it("sends precise local EVM drafts and rejects late calls after deactivation", async () => {
  assertNativeProtocol.mockResolvedValue({ capabilities: ["local-evm-inspection"] });
  const request = { kind: "dynamic_array", slot: "9007199254740993", index: "999999999999999999999", layout: { kind: "packed", bits: "24" } };
  await calculateStorageSlot(request);
  expect(invoke).toHaveBeenLastCalledWith("calculate_storage_slot", { request });
  await decodeRawTransaction("0x02");
  expect(invoke).toHaveBeenLastCalledWith("decode_raw_transaction", { request: { raw: "0x02" } });
  await predictDeploymentAddress({ kind: "create", deployer: "0x1234", nonce: "9007199254740993" });
  expect(invoke).toHaveBeenLastCalledWith("predict_deployment_address", { request: { kind: "create", deployer: "0x1234", nonce: "9007199254740993" } });
  const controller = new AbortController(); controller.abort();
  await expect(calculateStorageSlot(request, { signal: controller.signal })).rejects.toMatchObject({ name: "AbortError" });
  expect(invoke).toHaveBeenCalledTimes(3);
  assertNativeProtocol.mockResolvedValue({ capabilities: [] });
  await expect(decodeRawTransaction("0x02")).rejects.toThrow("does not support");
});
