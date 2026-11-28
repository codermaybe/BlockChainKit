// @vitest-environment node
import { beforeEach, expect, it, vi } from "vitest";
import { invoke } from "@tauri-apps/api/core";
import { assertNativeProtocol } from "./client.js";
import { readDraftText, runScratchpad } from "./scratchpad.js";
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
