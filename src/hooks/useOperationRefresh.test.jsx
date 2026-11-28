import { Suspense, startTransition } from "react";
import { act, render, screen } from "@testing-library/react";
import { beforeEach, expect, it, vi } from "vitest";
import { getOperation, waitForOperation } from "../native/client.js";
import { ToolActivityProvider } from "../state/ToolLifecycleContext.jsx";
import { useOperationRefresh } from "./useOperationRefresh.js";

vi.mock("../native/client.js", () => ({ getOperation: vi.fn(), waitForOperation: vi.fn() }));
beforeEach(() => vi.resetAllMocks());

const operation = { id: 9, state: "running" };
function deferred() {
  let resolve, reject;
  const promise = new Promise((done, fail) => { resolve = done; reject = fail; });
  return { promise, resolve, reject };
}

function RefreshProbe({ version, suspension, onSnapshot, onError }) {
  useOperationRefresh(operation, true, next => onSnapshot(version, next), cause => onError(version, cause));
  if (suspension) {
    suspension.attempted();
    throw suspension.promise;
  }
  return <span>{version}</span>;
}

function Frame({ active = true, ...props }) {
  return <ToolActivityProvider active={active}>
    <Suspense fallback={<span>Loading</span>}><RefreshProbe {...props} /></Suspense>
  </ToolActivityProvider>;
}

it("uses committed callbacks during a suspended render and accepts later commits without restarting the refresh", async () => {
  const snapshot = deferred();
  const completion = deferred();
  const suspension = { promise: new Promise(() => {}), attempted: vi.fn() };
  const callbacks = { onSnapshot: vi.fn(), onError: vi.fn() };
  getOperation.mockReturnValueOnce(snapshot.promise);
  waitForOperation.mockReturnValueOnce(completion.promise);

  const view = render(<Frame active={false} version="committed" {...callbacks} />);
  expect(getOperation).not.toHaveBeenCalled();
  view.rerender(<Frame version="committed" {...callbacks} />);
  expect(getOperation).toHaveBeenCalledExactlyOnceWith(9);

  await act(async () => {
    startTransition(() => view.rerender(<Frame version="draft" suspension={suspension} {...callbacks} />));
  });
  expect(suspension.attempted).toHaveBeenCalled();
  expect(screen.getByText("committed")).toBeInTheDocument();
  expect(screen.queryByText("draft")).toBeNull();

  await act(async () => snapshot.resolve(operation));
  expect(callbacks.onSnapshot).toHaveBeenCalledExactlyOnceWith("committed", operation);
  expect(waitForOperation).toHaveBeenCalledExactlyOnceWith(operation, { signal: expect.any(AbortSignal) });
  const signal = waitForOperation.mock.calls[0][1].signal;
  expect(signal.aborted).toBe(false);

  view.rerender(<Frame version="latest" {...callbacks} />);
  expect(screen.getByText("latest")).toBeInTheDocument();
  expect(signal.aborted).toBe(false);
  const succeeded = { ...operation, state: "succeeded" };
  await act(async () => completion.resolve(succeeded));
  expect(callbacks.onSnapshot.mock.calls).toEqual([["committed", operation], ["latest", succeeded]]);
  expect(callbacks.onError).not.toHaveBeenCalled();
  expect(getOperation).toHaveBeenCalledExactlyOnceWith(9);
  expect(waitForOperation).toHaveBeenCalledTimes(1);
  expect(signal.aborted).toBe(false);
});

it("reports a failed wait and its operation through the latest committed callbacks while another render suspends", async () => {
  const completion = deferred();
  const suspension = { promise: new Promise(() => {}), attempted: vi.fn() };
  const callbacks = { onSnapshot: vi.fn(), onError: vi.fn() };
  getOperation.mockResolvedValueOnce(operation);
  waitForOperation.mockReturnValueOnce(completion.promise);

  const view = render(<Frame active={false} version="committed" {...callbacks} />);
  await act(async () => view.rerender(<Frame version="committed" {...callbacks} />));
  expect(callbacks.onSnapshot).toHaveBeenCalledExactlyOnceWith("committed", operation);
  expect(waitForOperation).toHaveBeenCalledExactlyOnceWith(operation, { signal: expect.any(AbortSignal) });
  const signal = waitForOperation.mock.calls[0][1].signal;
  view.rerender(<Frame version="latest" {...callbacks} />);

  await act(async () => {
    startTransition(() => view.rerender(<Frame version="draft" suspension={suspension} {...callbacks} />));
  });
  expect(suspension.attempted).toHaveBeenCalled();
  expect(screen.getByText("latest")).toBeInTheDocument();
  expect(screen.queryByText("draft")).toBeNull();
  expect(signal.aborted).toBe(false);

  const failed = { ...operation, state: "failed" };
  const cause = Object.assign(new Error("refresh failed"), { operation: failed });
  await act(async () => completion.reject(cause));
  expect(callbacks.onSnapshot.mock.calls).toEqual([["committed", operation], ["latest", failed]]);
  expect(callbacks.onError).toHaveBeenCalledExactlyOnceWith("latest", cause);
  expect(getOperation).toHaveBeenCalledExactlyOnceWith(9);
  expect(waitForOperation).toHaveBeenCalledTimes(1);
  expect(signal.aborted).toBe(false);
});

it("keeps observing a dispatched Console request after the view becomes visible again", async () => {
  const callbacks = { onSnapshot: vi.fn(), onError: vi.fn() };
  const broadcasting = { ...operation, state: "broadcasting", effect_class: "node_administration" };
  const completed = { ...broadcasting, state: "succeeded" };
  getOperation.mockResolvedValueOnce(broadcasting);
  waitForOperation.mockResolvedValueOnce(completed);
  const view = render(<Frame active={false} version="console" {...callbacks} />);
  await act(async () => view.rerender(<Frame version="console" {...callbacks} />));
  expect(waitForOperation).toHaveBeenCalledExactlyOnceWith(broadcasting, { signal: expect.any(AbortSignal) });
  expect(callbacks.onSnapshot.mock.calls).toEqual([["console", broadcasting], ["console", completed]]);
});
