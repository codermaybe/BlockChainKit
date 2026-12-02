import { act, renderHook } from "@testing-library/react";
import { afterEach, expect, it } from "vitest";
import { AppSettingsProvider, useAppSettings } from "./AppSettingsContext.jsx";

const storage = "bcit_app_settings_v1";
afterEach(() => localStorage.removeItem(storage));

it("migrates retired preferences without carrying their old endpoint onto Sepolia", () => {
  localStorage.setItem(storage, JSON.stringify({ preferredEvmChainKey: "eth-goerli", rpcOverrides: { evm: { "eth-goerli": "https://old.example" }, solana: {} } }));
  const { result } = renderHook(() => useAppSettings(), { wrapper: AppSettingsProvider });
  expect(result.current.preferredEvmChainKey).toBe("eth-sepolia");
  expect(result.current.getResolvedEvmRpc("eth-sepolia")).not.toBe("https://old.example");
});

it("persists an imported network preference and keeps endpoint overrides isolated per chain", () => {
  const { result, unmount } = renderHook(() => useAppSettings(), { wrapper: AppSettingsProvider });
  act(() => {
    result.current.setPreferredEvmChainKey("eip155-137");
    result.current.setEvmRpcOverride("eip155-137", "https://chosen.example");
  });
  expect(result.current.getResolvedEvmRpc("eip155-137")).toBe("https://chosen.example");
  expect(result.current.getResolvedEvmRpc("eth-mainnet")).not.toBe("https://chosen.example");
  unmount();
  const restored = renderHook(() => useAppSettings(), { wrapper: AppSettingsProvider });
  expect(restored.result.current.preferredEvmChainKey).toBe("eip155-137");
  expect(restored.result.current.getResolvedEvmRpc("eip155-137")).toBe("https://chosen.example");
});
