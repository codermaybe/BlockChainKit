import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, expect, it, vi } from "vitest";
import { I18nProvider } from "../../lib/i18n.jsx";
import { TaskCenterContext } from "../../state/TaskCenterContext.jsx";
import TransactionInspectionPanel from "./TransactionInspectionPanel.jsx";
import { ToolNavigationContext } from "../../state/ToolNavigationContext.jsx";

vi.mock("antd", () => ({ Alert: ({ title }) => <div role="alert">{title}</div>, Button: ({ children, disabled, onClick }) => <button disabled={disabled} onClick={onClick}>{children}</button> }));
const HASH = `0x${"abcdef01".repeat(8)}`;
const base = {
  id: 31, state: "succeeded", result: { transaction_inspection: {
    hash: HASH, state: "mined", receipt: null,
    transaction: { from: `0x${"11".repeat(20)}`, to: `0x${"22".repeat(20)}`, value: "9007199254740993", nonce: "42", block_number: "9007199254740993", gas: "21000" },
  } },
};
function mount(operation = base, open = vi.fn()) { return render(<I18nProvider><TaskCenterContext.Provider value={open}><TransactionInspectionPanel operation={operation} /></TaskCenterContext.Provider></I18nProvider>); }
function withReceipt(receipt) { return { ...base, result: { transaction_inspection: { ...base.result.transaction_inspection, receipt } } }; }
beforeEach(() => { localStorage.setItem("chainkit-locale", "zh"); });

it.each([
  ["zh", "金额 (原生币)", "执行 Gas 费 (原生币)"],
  ["en", "Value (native)", "Execution gas fee (native)"],
])("uses a neutral currency label for stored operations without a known symbol (%s)", (locale, valueLabel, feeLabel) => {
  localStorage.setItem("chainkit-locale", locale);
  mount(withReceipt({ gas_used: "21000", effective_gas_price: "1000000000" }));
  expect(screen.getByText(valueLabel, { exact: true })).toBeInTheDocument();
  expect(screen.getByText(feeLabel, { exact: true })).toBeInTheDocument();
  expect(screen.queryByText(/\(ETH\)/)).toBeNull();
});

it.each(["ETH", "BNB"])("keeps the explicit network currency on value and gas fees (%s)", (symbol) => {
  render(<I18nProvider><TransactionInspectionPanel operation={withReceipt({ gas_used: "21000", effective_gas_price: "1000000000" })} symbol={symbol} /></I18nProvider>);
  expect(screen.getByText(`金额 (${symbol})`, { exact: true })).toBeInTheDocument();
  expect(screen.getByText(`执行 Gas 费 (${symbol})`, { exact: true })).toBeInTheDocument();
  expect(screen.getByText("0.000021", { exact: true })).toBeInTheDocument();
});

it("keeps mined status distinct from an unavailable receipt", () => {
  mount();
  expect(screen.getByText("已入块", { exact: true })).toBeInTheDocument();
  expect(screen.getByText("暂无回执")).toBeInTheDocument();
  expect(screen.queryByText("失败", { exact: true })).toBeNull();
  expect(screen.queryByText("成功", { exact: true })).toBeNull();
  expect(screen.getAllByText("9007199254740993", { exact: true })).toHaveLength(2);
});

it.each([null, undefined])("does not label an absent execution status (%s) as failed", (executionSuccess) => {
  mount(withReceipt({ execution_success: executionSuccess, gas_used: "21000", effective_gas_price: null }));
  expect(screen.getByText("回执未提供执行状态")).toBeInTheDocument();
  expect(screen.queryByText("失败", { exact: true })).toBeNull();
  expect(screen.queryByText("成功", { exact: true })).toBeNull();
});

it.each([[true, "成功"], [false, "失败"]])("renders explicit receipt execution status %s", (executionSuccess, label) => {
  mount(withReceipt({ execution_success: executionSuccess, gas_used: "21000", effective_gas_price: "1000000000" }));
  expect(screen.getByText(label, { exact: true })).toBeInTheDocument();
  expect(screen.queryByText("暂无回执")).toBeNull();
});

it("copies the complete transaction hash and opens its recorded operation", async () => {
  const copy = vi.fn().mockResolvedValue(); Object.defineProperty(navigator, "clipboard", { configurable: true, value: { writeText: copy } });
  const open = vi.fn(); mount(base, open);
  const hashRow = screen.getByText("交易哈希", { exact: true }).parentElement;
  expect(within(hashRow).getByText(HASH, { exact: true })).toBeInTheDocument();
  fireEvent.click(within(hashRow).getByRole("button", { name: "复制" }));
  await waitFor(() => expect(copy).toHaveBeenCalledExactlyOnceWith(HASH));
  fireEvent.click(screen.getByRole("button", { name: "查看任务 #31" }));
  expect(open).toHaveBeenCalledExactlyOnceWith(31);
});

it("shows not-found and operation failures as distinct outcomes", () => {
  const missing = { ...base, result: { transaction_inspection: { hash: HASH, state: "not_found", transaction: null, receipt: null } } };
  const view = mount(missing);
  expect(screen.getByText("未找到", { exact: true })).toBeInTheDocument();
  expect(screen.getByText("当前节点未返回该交易")).toBeInTheDocument();
  expect(screen.queryByRole("alert")).toBeNull();
  view.rerender(<I18nProvider><TransactionInspectionPanel operation={{ ...base, error: { message: "RPC rejected" } }} /></I18nProvider>);
  expect(screen.getByRole("alert")).toHaveTextContent("RPC rejected");
  expect(screen.queryByText("已入块", { exact: true })).toBeNull();
});

it("shows the retained running query as in progress while its result is still pending", () => {
  mount({ id: 31, state: "running" });
  expect(screen.getByText("正在查询交易与回执")).toBeInTheDocument();
  expect(screen.getByRole("button", { name: "查看任务 #31" })).toBeInTheDocument();
  expect(screen.queryByRole("alert")).toBeNull();
});

it("shows exact native units, gas fees, calldata, and hands off data without executing a decode", () => {
  const navigate = vi.fn();
  const operation = withReceipt({ execution_success: false, gas_used: "21000", effective_gas_price: "1000000000", logs: [] });
  operation.result.transaction_inspection.transaction = { ...base.result.transaction_inspection.transaction, input: "0xa9059cbb" + "0".repeat(128), max_fee_per_gas: "2000000000", max_priority_fee_per_gas: "1000000000" };
  render(<I18nProvider><ToolNavigationContext.Provider value={{ navigate, request: null }}><TransactionInspectionPanel operation={operation} /></ToolNavigationContext.Provider></I18nProvider>);
  expect(screen.getByText("0.009007199254740993", { exact: true })).toBeInTheDocument();
  expect(screen.getByText("0.000021", { exact: true })).toBeInTheDocument();
  expect(screen.getByText("0xa9059cbb", { exact: true })).toBeInTheDocument();
  fireEvent.click(screen.getByRole("button", { name: "送入 ABI 解码" }));
  expect(navigate).toHaveBeenCalledExactlyOnceWith("abi", { kind: "abi-decode", data: operation.result.transaction_inspection.transaction.input });
});

it("hands off the inspected recipient and recorded connection to ABI transaction analysis", () => {
  const navigate = vi.fn();
  const operation = { ...base, observed_chain_id: "0x38", plan_snapshot: { endpoint: "https://bsc.example/__bk_session_credential__", expected_network: "0x38" }, result: { transaction_inspection: { ...base.result.transaction_inspection, transaction: { ...base.result.transaction_inspection.transaction, input: "0x12345678" } } } };
  const view = render(<I18nProvider><ToolNavigationContext.Provider value={{ navigate }}><TransactionInspectionPanel operation={operation} /></ToolNavigationContext.Provider></I18nProvider>);
  fireEvent.click(screen.getByRole("button", { name: "选择 ABI 分析交易" }));
  expect(navigate).toHaveBeenCalledExactlyOnceWith("contract", { kind: "transaction-debug", hash: HASH, address: operation.result.transaction_inspection.transaction.to, endpoint: operation.plan_snapshot.endpoint, expectedNetwork: "0x38" });
  view.rerender(<I18nProvider><ToolNavigationContext.Provider value={{ navigate }}><TransactionInspectionPanel operation={operation} active={false} /></ToolNavigationContext.Provider></I18nProvider>);
  expect(screen.getByRole("button", { name: "选择 ABI 分析交易" })).toBeDisabled();
});

it("hands a pending plain transfer to rescue without requiring calldata or authorizing anything", () => {
  const navigate = vi.fn();
  const operation = { ...base, observed_chain_id: "0x38", plan_snapshot: { endpoint: "https://rpc.example" }, result: { transaction_inspection: {
    ...base.result.transaction_inspection, state: "pending", transaction: { ...base.result.transaction_inspection.transaction, input: "0x", block_number: null },
  } } };
  const tree = (record, active = true) => <I18nProvider><ToolNavigationContext.Provider value={{ navigate }}><TransactionInspectionPanel operation={record} active={active} /></ToolNavigationContext.Provider></I18nProvider>;
  const view = render(tree(operation));
  expect(navigate).not.toHaveBeenCalled();
  fireEvent.click(screen.getByRole("button", { name: "处理卡单 / 加速 / 取消" }));
  expect(navigate).toHaveBeenCalledExactlyOnceWith("transfer", { kind: "transaction-rescue", hash: HASH, endpoint: "https://rpc.example", expectedNetwork: "0x38" });
  view.rerender(tree(operation, false));
  expect(screen.queryByRole("button", { name: "处理卡单 / 加速 / 取消" })).toBeNull();
  view.rerender(tree({ ...operation, result: { transaction_inspection: { ...operation.result.transaction_inspection, state: "mined" } } }));
  expect(screen.queryByRole("button", { name: "处理卡单 / 加速 / 取消" })).toBeNull();
});

it.each([null, undefined])("does not hand a contract creation or missing connection to an unrelated ABI (%s)", (recipient) => {
  const navigate = vi.fn();
  const operation = { ...base, result: { transaction_inspection: { ...base.result.transaction_inspection, transaction: { ...base.result.transaction_inspection.transaction, to: recipient, input: "0x12345678" } } } };
  render(<I18nProvider><ToolNavigationContext.Provider value={{ navigate }}><TransactionInspectionPanel operation={operation} /></ToolNavigationContext.Provider></I18nProvider>);
  expect(screen.getByRole("button", { name: "选择 ABI 分析交易" })).toBeDisabled();
  expect(navigate).not.toHaveBeenCalled();
});


it("groups the transaction into eight summary fields and expands full calldata on demand", () => {
  const operation = withReceipt({ execution_success: true, gas_used: "21000", effective_gas_price: "1000000000" });
  operation.result.transaction_inspection.transaction = { ...base.result.transaction_inspection.transaction, input: "0xa9059cbb" + "0".repeat(128), max_fee_per_gas: "2000000000", max_priority_fee_per_gas: "1000000000" };
  const { container } = mount(operation);
  expect(container.querySelectorAll("dt")).toHaveLength(8);
  expect(screen.queryByText(operation.result.transaction_inspection.transaction.input, { exact: true })).toBeNull();
  const details = screen.getByText("Calldata", { exact: true }).closest("details");
  details.open = true; fireEvent(details, new Event("toggle"));
  expect(screen.getByText(operation.result.transaction_inspection.transaction.input, { exact: true })).toBeInTheDocument();
});
