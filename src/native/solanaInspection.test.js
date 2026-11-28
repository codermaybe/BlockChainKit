// @vitest-environment node
import { expect, it, vi } from "vitest";
import { invoke } from "@tauri-apps/api/core";
import { startSolanaInspection } from "./solanaInspection.js";
vi.mock("@tauri-apps/api/core",()=>({invoke:vi.fn()}));
vi.mock("./client.js",()=>({assertNativeProtocol:vi.fn().mockResolvedValue({capabilities:["solana-inspection"]})}));
it("preserves signature and genesis at the Native inspection boundary",async()=>{
  await startSolanaInspection({endpoint:"https://rpc.example",expectedGenesisHash:"genesis",query:{kind:"transaction",signature:"signature"},requestId:"inspect-1"});
  expect(invoke).toHaveBeenCalledWith("start_solana_inspection",{request:{request_id:"inspect-1",endpoint:"https://rpc.example",expected_genesis_hash:"genesis",query:{kind:"transaction",signature:"signature"}}});
});
