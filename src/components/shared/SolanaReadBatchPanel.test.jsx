import React from "react";
import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, expect, it, vi } from "vitest";
import SolanaReadBatchPanel from "./SolanaReadBatchPanel.jsx";
import { cancelOperation, getSolanaReadBatch, watchSolanaReadBatch } from "../../native/client.js";
vi.mock("../../lib/i18n.jsx", () => ({ useI18n: () => ({ locale: "zh" }) }));
vi.mock("../../native/client.js", () => ({ cancelOperation: vi.fn(), getSolanaReadBatch: vi.fn(), watchSolanaReadBatch: vi.fn() }));
vi.mock("antd", () => ({
  Alert: ({ title }) => <div role="status">{title}</div>, Button: ({ children, onClick, loading }) => <button disabled={loading} onClick={onClick}>{children}</button>, Space: ({ children }) => <div>{children}</div>,
  Typography: { Text: ({ children }) => <span>{children}</span> }, Descriptions: ({ items }) => <dl>{items.map((item) => <div key={item.key}>{item.label}: {item.children}</div>)}</dl>,
  Table: ({ dataSource }) => <div>{dataSource.map((row) => <span key={row.operation_id}>{row.display_value ?? "unavailable"} / {row.raw_value} / {row.slot}</span>)}</div>,
}));
const batch = { operation: { id: 7, state: "running", last_event_seq: 2, plan_snapshot: { endpoint: "https://solana.example", expected_genesis_hash: "expected-genesis", commitment: "confirmed", asset: { kind: "sol" } } }, children: [{ id: 8, last_event_seq: 3 }], rows: [{ operation_id: 8, state: "running", address: "address", raw_value: null, display_value: null, slot: null }], metadata: null, observed_genesis_hash: null };
beforeEach(() => vi.resetAllMocks());
it("rehydrates exact quantities and slots while rejecting older child snapshots", async () => {
  let options; const stop = vi.fn(); watchSolanaReadBatch.mockImplementation((next) => { options = next; return stop; });
  const view = render(<SolanaReadBatchPanel batch={batch} />);
  const completed = { ...batch, operation: { ...batch.operation, state: "succeeded", last_event_seq: 4 }, children: [{ id: 8, last_event_seq: 9 }], observed_genesis_hash: "expected-genesis", rows: [{ operation_id: 8, state: "succeeded", raw_value: "18446744073709551615", display_value: "18446744073.709551615", slot: "18446744073709551615" }] };
  act(() => options.onSnapshot(completed));
  expect(screen.getByText(/18446744073.709551615/)).toBeTruthy();
  act(() => options.onSnapshot({ ...completed, children: [{ id: 8, last_event_seq: 8 }], rows: batch.rows }));
  expect(screen.getByText(/18446744073.709551615/)).toBeTruthy();
  view.unmount(); expect(stop).toHaveBeenCalledOnce();
  act(() => options.onSnapshot(batch));
});
it("keeps interrupted work and metadata failures visible without rerunning it", () => {
  watchSolanaReadBatch.mockReturnValue(vi.fn());
  render(<SolanaReadBatchPanel batch={{ ...batch, operation: { ...batch.operation, state: "interrupted", error: { message: "unsupported mint" }, plan_snapshot: { ...batch.operation.plan_snapshot, asset: { kind: "spl", mint: "mint" } } }, children: [{ id: 8, error: { message: "unsupported mint" } }] }} />);
  expect(screen.getByText("已中断，不会自动重跑")).toBeTruthy();
  expect(screen.getByText("Mint #8: unsupported mint")).toBeTruthy();
  expect(screen.queryByText("停止查询")).toBeNull();
});
it("requests cancellation then rehydrates the durable outcome", async () => {
  watchSolanaReadBatch.mockReturnValue(vi.fn()); cancelOperation.mockResolvedValue({}); getSolanaReadBatch.mockResolvedValue({ ...batch, operation: { ...batch.operation, state: "cancelled", last_event_seq: 5 } });
  render(<SolanaReadBatchPanel batch={batch} />);
  fireEvent.click(screen.getByText("停止查询"));
  await waitFor(() => expect(getSolanaReadBatch).toHaveBeenCalledWith(7));
  await screen.findByText("已停止，完成结果已保留");
});
