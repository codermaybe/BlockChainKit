// @vitest-environment node
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { cancelOperation, getTracePage, watchOperationPage } from "./client.js";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn(), isTauri: () => true }));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn() }));
let close;
beforeEach(() => {
  vi.useFakeTimers(); vi.resetAllMocks();
  invoke.mockImplementation(async (command) => command === "handshake" ? { protocol: 16, core: "blockchainkit-native-core" } : []);
  listen.mockResolvedValue(vi.fn());
});
afterEach(() => { close?.(); close = null; vi.clearAllTimers(); vi.useRealTimers(); });

it("subscribes before hydration and rebuilds a bounded page after event loss", async () => {
  const callbacks = {};
  listen.mockImplementation(async (name, callback) => { callbacks[name] = callback; return vi.fn(); });
  const snapshot = vi.fn();
  close = watchOperationPage({ afterId: 123, limit: 50, onSnapshot: snapshot, onError: vi.fn() });
  await vi.waitFor(() => expect(snapshot).toHaveBeenCalledTimes(1));
  expect(listen).toHaveBeenCalledTimes(2);
  expect(listen.mock.invocationCallOrder[1]).toBeLessThan(invoke.mock.invocationCallOrder.at(-1));
  expect(invoke).toHaveBeenLastCalledWith("list_operations", { afterId: 123, limit: 50 });
  callbacks["engine://resync"]();
  await vi.waitFor(() => expect(snapshot).toHaveBeenCalledTimes(2));
  await vi.advanceTimersByTimeAsync(5000);
  expect(snapshot).toHaveBeenCalledTimes(3);
  expect(invoke.mock.calls.every(([command]) => ["handshake", "list_operations"].includes(command))).toBe(true);
});

it("queries again when an event arrives during hydration and discards late results after close", async () => {
  let resolvePage;
  const callbacks = {};
  const stops = [];
  listen.mockImplementation(async (name, callback) => { callbacks[name] = callback; const stop = vi.fn(); stops.push(stop); return stop; });
  invoke.mockImplementation((command) => command === "list_operations" ? new Promise((resolve) => { resolvePage = resolve; }) : Promise.resolve({ protocol: 16, core: "blockchainkit-native-core" }));
  const snapshot = vi.fn();
  close = watchOperationPage({ onSnapshot: snapshot, onError: vi.fn() });
  await vi.waitFor(() => expect(invoke).toHaveBeenLastCalledWith("list_operations", { afterId: null, limit: 50 }));
  callbacks["engine://operation"]({ payload: { operation_id: 7 } });
  resolvePage([{ id: 7, state: "running" }]);
  await vi.waitFor(() => expect(invoke.mock.calls.filter(([command]) => command === "list_operations")).toHaveLength(2));
  expect(snapshot).toHaveBeenCalledTimes(1);
  close();
  resolvePage([{ id: 7, state: "succeeded" }]);
  await vi.advanceTimersByTimeAsync(5000);
  expect(snapshot).toHaveBeenCalledTimes(1);
  stops.forEach((stop) => expect(stop).toHaveBeenCalledTimes(1));
  expect(invoke.mock.calls.filter(([command]) => command === "list_operations")).toHaveLength(2);
  close = null;
});

it("cleans up a listener that finishes registering after the view closes", async () => {
  let register;
  const stop = vi.fn();
  listen.mockImplementationOnce(() => new Promise((resolve) => { register = resolve; }));
  close = watchOperationPage({ onSnapshot: vi.fn(), onError: vi.fn() });
  await vi.waitFor(() => expect(listen).toHaveBeenCalledTimes(1));
  close();
  register(stop);
  await vi.waitFor(() => expect(stop).toHaveBeenCalledTimes(1));
  expect(invoke.mock.calls.some(([command]) => command === "list_operations")).toBe(false);
  close = null;
});

it("uses opaque task IDs and Trace cursors and preserves structured cancellation errors", async () => {
  await getTracePage(7, { afterSeq: 42, limit: 50 });
  expect(invoke).toHaveBeenLastCalledWith("get_trace_page", { operationId: 7, afterSeq: 42, limit: 50 });
  invoke.mockRejectedValueOnce({ code: "storage", message: "record unavailable", detail: { retry: false } });
  await expect(cancelOperation(7)).rejects.toMatchObject({ code: "storage", message: "record unavailable" });
});
