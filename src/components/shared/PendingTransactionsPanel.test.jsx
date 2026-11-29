import { useLayoutEffect } from "react";
import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, expect, it, vi } from "vitest";
import { I18nProvider } from "../../lib/i18n.jsx";
import { cancelOperation, getPendingTransactions, resumePendingTransactions, watchPendingTransactions } from "../../native/client.js";
import PendingTransactionsPanel from "./PendingTransactionsPanel.jsx";
import { ToolNavigationContext } from "../../state/ToolNavigationContext.jsx";

vi.mock("../../native/client.js", () => ({ cancelOperation: vi.fn(), getPendingTransactions: vi.fn(), resumePendingTransactions: vi.fn(), watchPendingTransactions: vi.fn() }));
vi.mock("antd", () => ({
  Alert: ({ title }) => <div role="alert">{title}</div>,
  Button: function Button({ children, onClick, loading, disabled }) {
    useLayoutEffect(() => { buttonCommitted(children); });
    return <button disabled={loading || disabled} onClick={onClick}>{children}</button>;
  },
  Table: ({ dataSource, columns, locale }) => <table><tbody>{dataSource.length ? dataSource.map((row) => <tr key={row.hash}>{columns.map((column, index) => <td key={column.key || column.dataIndex || index}>{column.render ? column.render(row[column.dataIndex], row) : row[column.dataIndex]}</td>)}</tr>) : <tr><td>{locale.emptyText}</td></tr>}</tbody></table>,
}));
const HASH = `0x${"ab".repeat(32)}`;
const initial = {
  operation: { id: 7, state: "running", plan_digest: "frozen", last_event_seq: 2, plan_snapshot: { max_duration_ms: 60000, max_hashes: 200 } },
  checkpoint: { elapsed_ms: 1000, hashes: [{ hash: HASH, observed_at_ms: 1000 }], stop_reason: null, last_error: null, observation_gap: false, filter_cleanup: "not_needed" },
};
const dormant = { ...initial, operation: { ...initial.operation, state: "dormant", last_event_seq: 5 }, checkpoint: { ...initial.checkpoint, elapsed_ms: 2000, stop_reason: "paused", filter_cleanup: "released" } };
const continuation = { ...initial, operation: { ...initial.operation, id: 8, source_operation_id: 7, last_event_seq: 1 }, checkpoint: { ...initial.checkpoint, elapsed_ms: 2000, observation_gap: true } };
let watchers;
const buttonCommitted = vi.fn();
function deferred() { let resolve; const promise = new Promise((done) => { resolve = done; }); return { promise, resolve }; }
function tree(props) { return <I18nProvider><PendingTransactionsPanel observation={initial} {...props} /></I18nProvider>; }
beforeEach(() => {
  vi.resetAllMocks(); localStorage.setItem("chainkit-locale", "zh"); watchers = [];
  watchPendingTransactions.mockImplementation((callbacks) => { const watcher = { ...callbacks, stop: vi.fn() }; watchers.push(watcher); return watcher.stop; });
  cancelOperation.mockResolvedValue({}); getPendingTransactions.mockResolvedValue(dormant); resumePendingTransactions.mockResolvedValue(continuation);
});

it("stops to a recorded snapshot and resumes only on explicit click", async () => {
  const onChange = vi.fn(); const onContinuation = vi.fn();
  render(tree({ onChange, onContinuation }));
  const stop = screen.getByRole("button", { name: "停止监听" });
  act(() => { stop.click(); stop.click(); });
  await screen.findByText("监听已休眠");
  expect(cancelOperation).toHaveBeenCalledExactlyOnceWith(7);
  expect(getPendingTransactions).toHaveBeenCalledExactlyOnceWith(7);
  expect(onChange).toHaveBeenLastCalledWith(dormant);
  expect(resumePendingTransactions).not.toHaveBeenCalled();
  const resume = screen.getByRole("button", { name: "继续监听" });
  act(() => { resume.click(); resume.click(); });
  await screen.findByText("正在监听交易池");
  await waitFor(() => expect(watchPendingTransactions).toHaveBeenLastCalledWith(expect.objectContaining({ operationId: 8 })));
  expect(resumePendingTransactions).toHaveBeenCalledExactlyOnceWith(dormant.operation);
  expect(onContinuation).toHaveBeenCalledExactlyOnceWith(continuation);
  expect(watchers[0].stop).toHaveBeenCalledTimes(1);
  expect(watchers[1].operationId).toBe(8);
  expect(screen.getByText("监听存在间隔，期间的交易无法补齐。")).toBeInTheDocument();
});

it("rejects older sequences and callbacks from a previous operation", async () => {
  const onChange = vi.fn(); render(tree({ onChange }));
  act(() => watchers[0].onSnapshot(dormant));
  expect(screen.getByText("监听已休眠")).toBeInTheDocument();
  onChange.mockClear();
  act(() => watchers[0].onSnapshot(initial));
  expect(screen.getByText("监听已休眠")).toBeInTheDocument();
  expect(onChange).not.toHaveBeenCalled();
  fireEvent.click(screen.getByRole("button", { name: "继续监听" }));
  await screen.findByText("正在监听交易池");
  await waitFor(() => expect(watchPendingTransactions).toHaveBeenLastCalledWith(expect.objectContaining({ operationId: 8 })));
  onChange.mockClear();
  act(() => { watchers[0].onSnapshot(dormant); watchers[0].onError(new Error("old listener")); watchers[1].onSnapshot(dormant); });
  expect(screen.getByText("正在监听交易池")).toBeInTheDocument();
  expect(screen.queryByRole("alert")).toBeNull();
  expect(onChange).not.toHaveBeenCalled();
});

it("rejects the previous listener's error once the continuation has committed", async () => {
  render(tree({ observation: dormant }));
  // The new operation's button commits before this panel's passive cleanup.
  // Deliver an old native callback at that boundary, without waiting for the
  // replacement subscription to be installed.
  buttonCommitted.mockImplementation(label => {
    if (label === "停止监听") watchers[0].onError(new Error("old listener at commit"));
  });
  await act(async () => { fireEvent.click(screen.getByRole("button", { name: "继续监听" })); });
  expect(buttonCommitted).toHaveBeenCalledWith("停止监听");
  expect(screen.getByText("正在监听交易池")).toBeInTheDocument();
  expect(watchPendingTransactions).toHaveBeenLastCalledWith(expect.objectContaining({ operationId: 8 }));
  expect(screen.queryByRole("alert")).toBeNull();
});

it("ignores a late stop response after closing and releases its subscription", async () => {
  const request = deferred(); cancelOperation.mockReturnValueOnce(request.promise);
  const onChange = vi.fn(); const view = render(tree({ onChange }));
  fireEvent.click(screen.getByRole("button", { name: "停止监听" }));
  view.rerender(tree({ active: false, onChange }));
  expect(watchers[0].stop).toHaveBeenCalledTimes(1);
  await act(async () => request.resolve({}));
  expect(getPendingTransactions).not.toHaveBeenCalled();
  act(() => { watchers[0].onSnapshot(dormant); watchers[0].onError(new Error("closed view")); });
  expect(onChange).not.toHaveBeenCalled();
  expect(screen.queryByRole("alert")).toBeNull();
  view.rerender(tree({ active: true, onChange }));
  expect(watchPendingTransactions).toHaveBeenCalledTimes(2);
  view.unmount();
  expect(watchers[1].stop).toHaveBeenCalledTimes(1);
  expect(cancelOperation).toHaveBeenCalledTimes(1);
});

it("ignores a late resume after unmount and never cancels simply because the view closes", async () => {
  const request = deferred(); resumePendingTransactions.mockReturnValueOnce(request.promise);
  const onChange = vi.fn(); const onContinuation = vi.fn();
  const view = render(tree({ observation: dormant, onChange, onContinuation }));
  expect(resumePendingTransactions).not.toHaveBeenCalled();
  fireEvent.click(screen.getByRole("button", { name: "继续监听" })); view.unmount();
  await act(async () => request.resolve(continuation));
  expect(onChange).not.toHaveBeenCalled();
  expect(onContinuation).not.toHaveBeenCalled();
  expect(watchers[0].stop).toHaveBeenCalledTimes(1);
  expect(watchPendingTransactions).toHaveBeenCalledTimes(1);
  expect(cancelOperation).not.toHaveBeenCalled();
});

it("retains a failure visibly until a valid update and leaves actions available", async () => {
  cancelOperation.mockRejectedValueOnce(new Error("could not stop")); render(tree());
  fireEvent.click(screen.getByRole("button", { name: "停止监听" }));
  expect(await screen.findByRole("alert")).toHaveTextContent("could not stop");
  expect(screen.getByRole("button", { name: "停止监听" })).toBeEnabled();
  expect(getPendingTransactions).not.toHaveBeenCalled();
  act(() => watchers[0].onSnapshot(dormant));
  expect(screen.queryByRole("alert")).toBeNull();
});

it.each(["hash_limit", "time_limit", "record_limit"])("does not offer continuation after %s", (reason) => {
  render(tree({ observation: { ...dormant, checkpoint: { ...dormant.checkpoint, stop_reason: reason } } }));
  expect(screen.queryByRole("button", { name: "继续监听" })).toBeNull();
  expect(resumePendingTransactions).not.toHaveBeenCalled();
});

it("copies and inspects the full hash behind its shortened label", async () => {
  const copy = vi.fn().mockResolvedValue(); Object.defineProperty(navigator, "clipboard", { configurable: true, value: { writeText: copy } });
  const onInspect = vi.fn(); render(tree({ onInspect }));
  expect(screen.getByTitle(HASH)).toHaveTextContent("0xababab…ababab");
  fireEvent.click(screen.getByRole("button", { name: "复制" }));
  await waitFor(() => expect(copy).toHaveBeenCalledExactlyOnceWith(HASH));
  fireEvent.click(screen.getByRole("button", { name: "查交易" }));
  expect(onInspect).toHaveBeenCalledExactlyOnceWith(HASH);
});

it("hands an observed hash to rescue using the observation connection and disables the action when hidden", () => {
  const navigate = vi.fn();
  const observation = { ...initial, operation: { ...initial.operation, observed_chain_id: "0x1", plan_snapshot: { ...initial.operation.plan_snapshot, endpoint: "https://rpc.example" } } };
  const wrapper = (active) => <ToolNavigationContext.Provider value={{ navigate }}>{tree({ observation, active })}</ToolNavigationContext.Provider>;
  const view = render(wrapper(true));
  fireEvent.click(screen.getByRole("button", { name: "处理卡单" }));
  expect(navigate).toHaveBeenCalledExactlyOnceWith("transfer", { kind: "transaction-rescue", hash: HASH, endpoint: "https://rpc.example", expectedNetwork: "0x1" });
  expect(cancelOperation).not.toHaveBeenCalled();
  view.rerender(wrapper(false));
  expect(screen.getByRole("button", { name: "处理卡单" })).toBeDisabled();
});

it("inherits hidden activity, releases watchers, and rebuilds from a new snapshot when shown", async () => {
  const { ToolActivityProvider } = await import("../../state/ToolLifecycleContext.jsx");
  const onChange = vi.fn();
  const view = render(<ToolActivityProvider active>{tree({ onChange })}</ToolActivityProvider>);
  view.rerender(<ToolActivityProvider active={false}>{tree({ onChange })}</ToolActivityProvider>);
  expect(watchers[0].stop).toHaveBeenCalledTimes(1);
  act(() => watchers[0].onSnapshot(dormant));
  expect(onChange).not.toHaveBeenCalled();
  view.rerender(<ToolActivityProvider active>{tree({ onChange })}</ToolActivityProvider>);
  expect(watchers).toHaveLength(2);
  act(() => watchers[1].onSnapshot(dormant));
  expect(screen.getByText("监听已休眠")).toBeInTheDocument();
  expect(cancelOperation).not.toHaveBeenCalled();
  expect(resumePendingTransactions).not.toHaveBeenCalled();
});
