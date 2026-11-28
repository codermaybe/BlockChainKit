import { act, renderHook } from "@testing-library/react";
import { beforeEach, expect, it, vi } from "vitest";
import { useSessionIdentity } from "./useSessionIdentity.js";
import { importSessionIdentity, revokeSessionIdentity } from "../native/client.js";

vi.mock("../native/client.js", () => ({ importSessionIdentity: vi.fn(), revokeSessionIdentity: vi.fn() }));
beforeEach(() => vi.resetAllMocks());

it("rejects an import reply from a closed view without revoking a shared Native identity", async () => {
  let complete;
  importSessionIdentity.mockImplementation(() => new Promise(resolve => { complete = resolve; }));
  const { result, unmount } = renderHook(() => useSessionIdentity());
  let pending;
  act(() => { pending = result.current.getIdentity("synthetic-secret"); });
  unmount();
  await act(async () => complete({ reference: "shared-ref", address: "public-address" }));
  expect(await pending).toBeNull();
  expect(revokeSessionIdentity).not.toHaveBeenCalled();
});

it("an explicit forget invalidates an older import reply and keeps failed removal retryable", async () => {
  const known = { reference: "old-ref", address: "public-address" };
  importSessionIdentity.mockResolvedValueOnce(known);
  const { result } = renderHook(() => useSessionIdentity());
  await act(async () => result.current.getIdentity("synthetic-secret"));
  let complete;
  importSessionIdentity.mockImplementationOnce(() => new Promise(resolve => { complete = resolve; }));
  let pending;
  act(() => { pending = result.current.getIdentity("replacement-secret"); });
  revokeSessionIdentity.mockRejectedValueOnce(new Error("IPC failed"));
  await act(async () => result.current.forgetIdentity());
  expect(result.current.identity).toEqual(known);
  expect(result.current.notice).toEqual({ kind: "error", message: "IPC failed" });
  await act(async () => complete({ reference: "late-ref", address: "other-address" }));
  expect(await pending).toBeNull();
  expect(result.current.identity).toEqual(known);
  revokeSessionIdentity.mockResolvedValueOnce();
  await act(async () => result.current.forgetIdentity());
  expect(result.current.identity).toBeNull();
  expect(result.current.notice.kind).toBe("forgotten");
});

it("does not accept an identity import after hiding and reopening the view", async () => {
  let complete; importSessionIdentity.mockImplementationOnce(() => new Promise(resolve => { complete = resolve; }));
  const { result, rerender } = renderHook(({ active }) => useSessionIdentity(active), { initialProps: { active: true } });
  let pending; act(() => { pending = result.current.getIdentity("synthetic-secret"); });
  rerender({ active: false }); rerender({ active: true });
  await act(async () => complete({ reference: "late-ref", address: "late-address" }));
  expect(await pending).toBeNull();
  expect(result.current.identity).toBeNull();
  expect(importSessionIdentity).toHaveBeenCalledTimes(1);
  expect(revokeSessionIdentity).not.toHaveBeenCalled();
});
it("removes an explicitly forgotten identity even when the reply arrives while hidden", async () => {
  importSessionIdentity.mockResolvedValueOnce({ reference: "known-ref", address: "known-address" });
  const { result, rerender } = renderHook(({ active }) => useSessionIdentity(active), { initialProps: { active: true } });
  await act(async () => result.current.getIdentity("synthetic-secret"));
  let complete; revokeSessionIdentity.mockImplementationOnce(() => new Promise(resolve => { complete = resolve; }));
  let pending; act(() => { pending = result.current.forgetIdentity(); });
  rerender({ active: false });
  await act(async () => { complete(); await pending; });
  rerender({ active: true });
  expect(result.current.identity).toBeNull();
  expect(result.current.forgetting).toBe(false);
  expect(result.current.notice.kind).toBe("forgotten");
  expect(revokeSessionIdentity).toHaveBeenCalledExactlyOnceWith("known-ref");
});
