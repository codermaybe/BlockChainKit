// @vitest-environment node
import { beforeEach, expect, it, vi } from "vitest";
import { invoke } from "@tauri-apps/api/core";
import fixture from "../../fixtures/ipc/evm-codec.json";
import { decodeEvmAbi, describeEvmCodecSignature, encodeEvmAbi } from "./client.js";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn(), isTauri: () => true }));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn() }));
beforeEach(() => { vi.resetModules(); invoke.mockImplementation(async (command) => command === "handshake" ? { protocol: 16, core: "blockchainkit-native-core", capabilities: ["evm-abi-codec"] } : fixture.schema); });

it("passes explicit codec layouts and exact draft strings through the Native boundary", async () => {
  expect(await describeEvmCodecSignature(fixture.signature, fixture.mode)).toEqual(fixture.schema);
  expect(invoke).toHaveBeenLastCalledWith("describe_evm_codec_signature", { request: { signature: fixture.signature, mode: fixture.mode } });
  await encodeEvmAbi(fixture.signature, fixture.mode, fixture.args);
  expect(invoke).toHaveBeenLastCalledWith("encode_evm_abi", { request: { signature: fixture.signature, mode: fixture.mode, args: fixture.args } });
  await decodeEvmAbi(fixture.signature, fixture.mode, fixture.data);
  expect(invoke).toHaveBeenLastCalledWith("decode_evm_abi", { request: { signature: fixture.signature, mode: fixture.mode, data: fixture.data } });
});

it("preserves structured Native parameter errors", async () => {
  invoke.mockImplementation(async (command) => {
    if (command === "handshake") return { protocol: 16, core: "blockchainkit-native-core", capabilities: ["evm-abi-codec"] };
    throw { code: "invalid_request", message: "Parameter 2 is invalid for uint8", detail: { field: "args", parameter_index: 1 } };
  });
  await expect(encodeEvmAbi("f(uint256,uint8)", "parameters", ["9007199254740993", "256"]))
    .rejects.toMatchObject({ code: "invalid_request", detail: { field: "args", parameter_index: 1 } });
});

it("rejects an older Native Core before sending unsupported codec commands", async () => {
  const client = await import("./client.js");
  invoke.mockImplementation(async () => ({ protocol: 16, core: "blockchainkit-native-core", capabilities: [] }));
  await expect(client.describeEvmCodecSignature("f(uint256)", "parameters")).rejects.toMatchObject({ code: "unsupported" });
  expect(invoke).toHaveBeenLastCalledWith("handshake");
});
