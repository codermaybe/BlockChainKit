// @vitest-environment node
import { beforeEach, expect, it, vi } from "vitest";
import { invoke } from "@tauri-apps/api/core";
vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn(), isTauri: () => true }));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn() }));

beforeEach(() => { vi.resetModules(); vi.resetAllMocks(); });

it("imports a secret only once and sends an opaque identity plus intent to preparation", async () => {
  const client = await import("./client.js");
  invoke.mockImplementation(async (command) => command === "handshake" ? { protocol: 16, core: "blockchainkit-native-core" } : command === "prepare_evm_write" ? {id:7,effect_class:"broadcast"} : { reference: "session-reference", address: "public-address" });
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
  invoke.mockImplementation(async (command) => command === "handshake" ? { protocol: 16, core: "blockchainkit-native-core" } : record);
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

it("waits for durable preparation and returns only its linked frozen write", async () => {
  const client=await import("./client.js");
  const prepared={id:9,source_operation_id:7,plan_digest:"frozen",effect_class:"broadcast",state:"prepared"};
  invoke.mockImplementation(async (command) => command === "handshake" ? {protocol: 16,core:"blockchainkit-native-core"} : command === "prepare_evm_write" ? {id:7,plan_snapshot:{kind:"evm_write_preparation"},state:"succeeded",result:{kind:"write_preparation",value:JSON.stringify({operation_id:9,plan_digest:"frozen"})}} : prepared);
  expect(await client.prepareEvmWrite({endpoint:"http://rpc.test",identityRef:"session",expectedNetwork:1,intent:{kind:"transfer",to:"recipient",amount:"1"}})).toEqual(prepared);
  expect(invoke).toHaveBeenLastCalledWith("get_operation",{operationId:9});
  expect(invoke.mock.calls.some(([command]) => command === "execute_evm_write")).toBe(false);
});
it("keeps failed preparation causes and task ID without retrying or authorizing", async () => {
  const client=await import("./client.js");invoke.mockImplementation(async (command) => command === "handshake" ? {protocol: 16,core:"blockchainkit-native-core"} : {id:7,state:"failed",plan_snapshot:{kind:"evm_write_preparation"},error:{code:"rpc_rejected",message:"estimate reverted",detail:{data:"0xdeadbeef"},sources:[{text:"json-rpc error code -32000"}]}});
  const error=await client.prepareEvmWrite({endpoint:"http://rpc.test",identityRef:"session",expectedNetwork:1,intent:{kind:"transfer"}}).catch((cause) => cause);
  expect(error.operationId).toBe(7);expect(error.message).toContain("Operation #7");expect(error.detail.data).toBe("0xdeadbeef");expect(invoke.mock.calls.map(([command]) => command)).toEqual(["handshake","prepare_evm_write"]);
});

it("closing a preparation view releases its wait without cancelling or authorizing Native work", async () => {
  const client=await import("./client.js");const controller=new AbortController();controller.abort();
  invoke.mockImplementation(async (command) => command === "handshake" ? {protocol: 16,core:"blockchainkit-native-core"} : {id:7,state:"running",plan_snapshot:{kind:"evm_write_preparation"}});
  await expect(client.prepareEvmWrite({endpoint:"http://rpc.test",identityRef:"session",expectedNetwork:1,intent:{kind:"transfer"}},{signal:controller.signal})).rejects.toMatchObject({name:"AbortError"});
  expect(invoke.mock.calls.map(([command]) => command)).toEqual(["handshake","prepare_evm_write"]);
});
