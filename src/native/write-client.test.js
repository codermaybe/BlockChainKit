// @vitest-environment node
import { beforeEach, expect, it, vi } from "vitest";
import { invoke } from "@tauri-apps/api/core";
vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn() }));

beforeEach(() => { vi.resetModules(); vi.resetAllMocks(); });

it("imports a secret only once and sends an opaque identity plus intent to preparation", async () => {
  const client = await import("./client.js");
  invoke.mockImplementation(async (command) => command === "handshake" ? { protocol: 3, core: "blockchainkit-native-core" } : { reference: "session-reference", address: "public-address" });
  const identity = await client.importSessionIdentity("synthetic-session-input");
  await client.prepareEvmWrite({ endpoint: "http://rpc.test", identityRef: identity.reference, expectedNetwork: 1, requestId: "write-request", intent: { kind: "contract_call", to: "public-target", abi: ["function submit(uint256)"], function: "submit(uint256)", args: ["1"] } });
  const request = invoke.mock.calls.find(([command]) => command === "prepare_evm_write")[1].request;
  expect(request.identity_ref).toBe("session-reference");
  expect(request.expected_network).toBe("0x1");
  expect(JSON.parse(request.intent.abi)).toEqual(["function submit(uint256)"]);
  expect(JSON.stringify(request)).not.toContain("synthetic-session-input");
});

it("authorizes the exact stored digest and stops waiting at a pending write outcome", async () => {
  const client = await import("./client.js");
  const record = { id: 7, plan_digest: "immutable-digest", state: "submitted", result: { value: "known-hash" } };
  invoke.mockImplementation(async (command) => command === "handshake" ? { protocol: 3, core: "blockchainkit-native-core" } : record);
  await client.executeEvmWrite(record);
  expect(invoke).toHaveBeenCalledWith("execute_evm_write", { request: { operation_id: 7, plan_digest: "immutable-digest", confirmed: true } });
  expect(await client.waitForOperation(record)).toEqual(record);
});

it("refuses protocol mismatches before sending secret material", async () => {
  const client = await import("./client.js");
  invoke.mockResolvedValue({ protocol: 1, core: "blockchainkit-native-core" });
  await expect(client.importSessionIdentity("synthetic-session-input")).rejects.toThrow("protocol mismatch");
  expect(invoke.mock.calls).toHaveLength(1);
});
