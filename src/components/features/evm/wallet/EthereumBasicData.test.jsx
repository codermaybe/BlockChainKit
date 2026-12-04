import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, expect, it, vi } from "vitest";
import { I18nProvider } from "../../../../lib/i18n.jsx";
import {
  cancelOperation, getOperation, getPendingTransactions, resumePendingTransactions, startEvmDiagnostics,
  startPendingTransactions, startTransactionInspection, waitForOperation, watchPendingTransactions,
} from "../../../../native/client.js";
import EthereumBasicData from "./EthereumBasicData.jsx";
import { ToolNavigationContext } from "../../../../state/ToolNavigationContext.jsx";

let chain;
vi.mock("../../../../hooks/useChainRpc.js", () => ({ useChainRpc: () => chain }));
vi.mock("../../../../native/client.js", () => ({
  startEvmDiagnostics: vi.fn(), startPendingTransactions: vi.fn(), startTransactionInspection: vi.fn(),
  waitForOperation: vi.fn(), watchPendingTransactions: vi.fn(), cancelOperation: vi.fn(),
  getOperation: vi.fn(), getPendingTransactions: vi.fn(), resumePendingTransactions: vi.fn(),
}));
vi.mock("../../../shared/ChainRpcSelector.jsx", () => ({ default: ({ chainId, rpc }) => <div data-testid="connection">{chainId} · {rpc}</div> }));
vi.mock("../../../shared/ReadBatchOperationPanel.jsx", () => ({ default: ({ batch }) => <span>网络任务 #{batch.operation.id}</span> }));
vi.mock("antd", () => ({
  Alert: ({ title }) => <div role="alert">{title}</div>,
  Button: ({ children, onClick, loading, disabled }) => <button disabled={loading || disabled} onClick={onClick}>{children}</button>,
  Input: ({ onPressEnter, ...props }) => <input {...props} onKeyDown={(event) => { if (event.key === "Enter") onPressEnter?.(event); }} />,
  InputNumber: ({ onChange, ...props }) => { const attributes = { ...props }; delete attributes.precision; return <input {...attributes} type="number" onChange={(event) => onChange(Number(event.target.value))} />; },
  Segmented: ({ options, value, onChange, disabled }) => <div role="group" aria-label="查询类型">{options.map((option) => <button key={option.value} disabled={disabled} aria-pressed={value === option.value} onClick={() => onChange(option.value)}>{option.label}</button>)}</div>,
  Tabs: ({ items, activeKey, onChange }) => <><div role="tablist">{items.map(item => <button key={item.key} role="tab" aria-selected={activeKey === item.key} onClick={() => onChange(item.key)}>{item.label}</button>)}</div>{items.find(item => item.key === activeKey)?.children}</>,
  Select: ({ options, value, onChange, ...props }) => <select {...props} value={value} onChange={(event) => onChange(Number(event.target.value))}>{options.map((option) => <option key={option.value} value={option.value}>{option.label}</option>)}</select>,
  Table: ({ dataSource, columns, locale }) => <table><tbody>{dataSource.length ? dataSource.map((row) => <tr key={row.hash}>{columns.map((column, index) => <td key={column.key || column.dataIndex || index}>{column.render ? column.render(row[column.dataIndex], row) : row[column.dataIndex]}</td>)}</tr>) : <tr><td>{locale.emptyText}</td></tr>}</tbody></table>,
}));

const HASH = `0x${"ab".repeat(32)}`;
const OTHER_HASH = `0x${"cd".repeat(32)}`;
const transaction = { id: 31, state: "succeeded", result: { transaction_inspection: { hash: HASH, state: "not_found", transaction: null, receipt: null } } };
function pending(overrides = {}) {
  return {
    operation: { id: 21, state: "running", last_event_seq: 2, plan_digest: "pending-plan", plan_snapshot: { max_duration_ms: 60000, max_hashes: 200 } },
    checkpoint: { elapsed_ms: 1000, hashes: [{ hash: HASH, observed_at_ms: 1000 }], stop_reason: null, last_error: null, observation_gap: false, filter_cleanup: "not_needed" },
    ...overrides,
  };
}
const watchers = [];
function deferred() { let resolve; const promise = new Promise((done) => { resolve = done; }); return { promise, resolve }; }
function mount() { return render(<I18nProvider><EthereumBasicData /></I18nProvider>); }
function mode(label) { fireEvent.click(screen.queryByRole("tab", { name: label, exact: true }) || screen.getByRole("button", { name: label, exact: true })); }
function editHash(hash) { fireEvent.change(screen.getByLabelText("交易哈希"), { target: { value: hash } }); }
beforeEach(() => {
  vi.resetAllMocks(); watchers.length = 0; localStorage.setItem("chainkit-locale", "zh");
  chain = { chainKey: "eth", chainId: 1, rpc: "https://rpc.example" };
  startEvmDiagnostics.mockResolvedValue({ operation: { id: 11 } });
  startTransactionInspection.mockResolvedValue({ id: 31, state: "running" });
  waitForOperation.mockResolvedValue(transaction);
  startPendingTransactions.mockResolvedValue(pending());
  watchPendingTransactions.mockImplementation((callbacks) => { const watcher = { ...callbacks, stop: vi.fn() }; watchers.push(watcher); return watcher.stop; });
});

it("starts each query mode explicitly through its native boundary", async () => {
  mount();
  expect(startEvmDiagnostics).not.toHaveBeenCalled();
  expect(startTransactionInspection).not.toHaveBeenCalled();
  expect(startPendingTransactions).not.toHaveBeenCalled();
  mode("创建网络查询"); await screen.findByText("网络任务 #11");
  expect(startEvmDiagnostics).toHaveBeenCalledExactlyOnceWith({ endpoint: chain.rpc, expectedNetwork: 1 });
  mode("交易"); editHash(HASH); mode("查询交易"); await screen.findByText("查看任务 #31");
  expect(startTransactionInspection).toHaveBeenCalledExactlyOnceWith({ endpoint: chain.rpc, expectedNetwork: 1, hash: HASH });
  expect(waitForOperation).toHaveBeenCalledWith({ id: 31, state: "running" }, { signal: expect.any(AbortSignal) });
  mode("交易池");
  fireEvent.change(screen.getByLabelText("监听时长"), { target: { value: "30000" } });
  fireEvent.change(screen.getByLabelText("最多哈希数"), { target: { value: "50" } });
  fireEvent.change(screen.getByLabelText("轮询间隔"), { target: { value: "1000" } });
  mode("开始监听"); await screen.findByText("正在监听交易池");
  expect(startPendingTransactions).toHaveBeenCalledExactlyOnceWith({ endpoint: chain.rpc, expectedNetwork: 1, pollIntervalMs: 1000, maxDurationMs: 30000, maxHashes: 50 });
  expect(screen.getByRole("button", { name: "开始监听" })).toBeDisabled();
});

it.each([
  ["网络", "创建网络查询", startEvmDiagnostics, { operation: { id: 11 } }],
  ["交易", "查询交易", startTransactionInspection, { id: 31, state: "running" }],
  ["交易池", "开始监听", startPendingTransactions, pending()],
])("coalesces rapid double clicks in %s mode", async (tab, action, start, reply) => {
  const request = deferred(); start.mockReturnValueOnce(request.promise); mount(); mode(tab);
  if (tab === "交易") editHash(HASH);
  const button = screen.getByRole("button", { name: action });
  act(() => { button.click(); button.click(); });
  expect(start).toHaveBeenCalledTimes(1);
  await act(async () => request.resolve(reply));
});

it("discards a late network reply after changing the connection and shows current failures", async () => {
  const request = deferred(); startEvmDiagnostics.mockReturnValueOnce(request.promise);
  const view = mount(); mode("创建网络查询");
  chain = { chainKey: "other", chainId: 56, rpc: "https://new.example" };
  view.rerender(<I18nProvider><EthereumBasicData /></I18nProvider>);
  await act(async () => request.resolve({ operation: { id: 99 } }));
  expect(screen.queryByText("网络任务 #99")).toBeNull();
  startEvmDiagnostics.mockRejectedValueOnce(new Error("wrong network")); mode("创建网络查询");
  expect(await screen.findByRole("alert")).toHaveTextContent("wrong network");
  expect(startEvmDiagnostics).toHaveBeenLastCalledWith({ endpoint: chain.rpc, expectedNetwork: 56 });
});

it("aborts a transaction wait on connection change and hides its late result", async () => {
  const request = deferred(); waitForOperation.mockReturnValueOnce(request.promise);
  const view = mount(); mode("交易"); editHash(HASH); mode("查询交易");
  await waitFor(() => expect(waitForOperation).toHaveBeenCalledTimes(1));
  const signal = waitForOperation.mock.calls[0][1].signal;
  chain = { ...chain, rpc: "https://new.example" };
  view.rerender(<I18nProvider><EthereumBasicData /></I18nProvider>);
  expect(signal.aborted).toBe(true);
  await act(async () => request.resolve(transaction));
  expect(screen.queryByText("查看任务 #31")).toBeNull();
});

it("ignores transaction creation and completion replies after the hash draft changes", async () => {
  const creation = deferred(); startTransactionInspection.mockReturnValueOnce(creation.promise);
  mount(); mode("交易"); editHash(HASH); mode("查询交易"); editHash(OTHER_HASH);
  await act(async () => creation.resolve({ id: 31, state: "running" }));
  expect(waitForOperation).not.toHaveBeenCalled();
  const completion = deferred(); waitForOperation.mockReturnValueOnce(completion.promise);
  mode("查询交易"); await waitFor(() => expect(waitForOperation).toHaveBeenCalledTimes(1));
  editHash(HASH);
  expect(waitForOperation.mock.calls[0][1].signal.aborted).toBe(true);
  await act(async () => completion.resolve(transaction));
  expect(screen.queryByText("查看任务 #31")).toBeNull();
});

it("inspects a pending row and restores its latest observation when returning", async () => {
  mount(); mode("交易池"); mode("开始监听"); await screen.findByText("正在监听交易池");
  await waitFor(() => expect(watchPendingTransactions).toHaveBeenCalledTimes(1));
  const initial = pending();
  const updated = { ...initial, operation: { ...initial.operation, last_event_seq: 4 }, checkpoint: { ...initial.checkpoint, elapsed_ms: 2000, hashes: [...initial.checkpoint.hashes, { hash: OTHER_HASH, observed_at_ms: 2000 }] } };
  await act(async () => watchers[0].onSnapshot(updated));
  fireEvent.click(screen.getAllByRole("button", { name: "查交易" })[1]);
  expect(screen.getByLabelText("交易哈希")).toHaveValue(OTHER_HASH);
  await screen.findByText("查看任务 #31");
  expect(startTransactionInspection).toHaveBeenLastCalledWith({ endpoint: chain.rpc, expectedNetwork: 1, hash: OTHER_HASH });
  await waitFor(() => expect(watchers[0].stop).toHaveBeenCalledTimes(1));
  mode("交易池");
  await waitFor(() => expect(watchPendingTransactions).toHaveBeenCalledTimes(2));
  expect(screen.getAllByRole("button", { name: "查交易" })).toHaveLength(2);
  expect(screen.getByText(/2 \/ 200 条/)).toBeInTheDocument();
  expect(startPendingTransactions).toHaveBeenCalledTimes(1);
  expect(cancelOperation).not.toHaveBeenCalled();
  expect(getPendingTransactions).not.toHaveBeenCalled();
  expect(resumePendingTransactions).not.toHaveBeenCalled();
});

it("restores an in-flight transaction after hiding without starting a second query", async () => {
  const request = deferred(); waitForOperation.mockReturnValueOnce(request.promise);
  const view = mount(); mode("交易"); editHash(HASH); mode("查询交易");
  await waitFor(() => expect(waitForOperation).toHaveBeenCalledTimes(1));
  const signal = waitForOperation.mock.calls[0][1].signal;
  view.rerender(<I18nProvider><EthereumBasicData active={false} /></I18nProvider>);
  expect(signal.aborted).toBe(true);
  await act(async () => request.resolve({ ...transaction, result: undefined }));
  getOperation.mockResolvedValueOnce(transaction);
  view.rerender(<I18nProvider><EthereumBasicData active /></I18nProvider>);
  await screen.findByText("未找到");
  expect(getOperation).toHaveBeenCalledExactlyOnceWith(31);
  expect(startTransactionInspection).toHaveBeenCalledTimes(1);
  expect(screen.getByLabelText("交易哈希")).toHaveValue(HASH);
});

function handoffView(payload, { active = true, token = 1 } = {}) {
  return <I18nProvider><ToolNavigationContext.Provider value={{ request: { token, payload } }}><EthereumBasicData active={active} /></ToolNavigationContext.Provider></I18nProvider>;
}

it("keeps the original network and RPC in a local inspection draft until explicitly queried", async () => {
  const payload = { kind: "transaction-inspection", hash: HASH, endpoint: "https://original.example/__bk_session_credential__", expectedNetwork: "9007199254740993", run: true };
  render(handoffView(payload));
  expect(screen.getByLabelText("交易哈希")).toHaveValue(HASH);
  expect(screen.getByTestId("connection")).toHaveTextContent("9007199254740993 · https://original.example/{credential}");
  expect(startTransactionInspection).not.toHaveBeenCalled();
  mode("查询交易"); await screen.findByText("查看任务 #31");
  expect(startTransactionInspection).toHaveBeenCalledExactlyOnceWith({ hash: HASH, endpoint: "https://original.example/{credential}", expectedNetwork: "9007199254740993" });
  mode("使用当前默认网络");
  expect(screen.getByTestId("connection")).toHaveTextContent("1 · https://rpc.example");
  expect(screen.queryByText("查看任务 #31")).toBeNull();
  mode("查询交易"); await screen.findByText("查看任务 #31");
  expect(startTransactionInspection).toHaveBeenLastCalledWith({ hash: HASH, endpoint: chain.rpc, expectedNetwork: 1 });
});

it("keeps hash-only command search on the current connection and runs only once", async () => {
  const payload = { kind: "transaction-inspection", hash: HASH, run: true };
  const view = render(handoffView(payload));
  await screen.findByText("查看任务 #31");
  view.rerender(handoffView({ ...payload }));
  expect(startTransactionInspection).toHaveBeenCalledExactlyOnceWith({ hash: HASH, endpoint: chain.rpc, expectedNetwork: 1 });
});

it.each([
  { endpoint: "file:///tmp/rpc", expectedNetwork: "1" },
  { endpoint: "https://original.example" },
  { endpoint: "https://original.example", expectedNetwork: 9007199254740992 },
  { endpoint: "https://original.example", expectedNetwork: "1", hash: "invalid" },
])("never substitutes the current network for an invalid saved connection or hash: %j", async connection => {
  render(handoffView({ kind: "transaction-inspection", hash: HASH, run: true, ...connection }));
  expect(screen.getByRole("alert")).toHaveTextContent("原交易的网络、RPC 或哈希无效");
  expect(screen.getByRole("button", { name: "查询交易" })).toBeDisabled();
  fireEvent.keyDown(screen.getByLabelText("交易哈希"), { key: "Enter" });
  expect(startTransactionInspection).not.toHaveBeenCalled();
  mode("使用当前默认网络");
  editHash(HASH); mode("查询交易"); await screen.findByText("查看任务 #31");
  expect(startTransactionInspection).toHaveBeenCalledWith({ hash: HASH, endpoint: chain.rpc, expectedNetwork: 1 });
});

it("defers hidden handoffs and aborts an earlier inspection when a new original connection arrives", async () => {
  const payload = { kind: "transaction-inspection", hash: HASH, endpoint: "https://original.example", expectedNetwork: "1" };
  const view = render(handoffView(payload, { active: false }));
  expect(screen.queryByLabelText("交易哈希")).toBeNull();
  expect(startTransactionInspection).not.toHaveBeenCalled();
  view.rerender(handoffView(payload));
  const completion = deferred(); waitForOperation.mockReturnValueOnce(completion.promise);
  mode("查询交易"); await waitFor(() => expect(waitForOperation).toHaveBeenCalledTimes(1));
  const signal = waitForOperation.mock.calls[0][1].signal;
  view.rerender(handoffView({ ...payload, hash: OTHER_HASH, expectedNetwork: "9007199254740993" }, { token: 2 }));
  expect(signal.aborted).toBe(true);
  await act(async () => completion.resolve(transaction));
  expect(screen.queryByText("查看任务 #31")).toBeNull();
  expect(screen.getByLabelText("交易哈希")).toHaveValue(OTHER_HASH);
  mode("查询交易"); await screen.findByText("查看任务 #31");
  expect(startTransactionInspection).toHaveBeenLastCalledWith({ hash: OTHER_HASH, endpoint: payload.endpoint, expectedNetwork: "9007199254740993" });
});
