import React from "react";
import { act, fireEvent, render, screen } from "@testing-library/react";
import { beforeEach, expect, it, vi } from "vitest";
import { cancelOperation, executeEvmWriteBatch, getEvmWriteBatch, reconcileEvmWriteBatch, watchEvmWriteBatch } from "../../native/client.js";
import BatchOperationPanel from "./BatchOperationPanel.jsx";
vi.mock("../../lib/i18n.jsx", () => ({ useI18n: () => ({ locale: "zh" }) }));
vi.mock("../../native/client.js", () => ({ cancelOperation: vi.fn(), executeEvmWriteBatch: vi.fn(), getEvmWriteBatch: vi.fn(), reconcileEvmWriteBatch: vi.fn(), watchEvmWriteBatch: vi.fn(), formatNativeUnits: (value) => value }));
vi.mock("antd", () => ({
  Alert: ({ title }) => <div role="status">{title}</div>,
  Button: ({ children, onClick, loading }) => <button onClick={onClick} disabled={loading}>{children}</button>,
  Space: ({ children }) => <div>{children}</div>, Descriptions: () => null,
  Typography: { Text: ({ children }) => <span>{children}</span> },
  Table: ({ dataSource }) => <div>{dataSource.map((child) => <span key={child.id}>child: {child.state}</span>)}</div>,
}));
const plan = { endpoint: "http://rpc.test", intent: { kind: "transfer", to: "recipient", amount: "1" }, transaction: { from: "sender", chain_id: "1", value: "1", nonce: "0", gas_limit: "21000", fees: { gas_price: "2" } } };
const prepared = { operation: { id: 7, state: "prepared", last_event_seq: 1, plan_digest: "frozen", plan_snapshot: { children: [plan], valid_until_ms: 1 } }, children: [{ id: 8, state: "prepared", last_event_seq: 1, plan_snapshot: plan }] };
const recordAt = (state, childState, seq) => ({ operation: { ...prepared.operation, state, last_event_seq: seq }, children: [{ ...prepared.children[0], state: childState, last_event_seq: seq }] });
let snapshot;
const stop = vi.fn();
beforeEach(() => {
  vi.resetAllMocks();
  watchEvmWriteBatch.mockImplementation(({ onSnapshot }) => { snapshot = onSnapshot; return stop; });
});
it("keeps submitted children pending and exposes receipt checks after stopping or reopening", async () => {
  getEvmWriteBatch.mockResolvedValue(recordAt("submitted", "submitted", 3));
  render(<BatchOperationPanel batch={prepared} />);
  expect(executeEvmWriteBatch).not.toHaveBeenCalled();
  fireEvent.click(screen.getByRole("button", { name: "确认整个固定批次并广播" }));
  await screen.findByText("已提交子任务，回执待核对");
  expect(executeEvmWriteBatch).toHaveBeenCalledWith(prepared.operation);
  expect(screen.queryByText("全部子任务已有成功回执")).not.toBeInTheDocument();
  act(() => snapshot(recordAt("cancelled", "submitted", 4)));
  await screen.findByText("批次停止不撤回已广播的交易，仍需核对这些子任务的回执。");
  getEvmWriteBatch.mockResolvedValue(recordAt("cancelled", "succeeded", 5));
  fireEvent.click(screen.getByRole("button", { name: "核对所有待确认回执" }));
  await screen.findByText("child: succeeded");
  expect(reconcileEvmWriteBatch).toHaveBeenCalledWith(7);
  expect(cancelOperation).not.toHaveBeenCalled();
});
it("rejects stale child snapshots and releases subscriptions when the view closes", async () => {
  const view = render(<BatchOperationPanel batch={recordAt("submitted", "submitted", 3)} />);
  act(() => snapshot(prepared));
  expect(screen.getByText("child: submitted")).toBeInTheDocument();
  view.rerender(<BatchOperationPanel batch={prepared} active={false} />);
  expect(stop).toHaveBeenCalledTimes(1);
});
it("keeps native authorization errors visible without an automatic retry", async () => {
  executeEvmWriteBatch.mockRejectedValue(new Error("batch quote expired"));
  render(<BatchOperationPanel batch={prepared} />);
  fireEvent.click(screen.getByRole("button", { name: "确认整个固定批次并广播" }));
  await screen.findByText("batch quote expired");
  expect(executeEvmWriteBatch).toHaveBeenCalledTimes(1);
});

it("does not hydrate a closed view with a late authorization response", async () => {
  let finish;
  executeEvmWriteBatch.mockImplementation(() => new Promise((resolve) => { finish = resolve; }));
  const view = render(<BatchOperationPanel batch={prepared} />);
  fireEvent.click(screen.getByRole("button", { name: "确认整个固定批次并广播" }));
  view.rerender(<BatchOperationPanel batch={prepared} active={false} />);
  view.rerender(<BatchOperationPanel batch={prepared} active />);
  await act(async () => finish({}));
  expect(getEvmWriteBatch).not.toHaveBeenCalled();
  expect(screen.getByText("固定批次待确认")).toBeInTheDocument();
});
