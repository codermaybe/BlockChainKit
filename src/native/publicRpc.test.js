// @vitest-environment node
import { afterEach, expect, it, vi } from "vitest";
import { rpcRead } from "./client.js";
import { inspectPublicRpc } from "./publicRpc.js";
vi.mock("./client.js", () => ({ rpcRead: vi.fn() }));
afterEach(() => { vi.restoreAllMocks(); vi.clearAllMocks(); });

it("reads one endpoint with the selected network and preserves exact block quantities", async () => {
  rpcRead.mockResolvedValueOnce("0x20000000000001");
  vi.spyOn(performance, "now").mockReturnValueOnce(20).mockReturnValueOnce(57.6);
  const signal = new AbortController().signal;
  expect(await inspectPublicRpc({ endpoint: "https://rpc.example", chainId: 137 }, { signal })).toEqual({ elapsedMs: 38, blockNumber: "9007199254740993" });
  expect(rpcRead).toHaveBeenCalledExactlyOnceWith({ endpoint: "https://rpc.example", expectedNetwork: 137, method: "eth_blockNumber", params: [] }, { signal });
});

it("propagates identity and transport errors without trying another endpoint", async () => {
  rpcRead.mockRejectedValueOnce(new Error("network mismatch"));
  await expect(inspectPublicRpc({ endpoint: "https://rpc.example", chainId: 1 })).rejects.toThrow("network mismatch");
  expect(rpcRead).toHaveBeenCalledTimes(1);
});

it.each(["0x", "0x00", "10", null, 10])("rejects invalid block quantities: %s", async block => {
  rpcRead.mockResolvedValueOnce(block);
  await expect(inspectPublicRpc({ endpoint: "https://rpc.example", chainId: 1 })).rejects.toThrow("invalid block");
});

it.each(["http://rpc.example", "https://user:secret@rpc.example", "https://rpc.example/?api_key=secret", "https://rpc.example/{credential}"])("does not submit unsafe endpoint %s", async endpoint => {
  await expect(inspectPublicRpc({ endpoint, chainId: 1 })).rejects.toThrow();
  expect(rpcRead).not.toHaveBeenCalled();
});

it("does not submit a cancelled request or deliver a result after cancellation", async () => {
  const controller = new AbortController();
  controller.abort();
  await expect(inspectPublicRpc({ endpoint: "https://rpc.example", chainId: 1 }, { signal: controller.signal })).rejects.toThrow();
  expect(rpcRead).not.toHaveBeenCalled();
  const next = new AbortController();
  rpcRead.mockImplementationOnce(async () => { next.abort(); return "0x1"; });
  await expect(inspectPublicRpc({ endpoint: "https://rpc.example", chainId: 1 }, { signal: next.signal })).rejects.toThrow();
});
