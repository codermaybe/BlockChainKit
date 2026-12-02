// @vitest-environment node
import { beforeEach, expect, it, vi } from "vitest";
import { invoke } from "@tauri-apps/api/core";
import { getEvmObservation, resumeEvmObservation, startEvmObservation } from "./client.js";
import fixture from "../../fixtures/ipc/observation-start.json";
vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn(), isTauri: () => true }));
vi.mock("@tauri-apps/api/event", () => ({ listen:vi.fn() }));
beforeEach(() => { vi.resetAllMocks(); invoke.mockImplementation(async (command) => command === "handshake" ? {protocol: 16,core:"blockchainkit-native-core"} : {}); });
it("matches the Rust observation fixture without rounding its block cursor", async () => {
  await startEvmObservation({endpoint:fixture.endpoint,expectedNetwork:1,address:fixture.address,abi:fixture.abi,events:fixture.events,fromBlock:fixture.from_block,requestId:fixture.request_id});
  expect(invoke).toHaveBeenLastCalledWith("start_evm_observation",{request:fixture});
  await getEvmObservation(7);
  expect(invoke).toHaveBeenLastCalledWith("get_evm_observation",{operationId:7});
  await resumeEvmObservation({id:7,plan_digest:"frozen"});
  expect(invoke).toHaveBeenLastCalledWith("resume_evm_observation",{request:{operation_id:7,plan_digest:"frozen",credential_ref:null}});
});
