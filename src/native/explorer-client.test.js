// @vitest-environment node
import { beforeEach, expect, it, vi } from "vitest";
import explorerFixture from "../../fixtures/ipc/explorer-start.json";
import statusFixture from "../../fixtures/ipc/connection-status.json";
import { invoke } from "@tauri-apps/api/core";
import { startExplorerRead, bindConnectionCredential, getConnectionStatus, forgetConnectionCredential } from "./client.js";
import { fetchNativeBalance, fetchTxList } from "../services/explorer/explorerApiService.js";
vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn(), isTauri: () => true }));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn() }));
beforeEach(() => { vi.resetAllMocks(); invoke.mockImplementation(async (command) => command === "handshake" ? { protocol: 16, core: "blockchainkit-native-core" } : { id: 9, state: "succeeded", result: { kind: "explorer", value: '{"kind":"balance","amount":"184467440737095516170000"}' } }); });
it("carries only public Explorer inputs and preserves exact decimal results", async () => {
  const data = await fetchNativeBalance({ chainKey: "eth-sepolia", address: "public-address" });
  expect(data.result).toBe("184467440737095516170000");
  const request = invoke.mock.calls.find(([command]) => command === "start_explorer_read")[1].request;
  expect(request).toMatchObject({ endpoint: "https://api.etherscan.io/v2/api", chain_id: "11155111", address: "public-address", query: { kind: "balance" } });
  expect(request).not.toHaveProperty("apiKey");
  expect(request).not.toHaveProperty("credential_ref");
});
it("uses the explicit bounded page and keeps failures as failures", async () => {
  invoke.mockImplementation(async (command) => command === "handshake" ? { protocol: 16, core: "blockchainkit-native-core" } : { id: 9, state: "failed", error: { code: "explorer_rejected", message: "Explorer rejected query" } });
  await expect(fetchTxList({ chainKey: "base-mainnet", address: "public-address", offset: 500 })).rejects.toMatchObject({ code: "explorer_rejected" });
  expect(invoke.mock.calls.find(([command]) => command === "start_explorer_read")[1].request.query).toEqual({ kind: "transactions", page: 1, limit: 500 });
});
it("keeps profile status and revocation separate from the secret-bearing import command", async () => {
  const profile = { family: "explorer", endpoint: "https://api.etherscan.io/v2/api" };
  await bindConnectionCredential(profile, "session-draft");
  await getConnectionStatus(profile); await forgetConnectionCredential(profile);
  expect(invoke.mock.calls.filter(([command]) => command !== "handshake")).toEqual([
    ["bind_connection_credential", { request: { profile, credential: "session-draft" } }],
    ["get_connection_status", { profile }], ["forget_connection_credential", { profile }],
  ]);
});
it("preserves Native credential error codes and details without treating failures as valid status", async () => {
  const profile = { family: "evm_rpc", endpoint: "https://rpc.example/{credential}" };
  const rejection = { code: "credential_required", message: "Bind a credential first", detail: { family: "evm_rpc" } };
  invoke.mockImplementation(async (command) => {
    if (command === "handshake") return { protocol: 16, core: "blockchainkit-native-core" };
    throw rejection;
  });
  await expect(getConnectionStatus(profile)).rejects.toMatchObject(rejection);
  await expect(bindConnectionCredential(profile, "draft-secret")).rejects.toMatchObject(rejection);
  await expect(forgetConnectionCredential(profile)).rejects.toMatchObject(rejection);
});
it("validates the Native Explorer result kind before displaying it", async () => {
  invoke.mockImplementation(async (command) => command === "handshake" ? { protocol: 16, core: "blockchainkit-native-core" } : { id: 9, state: "succeeded", result: { kind: "rpc_read", value: "1" } });
  await expect(fetchNativeBalance({ chainKey: "eth-mainnet", address: "public-address" })).rejects.toThrow("no Explorer result");
  await startExplorerRead({ endpoint: "https://explorer.example", chainId: 1, address: "public-address", query: { kind: "balance" }, requestId: "reviewed" });
  expect(invoke.mock.calls.at(-1)[1].request.request_id).toBe("reviewed");
});

it("matches reviewed cross-language Explorer and status DTO fixtures", async () => {
  const { request_id, endpoint, chain_id, address, query } = explorerFixture;
  await startExplorerRead({ endpoint, chainId: chain_id, address, query, requestId: request_id });
  expect(invoke.mock.calls.at(-1)[1].request).toEqual(explorerFixture);
  invoke.mockResolvedValue(statusFixture);
  expect(await getConnectionStatus(statusFixture.profile)).toEqual(statusFixture);
});
