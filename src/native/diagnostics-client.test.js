// @vitest-environment node
import { expect,it,vi } from "vitest";
import { invoke } from "@tauri-apps/api/core";
import { startEvmDiagnostics,formatNativeUnits } from "./client.js";
import fixture from "../../fixtures/ipc/diagnostic-start.json";
vi.mock("@tauri-apps/api/core",()=>({invoke:vi.fn(async(command)=>command==="handshake"?{protocol:16,core:"blockchainkit-native-core"}: {}),isTauri:()=>true}));
vi.mock("@tauri-apps/api/event",()=>({listen:vi.fn()}));
it("uses the shared frozen one-network fixture and delegates account grouping to Native",async()=>{
 await startEvmDiagnostics({endpoint:fixture.endpoint,expectedNetwork:fixture.expected_network,requestId:fixture.request_id});
 expect(invoke).toHaveBeenLastCalledWith("start_evm_read_batch",{request:fixture});
 await startEvmDiagnostics({endpoint:"https://rpc.example",expectedNetwork:1,address:"invalid-draft",requestId:"account"});
 expect(invoke).toHaveBeenLastCalledWith("start_evm_read_batch",{request:expect.objectContaining({addresses:["invalid-draft"],asset:{kind:"account_inspection"},concurrency:1,expected_network:"0x1"})});
});
it("shows absence instead of fabricating zero and formats precise Native quantities",()=>{
 expect(formatNativeUnits(undefined)).toBe("—");expect(formatNativeUnits("")).toBe("—");expect(formatNativeUnits("9007199254740993",9)).toBe("9007199.254740993");
});
