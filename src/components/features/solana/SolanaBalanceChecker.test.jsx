import React from "react";
import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, expect, it, vi } from "vitest";
import SolanaBalanceChecker from "./SolanaBalanceChecker.jsx";
import { startSolanaReadBatch } from "../../../native/client.js";
vi.mock("../../../hooks/useSolanaCluster.js", () => ({ useSolanaCluster: () => ({ clusterKey: "sol-devnet", rpc: "https://solana.example", genesisHash: "full-genesis", clusterOptions: [] }) }));
vi.mock("../../../lib/i18n.jsx", () => ({ useI18n: () => ({ locale: "zh" }) }));
vi.mock("../../../native/client.js", () => ({ startSolanaReadBatch: vi.fn() }));
vi.mock("../../shared/ChainRpcSelector.jsx", () => ({ default: ({ family }) => <span>{family}</span> }));
vi.mock("../../shared/SolanaReadBatchPanel.jsx", () => ({ default: ({ batch }) => <span>Batch #{batch.operation.id}</span> }));
vi.mock("antd", () => {
  const Input = ({ value, onChange, ...props }) => <input {...props} value={value} onChange={onChange} />;
  Input.TextArea = function TextArea({ value, onChange, ...props }) { return <textarea {...props} value={value} onChange={onChange} />; };
  const Radio = ({ value, children }) => <span data-value={value}>{children}</span>; Radio.Group = function RadioGroup({ children }) { return <div>{children}</div>; };
  return { Input, Radio, Segmented: () => null, InputNumber: ({ value }) => <span>{value}</span>, Alert: ({ title }) => <div role="alert">{title}</div>, Button: ({ children, onClick, loading }) => <button disabled={loading} onClick={onClick}>{children}</button>, Card: ({ children }) => <div>{children}</div>, Space: ({ children }) => <div>{children}</div>, Typography: { Text: ({ children }) => <span>{children}</span> } };
});
beforeEach(() => vi.resetAllMocks());
it("sends drafts through Native without JS address validation or provider construction", async () => {
  startSolanaReadBatch.mockRejectedValue(new Error("Native rejected address"));
  render(<SolanaBalanceChecker />);
  fireEvent.change(screen.getByLabelText("Solana addresses"), { target: { value: "  invalid draft\n\nsecond draft  " } });
  fireEvent.click(screen.getByText("开始查询"));
  await screen.findByText("Native rejected address");
  expect(startSolanaReadBatch).toHaveBeenCalledWith({ endpoint: "https://solana.example", expectedGenesisHash: "full-genesis", addresses: ["invalid draft", "second draft"], asset: { kind: "sol" }, concurrency: 8 });
});
it("retains the address draft and drops late startup responses when its tab becomes inactive", async () => {
  let finish; startSolanaReadBatch.mockImplementation(() => new Promise((resolve) => { finish = resolve; }));
  const view = render(<SolanaBalanceChecker />);
  fireEvent.change(screen.getByLabelText("Solana addresses"), { target: { value: "address" } });
  fireEvent.click(screen.getByText("开始查询"));
  view.rerender(<SolanaBalanceChecker active={false} />);
  expect(screen.getByLabelText("Solana addresses")).toHaveValue("address");
  await act(async () => { finish({ operation: { id: 7 } }); });
  view.rerender(<SolanaBalanceChecker active />);
  await waitFor(() => expect(screen.getByText("开始查询").disabled).toBe(false));
  expect(screen.queryByText("Batch #7")).toBeNull();
});

it("retains an existing result across tab changes without starting the batch again", async () => {
  startSolanaReadBatch.mockResolvedValue({ operation: { id: 7 } });
  const view = render(<SolanaBalanceChecker />);
  fireEvent.change(screen.getByLabelText("Solana addresses"), { target: { value: "address" } });
  fireEvent.click(screen.getByText("开始查询"));
  await screen.findByText("Batch #7");
  view.rerender(<SolanaBalanceChecker active={false} />);
  view.rerender(<SolanaBalanceChecker active />);
  expect(screen.getByText("Batch #7")).toBeInTheDocument();
  expect(screen.getByLabelText("Solana addresses")).toHaveValue("address");
  expect(startSolanaReadBatch).toHaveBeenCalledTimes(1);
});
