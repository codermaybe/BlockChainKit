// @vitest-environment node
import { beforeEach, expect, it, vi } from "vitest";
import { invoke } from "@tauri-apps/api/core";
import fixture from "../../fixtures/ipc/evm-draft-tools.json";
import { describeEvmAbi, convertEvmUnits } from "./client.js";
vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn(), isTauri: () => true }));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn() }));
beforeEach(() => invoke.mockImplementation(async (command) => command === "handshake" ? { protocol: 16, core: "blockchainkit-native-core" } : command === "describe_evm_abi" ? fixture.description : fixture.units));
it("uses the shared Native ABI fixture without JavaScript parsing or SDK objects", async () => {
  expect(await describeEvmAbi(fixture.abi)).toEqual(fixture.description);
  expect(invoke).toHaveBeenCalledWith("describe_evm_abi", { request: { abi: JSON.stringify(fixture.abi) } });
  await describeEvmAbi("invalid JSON draft");
  expect(invoke).toHaveBeenLastCalledWith("describe_evm_abi", { request: { abi: "invalid JSON draft" } });
});
it("passes exact decimal strings and Native errors across the units boundary", async () => {
  expect(await convertEvmUnits(fixture.conversion.value, fixture.conversion.unit)).toEqual(fixture.units);
  expect(invoke).toHaveBeenCalledWith("convert_evm_units", { request: fixture.conversion });
  invoke.mockRejectedValueOnce({ code: "invalid_request", message: "precision exceeded" });
  await expect(convertEvmUnits("1.0000000001", "gwei")).rejects.toMatchObject({ code: "invalid_request", message: "precision exceeded" });
});
