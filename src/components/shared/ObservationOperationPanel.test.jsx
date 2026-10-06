import React from "react";
import { act, fireEvent, render, screen } from "@testing-library/react";
import { beforeEach, expect, it, vi } from "vitest";
import { cancelOperation, getEvmObservation, resumeEvmObservation, watchEvmObservation } from "../../native/client.js";
import ObservationOperationPanel from "./ObservationOperationPanel.jsx";
vi.mock("../../lib/i18n.jsx", () => ({useI18n:() => ({locale:"zh"})}));
vi.mock("../../native/client.js", () => ({cancelOperation:vi.fn(),getEvmObservation:vi.fn(),resumeEvmObservation:vi.fn(),watchEvmObservation:vi.fn()}));
vi.mock("antd", () => ({
  Alert:({title}) => <div role="status">{title}</div>,Button:({children,onClick,loading}) => <button disabled={loading} onClick={onClick}>{children}</button>,Space:({children}) => <div>{children}</div>,Descriptions:({items}) => <div>{items.map((item) => <span key={item.key}>{item.children}</span>)}</div>,Typography:{Text:({children}) => <span>{children}</span>},Table:({dataSource}) => <div>{dataSource.map((row) => <span key={row.id}>{row.block_number}</span>)}</div>,
}));
const initial={operation:{id:7,state:"running",plan_digest:"frozen",last_event_seq:2,plan_snapshot:{address:"contract",max_polls:100,max_events:200}},checkpoint:{next_block:"9007199254740993",polls_used:1,logs:[],stop_reason:null,last_error:null}};
let snapshot;const stop=vi.fn();
beforeEach(() => {vi.resetAllMocks();watchEvmObservation.mockImplementation(({onSnapshot}) => {snapshot=onSnapshot;return stop;});});
it("pauses to a durable checkpoint and resumes only on explicit click", async () => {
  const paused={...initial,operation:{...initial.operation,state:"dormant",last_event_seq:5}};
  getEvmObservation.mockResolvedValue(paused);resumeEvmObservation.mockResolvedValue({...initial,operation:{...initial.operation,id:8,source_operation_id:7,last_event_seq:1}});
  render(<ObservationOperationPanel observation={initial}/>);
  expect(screen.getByText("9007199254740993")).toBeInTheDocument();
  fireEvent.click(screen.getByRole("button",{name:"暂停观察"}));
  await screen.findByText("观察已休眠，游标已保存");expect(cancelOperation).toHaveBeenCalledWith(7);expect(resumeEvmObservation).not.toHaveBeenCalled();
  fireEvent.click(screen.getByRole("button",{name:"继续观察"}));
  await screen.findByText("正在按预算观察事件");expect(resumeEvmObservation).toHaveBeenCalledWith(paused.operation);
  act(() => snapshot(paused));expect(screen.getByText("正在按预算观察事件")).toBeInTheDocument();
});
it("reopening dormant records performs no execution; closing releases the view only", () => {
  const view=render(<ObservationOperationPanel observation={{...initial,operation:{...initial.operation,state:"dormant"}}}/>);
  expect(resumeEvmObservation).not.toHaveBeenCalled();view.unmount();expect(stop).toHaveBeenCalledTimes(1);expect(cancelOperation).not.toHaveBeenCalled();
});
it("does not resume a reorganized or exhausted observation", () => {
  render(<ObservationOperationPanel observation={{...initial,operation:{...initial.operation,state:"dormant"},checkpoint:{...initial.checkpoint,stop_reason:"reorganization"}}}/>);
  expect(screen.queryByRole("button",{name:"继续观察"})).not.toBeInTheDocument();
});
