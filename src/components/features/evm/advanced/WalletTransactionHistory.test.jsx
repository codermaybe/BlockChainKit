import { getOperation } from "../../../../native/client.js";
import React from "react";
import { act, fireEvent, render, screen } from "@testing-library/react";
import { beforeEach, expect, it, vi } from "vitest";
import WalletTransactionHistory from "./WalletTransactionHistory.jsx";
import { fetchTxList } from "../../../../services/explorer/explorerApiService.js";
vi.mock("../../../../native/client.js", () => ({ getOperation: vi.fn(), waitForOperation: vi.fn(), formatNativeUnits: value => value }));
let chain;
vi.mock("../../../../hooks/useChainRpc.js", () => ({ useChainRpc: () => chain }));
vi.mock("../../../../lib/i18n.jsx", () => ({ useI18n: () => ({ locale: "zh" }) }));
vi.mock("../../../../services/explorer/explorerApiService.js", () => ({ fetchTxList: vi.fn() }));
vi.mock("../../../shared/ChainRpcSelector.jsx", () => ({ default: () => <span>Chain selector</span> }));
vi.mock("../../../shared/ConnectionCredentialControl.jsx", () => ({ default: () => <span>Credential</span> }));
vi.mock("antd", () => {
  const Input = ({ value, onChange, placeholder }) => <input placeholder={placeholder} value={value} onChange={onChange} />;
  Input.Search = function SearchInput({ value, onChange, placeholder, enterButton, onSearch, disabled }) { return <div><Input value={value} onChange={onChange} placeholder={placeholder} /><button disabled={disabled} onClick={onSearch}>{enterButton}</button></div>; };
  return { Input, Card: ({ children }) => <div>{children}</div>, Space: ({ children }) => <div>{children}</div>,
    Alert: ({ title }) => <div>{title}</div>, Typography: { Title: ({ children }) => <h2>{children}</h2>, Text: ({ children }) => <span>{children}</span> },
    Select: ({ value, options, onChange }) => <select value={value} onChange={(event) => onChange(event.target.value)}>{options.map((item) => <option key={item.value} value={item.value}>{item.label}</option>)}</select>,
    Spin: () => <span>Loading</span>, Table: ({ dataSource }) => <div>{dataSource.map((item) => <span key={item.hash}>{item.hash}</span>)}</div>, message: { error: vi.fn(), success: vi.fn() },
  };
});
beforeEach(() => { chain = { chainKey: "eth-sepolia", chainId: 11155111, rpc: "https://rpc.example", symbol: "ETH" }; vi.clearAllMocks(); });
it("delegates unvalidated addresses to Native and retains its failure instead of launching a block scan", async () => {
  fetchTxList.mockRejectedValueOnce(new Error("Native invalid address"));
  render(<WalletTransactionHistory />);
  fireEvent.change(screen.getByPlaceholderText("请输入以太坊地址 (0x...)"), { target: { value: "invalid-draft" } });
  await act(async () => fireEvent.click(screen.getByText("查询")));
  expect(fetchTxList).toHaveBeenCalledWith(expect.objectContaining({ address: "invalid-draft", offset: 10 }));
  expect(screen.getByText("Native invalid address")).toBeTruthy();
  expect(screen.queryByText("Native RPC")).toBeNull();
});
it("keeps the bounded Explorer operation visible and ignores late rows after a chain change", async () => {
  let finish;
  fetchTxList.mockImplementationOnce(({ onOperation }) => { onOperation({ id: 7 }); return new Promise((resolve) => { finish = resolve; }); });
  const view = render(<WalletTransactionHistory />);
  fireEvent.click(screen.getByText("查询"));
  expect(screen.getByText(/#7/)).toBeTruthy();
  const signal = fetchTxList.mock.calls[0][0].signal;
  chain = { ...chain, chainKey: "eth-mainnet", chainId: 1 }; view.rerender(<WalletTransactionHistory />);
  expect(signal.aborted).toBe(true);
  await act(async () => finish({ result: [{ hash: "old-hash", time_stamp: "1700000000" }] }));
  expect(screen.queryByText("old-hash")).toBeNull();
  expect(screen.queryByText(/#7/)).toBeNull();
});

it("rebuilds Explorer rows from the retained operation when the page returns", async () => {
  let finish;
  fetchTxList.mockImplementationOnce(({ onOperation }) => { onOperation({ id: 9, state: "running" }); return new Promise(resolve => { finish = resolve; }); });
  const view = render(<WalletTransactionHistory />);
  fireEvent.click(screen.getByText("查询"));
  view.rerender(<WalletTransactionHistory active={false} />);
  expect(fetchTxList.mock.calls[0][0].signal.aborted).toBe(true);
  await act(async () => finish({ result: [{ hash: "obsolete", time_stamp: "1700000000" }] }));
  getOperation.mockResolvedValueOnce({ id: 9, state: "succeeded", result: { kind: "explorer", value: JSON.stringify({ kind: "transactions", rows: [{ hash: "restored", time_stamp: "1700000000" }] }) } });
  view.rerender(<WalletTransactionHistory active />);
  expect(await screen.findByText("restored")).toBeInTheDocument();
  expect(screen.queryByText("obsolete")).toBeNull();
  expect(getOperation).toHaveBeenCalledExactlyOnceWith(9);
  expect(fetchTxList).toHaveBeenCalledTimes(1);
});

it("does not imply public RPC candidates provide an Explorer history API", () => {
  chain = { ...chain, chainKey: "eip155-137", chainId: 137 };
  render(<WalletTransactionHistory />);
  expect(screen.getByText(/公共 RPC 不等同于交易历史 API/)).toBeVisible();
  expect(screen.queryByText("Credential")).toBeNull();
  expect(screen.getByText("查询")).toBeDisabled();
  fireEvent.click(screen.getByText("查询"));
  expect(fetchTxList).not.toHaveBeenCalled();
});
