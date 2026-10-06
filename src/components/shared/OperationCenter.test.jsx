import React from "react";
import { act, fireEvent, render, screen } from "@testing-library/react";
import { beforeEach, expect, it, vi } from "vitest";
import { cancelOperation, getTracePage, getEvmObservation, getOperation, watchOperationPage } from "../../native/client.js";
import OperationCenter from "./OperationCenter.jsx";

vi.mock("../../lib/i18n.jsx", () => ({ useI18n: () => ({ locale: "zh" }) }));
vi.mock("../../native/client.js", () => ({ cancelOperation: vi.fn(), getTracePage: vi.fn(), getEvmObservation:vi.fn(), getOperation:vi.fn(), watchOperationPage: vi.fn() }));
vi.mock("./WriteOperationPanel.jsx", () => ({ default: ({ operation }) => <div>write-state: {operation.state}</div> }));
vi.mock("./BatchOperationPanel.jsx", () => ({ default: () => <div>batch detail</div> }));
vi.mock("./ReadBatchOperationPanel.jsx", () => ({ default: () => <div>read batch detail</div> }));
vi.mock("./ObservationOperationPanel.jsx", () => ({ default: ({observation}) => <div>observation-state: {observation.operation.state}</div> }));
vi.mock("antd", () => ({
  Alert: ({ title }) => <div role="status">{title}</div>,
  Button: ({ children, onClick, disabled, loading }) => <button onClick={onClick} disabled={disabled || loading}>{children}</button>,
  Space: ({ children }) => <div>{children}</div>, Tag: ({ children }) => <span>{children}</span>,
  Descriptions: () => null,
  Typography: { Text: ({ children }) => <span>{children}</span>, Title: ({ children }) => <h3>{children}</h3> },
  Table: ({ dataSource, columns }) => <div>{dataSource.map((row) => <div key={row.id || row.seq}>{columns.map((column, index) => <span key={index}>{column.render ? column.render(row[column.dataIndex], row) : row[column.dataIndex]}</span>)}</div>)}</div>,
}));

const record = { id: 7, state: "running", last_event_seq: 10, effect_class: "read", plan_snapshot: { method: { kind: "balance" } }, updated_at_ms: 1 };
let snapshot;
const stop = vi.fn();
beforeEach(() => {
  vi.resetAllMocks();
  watchOperationPage.mockImplementation(({ onSnapshot }) => { snapshot = onSnapshot; return stop; });
  getTracePage.mockResolvedValue({ entries: [{ seq: 1, kind: "plan_prepared", at_ms: 1 }], next_after: 1 });
});

it("restores durable tasks, pages Trace, shows too-late cancellation and rejects stale list state", async () => {
  const view = render(<OperationCenter active />);
  act(() => snapshot([record]));
  fireEvent.click(screen.getByRole("button", { name: "查看 #7" }));
  await screen.findByText("plan_prepared");
  fireEvent.click(screen.getByRole("button", { name: "后续证据" }));
  expect(getTracePage).toHaveBeenLastCalledWith(7, { afterSeq: 1, limit: 50 });
  cancelOperation.mockResolvedValue({ too_late: true, operation: { ...record, state: "submitted", last_event_seq: 12 } });
  fireEvent.click(screen.getByRole("button", { name: "取消任务" }));
  await screen.findByText("交易已进入广播，无法取消；请核对回执。");
  act(() => snapshot([record]));
  expect(screen.queryByRole("button", { name: "取消任务" })).not.toBeInTheDocument();
  view.rerender(<OperationCenter active={false} />);
  expect(stop).toHaveBeenCalledTimes(1);
});

it("keeps pending writes available for reconciliation after reopening", async () => {
  const view = render(<OperationCenter active />);
  act(() => snapshot([{ ...record, state: "indeterminate", effect_class: "broadcast", plan_snapshot: { transaction: {} } }]));
  fireEvent.click(screen.getByRole("button", { name: "查看 #7" }));
  expect(screen.getByText("write-state: indeterminate")).toBeInTheDocument();
  view.rerender(<OperationCenter active={false} />);
  view.rerender(<OperationCenter active />);
  expect(watchOperationPage).toHaveBeenCalledTimes(2);
  expect(cancelOperation).not.toHaveBeenCalled();
});

it("restores dormant observation details from Native records without resuming", async () => {
  const observationRecord={...record,state:"dormant",plan_snapshot:{kind:"evm_log_observation"}};
  getEvmObservation.mockResolvedValue({operation:observationRecord,checkpoint:{logs:[],next_block:"17"}});
  render(<OperationCenter active />);
  act(() => snapshot([observationRecord]));
  fireEvent.click(screen.getByRole("button",{name:"查看 #7"}));
  await screen.findByText("observation-state: dormant");
  expect(getEvmObservation).toHaveBeenCalledWith(7);
  expect(cancelOperation).not.toHaveBeenCalled();
});

it("opens a quoted write from its durable preparation without authorizing it", async () => {
  const prep={...record,state:"succeeded",plan_snapshot:{kind:"evm_write_preparation"},result:{kind:"write_preparation",value:JSON.stringify({operation_id:8,plan_digest:"frozen"})}};
  getOperation.mockResolvedValue({...record,id:8,state:"prepared",source_operation_id:7,plan_digest:"frozen",effect_class:"broadcast",plan_snapshot:{transaction:{}}});
  render(<OperationCenter active />);act(() => snapshot([prep]));fireEvent.click(screen.getByRole("button",{name:"查看 #7"}));fireEvent.click(screen.getByRole("button",{name:"查看固定写计划 #8"}));await screen.findByText("write-state: prepared");expect(getOperation).toHaveBeenCalledWith(8);expect(cancelOperation).not.toHaveBeenCalled();
});
it("ignores a late cancellation reply after the task center closes",async()=>{
 let finish;cancelOperation.mockImplementationOnce(()=>new Promise(resolve=>{finish=resolve;}));
 const view=render(<OperationCenter active/>);act(()=>snapshot([record]));fireEvent.click(screen.getByRole("button",{name:"查看 #7"}));
 await screen.findByText("plan_prepared");fireEvent.click(screen.getByRole("button",{name:"取消任务"}));
 view.rerender(<OperationCenter active={false}/>);
 await act(async()=>finish({too_late:true,operation:{...record,state:"submitted",last_event_seq:12}}));
 expect(screen.queryByText("交易已进入广播，无法取消；请核对回执。")).toBeNull();
});
