import React, { useState } from "react";
import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, expect, it, vi } from "vitest";
import { executeEvmWrite, reconcileEvmWrite, waitForOperation } from "../../native/client.js";
import WriteOperationPanel from "./WriteOperationPanel.jsx";

vi.mock("../../lib/i18n.jsx", () => ({ useI18n: () => ({ locale: "zh" }) }));
vi.mock("../../native/client.js", () => ({ executeEvmWrite: vi.fn(), reconcileEvmWrite: vi.fn(), waitForOperation: vi.fn(), getOperation: vi.fn(), formatNativeUnits: (value) => value }));
vi.mock("antd", () => ({
  Alert: ({ title }) => <div role="status">{title}</div>,
  Button: ({ children, onClick, loading }) => <button onClick={onClick} disabled={loading}>{children}</button>,
  Space: ({ children }) => <div>{children}</div>,
  Descriptions: ({ items }) => <dl>{items.map((item) => <div key={item.key}><dt>{item.label}</dt><dd>{item.children}</dd></div>)}</dl>,
  Typography: { Text: ({ children }) => <span>{children}</span> },
}));

const prepared = { id: 7, state: "prepared", plan_digest: "frozen-plan", plan_snapshot: { transaction: { chain_id: "1", from: "sender", to: "recipient", value: "1", nonce: "0", gas_limit: "25200", fees: { max_fee_per_gas: "3000000000" } }, intent: { kind: "transfer", to: "recipient", amount: "1" } } };
function Workbench() {
  const [operation, setOperation] = useState(prepared);
  return <WriteOperationPanel operation={operation} onChange={setOperation} />;
}
beforeEach(() => vi.resetAllMocks());

it("requires plan authorization and keeps submitted results pending until receipt evidence arrives", async () => {
  executeEvmWrite.mockResolvedValue({ ...prepared, state: "running" });
  const pending = { ...prepared, state: "submitted", result: { value: "known-hash" } };
  waitForOperation.mockResolvedValue(pending);
  reconcileEvmWrite.mockResolvedValue({ ...pending, state: "succeeded" });
  render(<Workbench />);
  expect(executeEvmWrite).not.toHaveBeenCalled();
  fireEvent.click(screen.getByRole("button", { name: "确认此计划并广播" }));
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
  fireEvent.click(screen.getByRole("button", { name: "确认此计划并广播" }));
  await screen.findByText("nonce changed; prepare a new plan");
  await waitFor(() => expect(executeEvmWrite).toHaveBeenCalledTimes(1));
});

it("requires parent authorization for a managed batch child", () => {
  render(<WriteOperationPanel operation={{ ...prepared, plan_snapshot: { ...prepared.plan_snapshot, batch_request_id: "parent-request" } }} onChange={vi.fn()} />);
  expect(screen.getByText("此子任务由固定批次统一授权，请查看父批次。")).toBeInTheDocument();
  expect(screen.queryByRole("button", { name: "确认此计划并广播" })).not.toBeInTheDocument();
});

it("does not deliver an old authorization response after closing and reopening the view", async () => {
  let complete;
  executeEvmWrite.mockImplementation(() => new Promise((resolve) => { complete = resolve; }));
  const onChange = vi.fn();
  const view = render(<WriteOperationPanel operation={prepared} onChange={onChange} active />);
  fireEvent.click(screen.getByRole("button", { name: "确认此计划并广播" }));
  view.rerender(<WriteOperationPanel operation={prepared} onChange={onChange} active={false} />);
  view.rerender(<WriteOperationPanel operation={prepared} onChange={onChange} active />);
  complete({ ...prepared, state: "submitted" });
  await waitFor(() => expect(screen.getByRole("button", { name: "确认此计划并广播" })).not.toBeDisabled());
  expect(onChange).not.toHaveBeenCalled();
  expect(waitForOperation).not.toHaveBeenCalled();
});
