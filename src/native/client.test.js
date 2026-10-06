// @vitest-environment node
import { beforeEach, describe, expect, it, vi } from "vitest";
import { invoke } from "@tauri-apps/api/core";
import { startAccountInspection, waitForTransactionReceipt } from "./client.js";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn() }));

beforeEach(() => vi.resetAllMocks());

describe("Native Core request boundary", () => {
  it("serializes network identity and human readable presets for the Rust DTO", async () => {
    await startAccountInspection({ endpoint: "http://rpc.test", expectedNetwork: "11155111", method: "contract_call", to: "0x1111111111111111111111111111111111111111", abi: ["function balanceOf(address) view returns (uint256)"], functionName: "balanceOf(address)", args: [] });
    const request = invoke.mock.calls[0][1].request;
    expect(request.expected_network).toBe("0xaa36a7");
    expect(JSON.parse(request.method.abi)).toEqual(["function balanceOf(address) view returns (uint256)"]);
    expect(request.method.function).toBe("balanceOf(address)");
  });

  it("keeps a submitted transaction pending when receipts are absent or unavailable", async () => {
    invoke.mockResolvedValue(null);
    expect(await waitForTransactionReceipt({ endpoint: "http://rpc.test", txHash: "0xhash", attempts: 2, intervalMs: 0 })).toEqual({ status: "pending", txHash: "0xhash" });
    invoke.mockRejectedValue(new Error("response lost"));
    expect((await waitForTransactionReceipt({ endpoint: "http://rpc.test", txHash: "0xhash" })).status).toBe("pending");
  });

  it("reports a definite successful or reverted receipt", async () => {
    invoke.mockResolvedValue({ status: "0x1" });
    expect((await waitForTransactionReceipt({ endpoint: "http://rpc.test", txHash: "0xhash" })).status).toBe("succeeded");
    invoke.mockResolvedValue({ status: "0x0" });
    expect((await waitForTransactionReceipt({ endpoint: "http://rpc.test", txHash: "0xhash" })).status).toBe("failed");
  });
});
