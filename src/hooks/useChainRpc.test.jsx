import { renderHook } from "@testing-library/react";
import { expect, it, vi } from "vitest";
import { useChainRpc } from "./useChainRpc.js";
import { resolveEvmChainRpc } from "../config/chainRegistry.js";

const settings = {
  preferredEvmChainKey: "eth-sepolia",
  getEvmRpcOverride: () => "",
  getResolvedEvmRpc: (key, override) => resolveEvmChainRpc(key, override),
};
vi.mock("../state/AppSettingsContext", () => ({ useAppSettings: () => settings }));

it("provides the preset endpoint and network metadata without an override", () => {
  const { result } = renderHook(() => useChainRpc());
  expect(result.current.rpc).toBe(resolveEvmChainRpc("eth-sepolia"));
  expect(result.current.rpc).not.toBe("");
  expect(result.current.chainId).toBe(11155111);
  expect(result.current.symbol).toBe("ETH");
});
