// @vitest-environment node
import { beforeEach, describe, expect, it, vi } from "vitest";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { startAccountInspection, startTransactionInspection, waitForOperation } from "./client.js";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn(), isTauri: () => true }));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn() }));

const mockReads = (value) => invoke.mockImplementation(async (command) => command === "handshake" ? { protocol: 16, core: "blockchainkit-native-core" } : { id: 7, state: "succeeded", result: { kind: "rpc_read", value: JSON.stringify(value) } });
beforeEach(() => { vi.resetAllMocks(); mockReads(null); });

describe("Native Core request boundary", () => {
  it("does not dispatch an original-receipt query after the view closes at the protocol boundary", async () => {
    const controller = new AbortController();
    const pending = startTransactionInspection({ endpoint: "http://rpc.test", expectedNetwork: "1", hash: `0x${"ab".repeat(32)}` }, { signal: controller.signal });
    controller.abort();
    await expect(pending).rejects.toMatchObject({ name: "AbortError" });
    expect(invoke.mock.calls.some(([command]) => command === "start_account_inspection")).toBe(false);
  });
  it("serializes network identity and human readable presets for the Rust DTO", async () => {
    await startAccountInspection({ endpoint: "http://rpc.test", expectedNetwork: "11155111", method: "contract_call", to: "0x1111111111111111111111111111111111111111", abi: ["function balanceOf(address) view returns (uint256)"], functionName: "balanceOf(address)", args: [] });
    const request = invoke.mock.calls.find(([command]) => command === "start_account_inspection")[1].request;
    expect(request.expected_network).toBe("0xaa36a7");
    expect(JSON.parse(request.method.abi)).toEqual(["function balanceOf(address) view returns (uint256)"]);
    expect(request.method.function).toBe("balanceOf(address)");
  });

  it("cleans up late IPC listener registrations when a view closes", async () => {
    let register;
    const stop = vi.fn();
    listen.mockImplementationOnce(() => new Promise((resolve) => { register = resolve; }));
    const controller = new AbortController();
    const pending = waitForOperation({ id: 7, state: "running" }, { signal: controller.signal });
    controller.abort();
    await expect(pending).rejects.toMatchObject({ name: "AbortError" });
    register(stop);
    await vi.waitFor(() => expect(stop).toHaveBeenCalledTimes(1));
    expect(listen).toHaveBeenCalledTimes(1);
    expect(invoke.mock.calls.some(([command]) => command === "get_operation")).toBe(false);
  });
});
