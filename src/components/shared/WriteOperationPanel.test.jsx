import React, { useState } from "react";
import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, expect, it, vi } from "vitest";
import { executeEvmWrite, getOperation, reconcileEvmWrite, startTransactionInspection, waitForOperation } from "../../native/client.js";
import WriteOperationPanel from "./WriteOperationPanel.jsx";
import { ToolNavigationContext } from "../../state/ToolNavigationContext.jsx";

vi.mock("../../lib/i18n.jsx", () => ({ useI18n: () => ({ locale: "zh" }) }));
vi.mock("../../native/client.js", () => ({ executeEvmWrite: vi.fn(), reconcileEvmWrite: vi.fn(), startTransactionInspection: vi.fn(), waitForOperation: vi.fn(), getOperation: vi.fn(), formatNativeUnits: (value) => value }));
vi.mock("./TransactionReplacement.jsx", () => ({ default: ({ operation, onPrepared }) => <button onClick={() => onPrepared({ ...operation, id: 91, state: "prepared" })}>Prepare replacement draft</button> }));
vi.mock("antd", () => ({
  Alert: ({ title }) => <div role="status">{title}</div>,
  Button: ({ children, onClick, loading }) => <button onClick={onClick} disabled={loading}>{children}</button>,
  Space: ({ children }) => <div>{children}</div>,
  Descriptions: ({ items }) => <dl>{items.map((item) => <div key={item.key}><dt>{item.label}</dt><dd>{item.children}</dd></div>)}</dl>,
  Typography: { Text: ({ children }) => <span>{children}</span> },
}));

const prepared = { id: 7, state: "prepared", plan_digest: "frozen-plan", plan_snapshot: { transaction: { chain_id: "1", from: "sender", to: "recipient", value: "1", nonce: "0", gas_limit: "25200", fees: { max_fee_per_gas: "3000000000" } }, intent: { kind: "transfer", to: "recipient", amount: "1" } } };
function Workbench({ active = true }) {
  const [operation, setOperation] = useState(prepared);
  return <WriteOperationPanel active={active} operation={operation} onChange={setOperation} />;
}
beforeEach(() => vi.resetAllMocks());

it("requires plan authorization and keeps submitted results pending until receipt evidence arrives", async () => {
  executeEvmWrite.mockResolvedValue({ ...prepared, state: "running" });
  const pending = { ...prepared, state: "submitted", result: { value: "known-hash" } };
  waitForOperation.mockResolvedValue(pending);
  reconcileEvmWrite.mockResolvedValue({ ...pending, state: "succeeded" });
  render(<Workbench />);
  expect(executeEvmWrite).not.toHaveBeenCalled();
  fireEvent.click(screen.getByRole("button", { name: "确认并广播" }));
  await screen.findByText("已提交，回执待核对");
  expect(executeEvmWrite).toHaveBeenCalledWith(prepared);
  expect(screen.queryByText("链上执行成功")).not.toBeInTheDocument();
  fireEvent.click(screen.getByRole("button", { name: "核对链上回执" }));
  await screen.findByText("链上执行成功");
  expect(reconcileEvmWrite).toHaveBeenCalledWith(7);
});

it("keeps authorization errors visible and does not automatically retry", async () => {
  executeEvmWrite.mockRejectedValue(new Error("nonce changed; prepare a new plan"));
  render(<Workbench />);
  fireEvent.click(screen.getByRole("button", { name: "确认并广播" }));
  await screen.findByText("nonce changed; prepare a new plan");
  await waitFor(() => expect(executeEvmWrite).toHaveBeenCalledTimes(1));
});

it("requires parent authorization for a managed batch child", () => {
  render(<WriteOperationPanel operation={{ ...prepared, plan_snapshot: { ...prepared.plan_snapshot, batch_request_id: "parent-request" } }} onChange={vi.fn()} />);
  expect(screen.getByText("此子任务由批次统一授权，请查看父批次。")).toBeInTheDocument();
  expect(screen.queryByRole("button", { name: "确认并广播" })).not.toBeInTheDocument();
});

it("does not deliver an old authorization response after closing and reopening the view", async () => {
  let complete;
  executeEvmWrite.mockImplementation(() => new Promise((resolve) => { complete = resolve; }));
  const onChange = vi.fn();
  const view = render(<WriteOperationPanel operation={prepared} onChange={onChange} active />);
  fireEvent.click(screen.getByRole("button", { name: "确认并广播" }));
  view.rerender(<WriteOperationPanel operation={prepared} onChange={onChange} active={false} />);
  view.rerender(<WriteOperationPanel operation={prepared} onChange={onChange} active />);
  complete({ ...prepared, state: "submitted" });
  await waitFor(() => expect(screen.getByText("页面已切换，请重新准备交易计划。")).toBeInTheDocument());
  expect(screen.queryByRole("button", { name: "确认并广播" })).toBeNull();
  expect(onChange).not.toHaveBeenCalled();
  expect(waitForOperation).not.toHaveBeenCalled();
});


it("submits a confirmation only once before React disables the button", async () => {
  let finish;
  executeEvmWrite.mockImplementation(() => new Promise(resolve => { finish = resolve; }));
  const onChange = vi.fn();
  render(<WriteOperationPanel operation={prepared} onChange={onChange} />);
  const button = screen.getByRole("button", { name: "确认并广播" });
  await act(async () => { button.click(); button.click(); });
  expect(executeEvmWrite).toHaveBeenCalledTimes(1);
  await act(async () => finish({ ...prepared, state: "submitted" }));
});

it("presents revocation evidence separately from reverted transaction execution", () => {
  const revocation = { transaction_hash: "clear-code-tx", execution_success: false, receipt_block_number: "0x10", receipt_block_hash: "block", delegation: { state: { kind: "empty" } }, verification_error: null };
  render(<WriteOperationPanel operation={{ ...prepared, state: "succeeded", plan_snapshot: { ...prepared.plan_snapshot, intent: { kind: "revoke_delegation" }, transaction: { ...prepared.plan_snapshot.transaction, revocation: { previous_delegate: "delegate", authorization_nonce: "1" } } }, result: { kind: "delegation_revocation", value: JSON.stringify(revocation), revocation } }} onChange={vi.fn()} />);
  expect(screen.getByText("回执区块委托已清除")).toBeInTheDocument();
  expect(screen.getByText("回滚")).toBeInTheDocument();
  expect(screen.getByText("clear-code-tx")).toBeInTheDocument();
  expect(screen.queryByText(JSON.stringify(revocation))).toBeNull();
  expect(screen.queryByText("链上执行成功")).toBeNull();
});

it("invalidates hidden authorization and refreshes the same operation instead of executing again", async () => {
  const { ToolActivityProvider } = await import("../../state/ToolLifecycleContext.jsx");
  const { getOperation } = await import("../../native/client.js");
  getOperation.mockResolvedValue(prepared);
  const onChange = vi.fn();
  const tree = active => <ToolActivityProvider active={active}><WriteOperationPanel operation={prepared} onChange={onChange} /></ToolActivityProvider>;
  const view = render(tree(true));
  view.rerender(tree(false)); view.rerender(tree(true));
  await waitFor(() => expect(getOperation).toHaveBeenCalledWith(7));
  expect(screen.queryByRole("button", { name: "确认并广播" })).toBeNull();
  expect(executeEvmWrite).not.toHaveBeenCalled();
});

it("restores broadcasting and observes submission without authorizing a second time", async () => {
  const broadcasting = { ...prepared, state: "broadcasting" };
  getOperation.mockResolvedValueOnce(broadcasting);
  let finish; waitForOperation.mockImplementationOnce(() => new Promise(resolve => { finish = resolve; }));
  const view = render(<Workbench />);
  view.rerender(<Workbench active={false} />); view.rerender(<Workbench active />);
  await screen.findByText("正在提交交易");
  expect(waitForOperation).toHaveBeenCalledWith(broadcasting, { signal: expect.any(AbortSignal) });
  await act(async () => finish({ ...prepared, state: "submitted", result: { value: "submitted-hash" } }));
  expect(screen.getByText("已提交，回执待核对")).toBeInTheDocument();
  expect(screen.getByText("submitted-hash")).toBeInTheDocument();
  expect(executeEvmWrite).not.toHaveBeenCalled();
});
it("restores a failed write from the operation attached to a wait error", async () => {
  getOperation.mockResolvedValueOnce({ ...prepared, state: "running" });
  const failed = { ...prepared, state: "failed", error: { message: "signing failed" } };
  waitForOperation.mockRejectedValueOnce(Object.assign(new Error("signing failed"), { operation: failed }));
  const view = render(<Workbench />);
  view.rerender(<Workbench active={false} />); view.rerender(<Workbench active />);
  await screen.findByText("执行失败");
  expect(screen.getByText("signing failed")).toBeInTheDocument();
  expect(executeEvmWrite).not.toHaveBeenCalled();
});

it("offers replacement only for submitted independent transactions", () => {
  const pending = { ...prepared, state: "indeterminate" };
  const view = render(<WriteOperationPanel operation={pending} onChange={vi.fn()} />);
  expect(screen.getByRole("button", { name: "同 Nonce 加速" })).toBeInTheDocument();
  expect(screen.getByRole("button", { name: "0 原生币自转取消" })).toBeInTheDocument();
  view.rerender(<WriteOperationPanel operation={{ ...pending, plan_snapshot: { ...pending.plan_snapshot, batch_request_id: "batch" } }} onChange={vi.fn()} />);
  expect(screen.queryByRole("button", { name: "同 Nonce 加速" })).toBeNull();
  view.rerender(<WriteOperationPanel operation={{ ...pending, plan_snapshot: { ...pending.plan_snapshot, intent: { kind: "revoke_delegation" } } }} onChange={vi.fn()} />);
  expect(screen.queryByRole("button", { name: "0 原生币自转取消" })).toBeNull();
});

it("clears a prepared replacement when the source operation changes", () => {
  const pending = { ...prepared, state: "submitted" };
  const view = render(<WriteOperationPanel operation={pending} onChange={vi.fn()} />);
  fireEvent.click(screen.getByRole("button", { name: "同 Nonce 加速" }));
  fireEvent.click(screen.getByRole("button", { name: "Prepare replacement draft" }));
  expect(screen.getByRole("button", { name: "确认并广播" })).toBeInTheDocument();
  view.rerender(<WriteOperationPanel operation={{ ...pending, id: 8 }} onChange={vi.fn()} />);
  expect(screen.queryByRole("button", { name: "确认并广播" })).toBeNull();
  expect(screen.queryByRole("button", { name: "Prepare replacement draft" })).toBeNull();
  expect(executeEvmWrite).not.toHaveBeenCalled();
});

it.each([ ["同 Nonce 加速", "speed_up"], ["0 原生币自转取消", "cancel"] ])("opens %s as an unexecuted rescue draft on the source connection", (label, action) => {
  const navigate = vi.fn();
  const hash = `0x${"ab".repeat(32)}`;
  const pending = { ...prepared, state: "submitted", result: { value: hash }, plan_snapshot: { ...prepared.plan_snapshot, endpoint: "https://rpc.example/__bk_session_credential__" } };
  render(<ToolNavigationContext.Provider value={{ navigate }}><WriteOperationPanel operation={pending} onChange={vi.fn()} /></ToolNavigationContext.Provider>);
  fireEvent.click(screen.getByRole("button", { name: label }));
  expect(navigate).toHaveBeenCalledExactlyOnceWith("transfer", { kind: "transaction-rescue", hash, endpoint: pending.plan_snapshot.endpoint, expectedNetwork: "1", action });
  expect(screen.queryByRole("button", { name: "Prepare replacement draft" })).toBeNull();
  expect(executeEvmWrite).not.toHaveBeenCalled();
});

it("checks original receipt evidence independently from a submitted cancellation", async () => {
  const hash = `0x${"ab".repeat(32)}`;
  const pending = { ...prepared, state: "submitted", result: { value: "replacement-hash" }, plan_snapshot: { ...prepared.plan_snapshot, endpoint: "https://rpc.example/__bk_session_credential__", transaction: { ...prepared.plan_snapshot.transaction,
    replacement: { source_operation_id: 50, transaction_hash: hash, action: "cancel", external_source_digest: "source-evidence" },
    envelope: { transaction_type: 2, access_list: [{ address: "recipient", storage_keys: [] }] },
  } } };
  const inspected = { id: 99, state: "succeeded", result: { transaction_inspection: { hash, state: "mined", transaction: null, receipt: { execution_success: true, logs: [] } } } };
  startTransactionInspection.mockResolvedValueOnce({ id: 99, state: "running" });
  waitForOperation.mockResolvedValueOnce(inspected);
  const onChange = vi.fn();
  render(<WriteOperationPanel operation={pending} onChange={onChange} />);
  fireEvent.click(screen.getByRole("button", { name: "核对原交易状态 / 回执" }));
  await screen.findByText("已入块", { exact: true });
  expect(screen.getByText("已提交，回执待核对")).toBeInTheDocument();
  expect(startTransactionInspection).toHaveBeenCalledExactlyOnceWith({ endpoint: "https://rpc.example/{credential}", expectedNetwork: "1", hash }, { signal: expect.any(AbortSignal) });
  expect(executeEvmWrite).not.toHaveBeenCalled();
  expect(onChange).not.toHaveBeenCalled();
});
