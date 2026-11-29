// @vitest-environment node
import { beforeEach, expect, it, vi } from "vitest";
import { invoke } from "@tauri-apps/api/core";
import { assertNativeProtocol } from "./client.js";
import { saveAddressLabel, deleteAddressLabel } from "./addressBook.js";
vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
vi.mock("./client.js", () => ({ assertNativeProtocol: vi.fn() }));
beforeEach(() => { vi.resetAllMocks(); assertNativeProtocol.mockResolvedValue({ capabilities: ["local-address-labels"] }); invoke.mockResolvedValue({}); });
it("normalizes user-entered decimal chains without rounding at the Native boundary", async () => {
  const address = `0x${"ab".repeat(20)}`;
  await saveAddressLabel({ chain_id: "9007199254740993", address, label: "Treasury" });
  expect(invoke).toHaveBeenLastCalledWith("save_address_label", { request: { chain_id: "0x20000000000001", address, label: "Treasury" } });
  await deleteAddressLabel({ chain_id: "31337", address });
  expect(invoke).toHaveBeenLastCalledWith("delete_address_label", { request: { chain_id: "0x7a69", address } });
});
