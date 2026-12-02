import { getOperation } from "../../../../native/client.js";
import React from "react";
import { act, fireEvent, render, screen } from "@testing-library/react";
import { beforeEach, expect, it, vi } from "vitest";
import GetBalanceByEtherscanApi from "./GetBalanceByEtherscanApi.jsx";
import { fetchNativeBalance } from "../../../../services/explorer/explorerApiService.js";
vi.mock("../../../../native/client.js", () => ({ getOperation: vi.fn(), waitForOperation: vi.fn(), formatNativeUnits: value => value }));
let chain = { chainKey: "eth-sepolia", chainId: 11155111, rpc: "https://rpc.example", symbol: "ETH" };
vi.mock("../../../../hooks/useChainRpc.js", () => ({ useChainRpc: () => chain }));
vi.mock("../../../../lib/i18n.jsx", () => ({ useI18n: () => ({ locale: "zh" }) }));
vi.mock("../../../../services/explorer/explorerApiService.js", () => ({ fetchNativeBalance: vi.fn() }));
vi.mock("../../../shared/ChainRpcSelector.jsx", () => ({ default: () => <span>Chain selector</span> }));
vi.mock("../../../shared/ConnectionCredentialControl.jsx", () => ({ default: () => <span>Session credential</span> }));
vi.mock("antd", () => ({
  Input: ({ value, onChange, placeholder }) => <input placeholder={placeholder} value={value} onChange={onChange} />,
  Button: ({ children, onClick, loading, disabled }) => <button disabled={loading || disabled} onClick={onClick}>{children}</button>,
  Card: ({ children }) => <div>{children}</div>, Space: ({ children }) => <div>{children}</div>,
  Typography: { Text: ({ children }) => <span>{children}</span> }, Alert: ({ title }) => <div>{title}</div>,
  message: { error: vi.fn(), success: vi.fn() },
}));
it("clears old context and ignores a late Explorer result after the selected chain changes", async () => {
  let finish;
  fetchNativeBalance.mockImplementationOnce(({ onOperation }) => { onOperation({ id: 7 }); return new Promise((resolve) => { finish = resolve; }); });
  const view = render(<GetBalanceByEtherscanApi />);
  fireEvent.change(screen.getByPlaceholderText("0x..."), { target: { value: "public-address" } });
  fireEvent.click(screen.getByText("开始查询"));
  expect(screen.getByText(/#7/)).toBeTruthy();
  const signal = fetchNativeBalance.mock.calls[0][0].signal;
  chain = { ...chain, chainKey: "eth-mainnet", chainId: 1 };
  view.rerender(<GetBalanceByEtherscanApi />);
  expect(signal.aborted).toBe(true);
  await act(async () => { finish({ result: "old-balance", chain: { symbol: "ETH" } }); });
  expect(screen.queryByText(/old-balance/)).toBeNull();
  expect(screen.queryByText(/#7/)).toBeNull();
  expect(screen.getByText("开始查询").disabled).toBe(false);
});

beforeEach(() => vi.clearAllMocks());
it("restores the same Explorer balance operation after hiding without repeating the query", async () => {
  let finish;
  fetchNativeBalance.mockImplementationOnce(({ onOperation }) => { onOperation({ id: 9, state: "running" }); return new Promise(resolve => { finish = resolve; }); });
  const view = render(<GetBalanceByEtherscanApi />);
  fireEvent.change(screen.getByPlaceholderText("0x..."), { target: { value: "public-address" } });
  fireEvent.click(screen.getByText("开始查询"));
  view.rerender(<GetBalanceByEtherscanApi active={false} />);
  expect(fetchNativeBalance.mock.calls[0][0].signal.aborted).toBe(true);
  await act(async () => finish({ result: "obsolete", chain: { symbol: "ETH" } }));
  getOperation.mockResolvedValueOnce({ id: 9, state: "succeeded", result: { kind: "explorer", value: JSON.stringify({ kind: "balance", amount: "123" }) } });
  view.rerender(<GetBalanceByEtherscanApi active />);
  expect(await screen.findByText("123")).toBeInTheDocument();
  expect(getOperation).toHaveBeenCalledExactlyOnceWith(9);
  expect(fetchNativeBalance).toHaveBeenCalledTimes(1);
  expect(screen.getByPlaceholderText("0x...")).toHaveValue("public-address");
});

it("does not offer Etherscan credentials or submit a query for an RPC-only network", () => {
  chain = { ...chain, chainKey: "eip155-137", chainId: 137 };
  render(<GetBalanceByEtherscanApi />);
  expect(screen.getByText(/此网络未配置 Explorer API/)).toBeVisible();
  expect(screen.queryByText("Session credential")).toBeNull();
  expect(screen.getByText("开始查询")).toBeDisabled();
  fireEvent.click(screen.getByText("开始查询"));
  expect(fetchNativeBalance).not.toHaveBeenCalled();
});
