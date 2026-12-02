import { beforeEach, expect, it, vi } from "vitest";
import { invoke } from "@tauri-apps/api/core";
import { prepareDelegationRevocation, startDelegationInspection } from "./client.js";
vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn(), isTauri: () => true }));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn() }));
beforeEach(() => {
  vi.clearAllMocks();
  invoke.mockImplementation(async command => command === "handshake"
    ? { protocol: 16, core: "blockchainkit-native-core", capabilities: ["evm-delegation", "evm-delegation-revocation"] }
    : { id: 8, effect_class: "broadcast", plan_snapshot: {} });
});
it("preserves explicit read idempotency and delegates code interpretation to Native", async () => {
  await startDelegationInspection({ endpoint: "https://rpc.example", address: "raw-account", expectedNetwork: "1", requestId: "inspect-1" });
  expect(invoke).toHaveBeenCalledWith("start_account_inspection", { request: {
    request_id: "inspect-1", adapter: { kind: "json_rpc", endpoint: "https://rpc.example", credential_ref: null },
    method: { kind: "delegation", address: "raw-account" }, expected_network: "0x1", source_operation_id: null,
  } });
});
it("prepares a self-funded revocation without confirming or broadcasting it", async () => {
  await prepareDelegationRevocation({ endpoint: "https://rpc.example", account: "account", expectedDelegate: "delegate", identityRef: "opaque", expectedNetwork: "1", requestId: "revoke-1" });
  expect(invoke).toHaveBeenCalledWith("prepare_evm_write", { request: {
    request_id: "revoke-1", endpoint: "https://rpc.example", identity_ref: "opaque", credential_ref: null, expected_network: "0x1",
    intent: { kind: "revoke_delegation", account: "account", expected_delegate: "delegate" },
  } });
  expect(invoke.mock.calls.some(([command]) => command === "execute_evm_write")).toBe(false);
});
