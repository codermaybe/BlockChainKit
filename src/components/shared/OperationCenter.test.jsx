import React from "react";
import { act, fireEvent, render, screen } from "@testing-library/react";
import { beforeEach, expect, it, vi } from "vitest";
import { cancelOperation, getArtifactPage, getTracePage, getEvmObservation, getOperation, getPendingTransactions, watchOperationPage } from "../../native/client.js";
import OperationCenter from "./OperationCenter.jsx";
import { ToolNavigationContext } from "../../state/ToolNavigationContext.jsx";

vi.mock("../../lib/i18n.jsx", () => ({ useI18n: () => ({ locale: "zh" }) }));
vi.mock("../../native/client.js", () => ({ cancelOperation: vi.fn(), getArtifactPage: vi.fn(), getTracePage: vi.fn(), getEvmObservation:vi.fn(), getOperation:vi.fn(), getPendingTransactions:vi.fn(), watchOperationPage: vi.fn() }));
vi.mock("./WriteOperationPanel.jsx", () => ({ default: ({ operation }) => <div>write-state: {operation.state}</div> }));
vi.mock("./BatchOperationPanel.jsx", () => ({ default: () => <div>batch detail</div> }));
vi.mock("./ReadBatchOperationPanel.jsx", () => ({ default: () => <div>read batch detail</div> }));
vi.mock("./ObservationOperationPanel.jsx", () => ({ default: ({observation}) => <div>observation-state: {observation.operation.state}</div> }));
vi.mock("./PendingTransactionsPanel.jsx", () => ({ default: ({observation}) => <div>pending-state: {observation.operation.state}</div> }));
vi.mock("./TransactionInspectionPanel.jsx", () => ({ default: ({operation}) => <div>transaction-state: {operation.result.transaction_inspection.state}</div> }));
vi.mock("./ContractDebugResult.jsx", () => ({ default: ({ operation, onRequestTrace }) => <div>debug-abi: {operation.result.transaction_debug.abi_digest}{onRequestTrace && <button onClick={onRequestTrace}>trace</button>}</div> }));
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

it("keeps expanded evidence current across duplicate, newer and stale snapshots", async () => {
  const completed = { ...record, state: "succeeded", result: { kind: "balance", value: "saved evidence" } };
  render(<OperationCenter active />);
  act(() => snapshot([completed]));
  await act(async () => fireEvent.click(screen.getByRole("button", { name: "查看 #7" })));
  const summary = screen.getByText("原始结果");
  const details = summary.closest("details");
  await act(async () => { details.open = true; fireEvent(details, new Event("toggle")); });
  expect(details.querySelector("pre")).toHaveTextContent("saved evidence");
  act(() => snapshot([structuredClone(completed)]));
  expect(details).toHaveAttribute("open");
  expect(details.querySelector("pre")).toHaveTextContent("saved evidence");

  const newer = { ...completed, last_event_seq: 11, result: { kind: "balance", value: "new evidence" } };
  await act(async () => snapshot([newer]));
  expect(details.querySelector("pre")).toHaveTextContent("new evidence");
  act(() => snapshot([completed]));
  expect(details.querySelector("pre")).toHaveTextContent("new evidence");
});

it("applies task membership and order changes even when journal sequences match", async () => {
  const first = { ...record, state: "succeeded" };
  const second = { ...first, id: 8 };
  const third = { ...first, id: 9 };
  render(<OperationCenter active />);
  const taskButtons = () => screen.queryAllByRole("button", { name: /^查看 #/ }).map(button => button.textContent);
  act(() => snapshot([first, second]));
  expect(taskButtons()).toEqual(["查看 #7", "查看 #8"]);
  act(() => snapshot([structuredClone(second), structuredClone(first)]));
  expect(taskButtons()).toEqual(["查看 #8", "查看 #7"]);
  act(() => snapshot([third, second]));
  expect(taskButtons()).toEqual(["查看 #9", "查看 #8"]);
  act(() => snapshot([second]));
  expect(taskButtons()).toEqual(["查看 #8"]);
  act(() => snapshot([]));
  expect(taskButtons()).toEqual([]);
});

it("keeps pending writes available for reconciliation after reopening", async () => {
  const view = render(<OperationCenter active />);
  act(() => snapshot([{ ...record, state: "indeterminate", effect_class: "broadcast", plan_snapshot: { transaction: {} } }]));
  await act(async () => fireEvent.click(screen.getByRole("button", { name: "查看 #7" })));
  expect(await screen.findByText("plan_prepared")).toBeInTheDocument();
  expect(screen.getByText("write-state: indeterminate")).toBeInTheDocument();
  view.rerender(<OperationCenter active={false} />);
  await act(async () => view.rerender(<OperationCenter active />));
  expect(await screen.findByText("plan_prepared")).toBeInTheDocument();
  expect(screen.getByText("write-state: indeterminate")).toBeInTheDocument();
  expect(watchOperationPage).toHaveBeenCalledTimes(2);
  expect(cancelOperation).not.toHaveBeenCalled();
});

it("restores node-local rescue evidence as read-only without reopening a signing confirmation", async () => {
  const pool = { ...record, state: "succeeded", observed_chain_id: "0x1", plan_snapshot: { endpoint: "https://rpc.example", expected_network: "0x1", method: { transaction_rescue: { query: { kind: "pool" } } } },
    result: { transaction_rescue: { kind: "pool", address: `0x${"12".repeat(20)}`, transactions: [], truncated: false, latest_nonce: "4", pending_nonce: "5", observed_at_ms: 1 } } };
  const navigate = vi.fn();
  render(<ToolNavigationContext.Provider value={{ navigate }}><OperationCenter active /></ToolNavigationContext.Provider>);
  act(() => snapshot([pool]));
  await act(async () => fireEvent.click(screen.getByRole("button", { name: "查看 #7" })));
  expect(await screen.findByText("plan_prepared")).toBeInTheDocument();
  expect(screen.getByText(pool.result.transaction_rescue.address)).toBeInTheDocument();
  expect(screen.getByText("https://rpc.example")).toBeInTheDocument();
  expect(screen.getByText("Chain ID").nextElementSibling).toHaveTextContent("0x1");
  expect(screen.getByText("Latest nonce").nextElementSibling).toHaveTextContent("4");
  expect(screen.getByText("Pending nonce").nextElementSibling).toHaveTextContent("5");
  expect(screen.queryByRole("button", { name: "确认并广播" })).toBeNull();
  expect(screen.queryByRole("button", { name: "选择哈希" })).toBeNull();
  expect(cancelOperation).not.toHaveBeenCalled();
  expect(navigate).not.toHaveBeenCalled();
  fireEvent.click(screen.getByRole("button", { name: "载入卡单处理草稿" }));
  expect(navigate).toHaveBeenCalledExactlyOnceWith("transfer", { kind: "transaction-rescue", hash: undefined, address: pool.result.transaction_rescue.address, action: undefined, endpoint: "https://rpc.example", expectedNetwork: "0x1" });
});

it("offers inspection for a historical failed rescue record without inventing its unsupported subtype", async () => {
  const hash = `0x${"ab".repeat(32)}`;
  const failed = { ...record, id: 59, state: "failed", plan_snapshot: {
    endpoint: "https://original.example", expected_network: "0x1", method: { transaction_rescue: { query: { kind: "source", hash } } },
  }, error: { code: "unsupported", message: "replacement supports only non-creation type 0, 1 and 2 transactions; blob, authorization and unknown envelopes are not converted" } };
  const navigate = vi.fn();
  render(<ToolNavigationContext.Provider value={{ navigate }}><OperationCenter active /></ToolNavigationContext.Provider>);
  act(() => snapshot([failed]));
  await act(async () => fireEvent.click(screen.getByRole("button", { name: "查看 #59" })));
  expect(await screen.findByText("plan_prepared")).toBeInTheDocument();
  expect(screen.getByText("原交易暂不支持替换，请查看交易类型与接收地址")).toBeInTheDocument();
  expect(screen.queryByText(failed.error.message)).toBeNull();
  expect(screen.queryByText("交易类型")).toBeNull();
  fireEvent.click(screen.getByRole("button", { name: "查看原交易" }));
  expect(navigate).toHaveBeenCalledExactlyOnceWith("chain-data", { kind: "transaction-inspection", hash, endpoint: "https://original.example", expectedNetwork: "0x1" });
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
  render(<OperationCenter active />);act(() => snapshot([prep]));fireEvent.click(screen.getByRole("button",{name:"查看 #7"}));fireEvent.click(screen.getByRole("button",{name:"查看交易计划 #8"}));await screen.findByText("write-state: prepared");expect(getOperation).toHaveBeenCalledWith(8);expect(cancelOperation).not.toHaveBeenCalled();
});
it("ignores a late cancellation reply after the task center closes",async()=>{
 let finish;cancelOperation.mockImplementationOnce(()=>new Promise(resolve=>{finish=resolve;}));
 const view=render(<OperationCenter active/>);act(()=>snapshot([record]));fireEvent.click(screen.getByRole("button",{name:"查看 #7"}));
 await screen.findByText("plan_prepared");fireEvent.click(screen.getByRole("button",{name:"取消任务"}));
 view.rerender(<OperationCenter active={false}/>);
 await act(async()=>finish({too_late:true,operation:{...record,state:"submitted",last_event_seq:12}}));
 expect(screen.queryByText("交易已进入广播，无法取消；请核对回执。")).toBeNull();
});

it("opens complete result and Trace evidence without duplicate links or automatic reads", async () => {
  const resultArtifact = { id: 3, sha256: "result-hash", size: 8, kind: "rpc-response" };
  const traceArtifact = { id: 4, sha256: "trace-hash", size: 19, kind: "write_rpc_response" };
  getTracePage.mockResolvedValue({ entries: [
    { seq: 1, kind: "artifact_stored", at_ms: 1, detail: resultArtifact },
    { seq: 2, kind: "rpc_response", at_ms: 1, detail: { artifact: traceArtifact, body_preview: "preview" } },
  ], next_after: null });
  getArtifactPage.mockResolvedValue({ operation_id: 7, artifact: traceArtifact, offset: 0, next_offset: null, encoding: "utf8", content: "full saved evidence" });
  render(<OperationCenter active />);
  act(() => snapshot([{ ...record, state: "succeeded", result: { kind: "balance", value: "1", artifact: resultArtifact } }]));
  fireEvent.click(screen.getByRole("button", { name: "查看 #7" }));
  await screen.findByRole("button", { name: "查看完整证据 #4" });
  expect(screen.getAllByRole("button", { name: "查看完整证据 #3" })).toHaveLength(1);
  expect(getArtifactPage).not.toHaveBeenCalled();
  fireEvent.click(screen.getByRole("button", { name: "查看完整证据 #4" }));
  await screen.findByText("full saved evidence");
  expect(getArtifactPage).toHaveBeenCalledWith(7, 4, { offset: 0, limit: 16384 });
});

it("opens a linked operation outside the visible page and ignores a late previous link", async () => {
  let finishOld;
  getOperation.mockImplementationOnce(() => new Promise(resolve => { finishOld = resolve; })).mockResolvedValueOnce({ ...record, id: 92, state: "submitted", effect_class: "broadcast", plan_snapshot: { transaction: {} } });
  const view = render(<OperationCenter active selectionRequest={{ id: 91 }} />);
  view.rerender(<OperationCenter active selectionRequest={{ id: 92 }} />);
  await screen.findByText("write-state: submitted");
  await act(async () => finishOld({ ...record, id: 91, state: "failed", effect_class: "broadcast", plan_snapshot: { transaction: {} } }));
  expect(screen.queryByText("write-state: failed")).toBeNull();
  expect(getOperation).toHaveBeenCalledWith(92);
});

it("restores pending observation through its typed snapshot without restarting it", async () => {
  const pending = { ...record, state: "dormant", plan_snapshot: { kind: "evm_pending_transactions" } };
  getPendingTransactions.mockResolvedValue({ operation: pending, checkpoint: { hashes: [] } });
  render(<OperationCenter active />);
  act(() => snapshot([pending]));
  fireEvent.click(screen.getByRole("button", { name: "查看 #7" }));
  await screen.findByText("pending-state: dormant");
  expect(getPendingTransactions).toHaveBeenCalledWith(7);
  expect(cancelOperation).not.toHaveBeenCalled();
});

it("uses transaction facts for saved transaction inspections", async () => {
  render(<OperationCenter active />);
  act(() => snapshot([{ ...record, state: "succeeded", result: { transaction_inspection: { state: "pending" } } }]));
  fireEvent.click(screen.getByRole("button", { name: "查看 #7" }));
  await screen.findByText("transaction-state: pending");
});

it("opens saved ABI debug evidence without a live directory or requesting another trace", async () => {
  render(<OperationCenter active />);
  act(() => snapshot([{ ...record, state: "succeeded", result: { transaction_debug: { abi_digest: "frozen-abi-version" } } }]));
  fireEvent.click(screen.getByRole("button", { name: "查看 #7" }));
  await screen.findByText("debug-abi: frozen-abi-version");
  expect(screen.queryByRole("button", { name: "trace" })).toBeNull();
});

it("restores signature evidence without offering to sign the saved plan again", async () => {
  const signed = {
    ...record, state: "succeeded", effect_class: "sign", adapter_kind: "local",
    plan_snapshot: { kind: "evm_message_signature", preview: {
      intent: { kind: "personal", encoding: "utf8", message: "reviewed message" },
      signing_digest: "0xdigest", message_bytes: 16, warnings: [],
    } },
    result: { kind: "signature", value: JSON.stringify({
      recovered_address: "0x1111111111111111111111111111111111111111",
      matches_expected: true, canonical_signature: "0xcanonical", compact_signature: "0xcompact",
    }) },
  };
  render(<OperationCenter active />);
  act(() => snapshot([signed]));
  fireEvent.click(screen.getByRole("button", { name: "查看 #7" }));
  await screen.findByText("reviewed message");
  expect(screen.getByText("与预期地址一致")).toBeInTheDocument();
  expect(screen.getByText("0xcanonical")).toBeInTheDocument();
  expect(screen.queryByRole("button", { name: "确认签名" })).toBeNull();
  expect(screen.queryByLabelText("会话签名私钥")).toBeNull();
  expect(cancelOperation).not.toHaveBeenCalled();
});
