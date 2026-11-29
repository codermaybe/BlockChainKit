import { act, fireEvent, render, screen } from "@testing-library/react";
import { beforeEach, expect, it, vi } from "vitest";
import RawTransactionPanel from "./RawTransactionPanel.jsx";
import { decodeRawTransaction } from "../../../native/scratchpad.js";
import { ToolNavigationContext } from "../../../state/ToolNavigationContext.jsx";
vi.mock("../../../native/scratchpad.js", () => ({ decodeRawTransaction: vi.fn() }));
vi.mock("../../../lib/i18n.jsx", () => ({ useI18n: () => ({ locale: "zh" }) }));
const reply = { transaction_type: 2, hash: "0x" + "ab".repeat(32), sender: "0x" + "12".repeat(20), to: null, chain_id: "9007199254740993", nonce: "9007199254740995", value: "1", gas_limit: "90000", max_fee_per_gas: "12000000001", max_priority_fee_per_gas: "1000000001", input: "0xaabbccdd", access_list: [], blob_versioned_hashes: [], authorizations: [], encoded_bytes: "120", signature: { r: "1", s: "2", y_parity: "0" } };
beforeEach(() => { vi.resetAllMocks(); decodeRawTransaction.mockResolvedValue(reply); });
it("consumes a handoff only as a draft, clears raw bytes and exports only calldata", async () => {
  const navigate = vi.fn(), request = { token: "one", id: "codecs", payload: { kind: "raw-transaction", raw: "0x02f8" } };
  const consume = vi.fn(), context = { navigate, request, consume };
  const view = render(<ToolNavigationContext.Provider value={context}><RawTransactionPanel /></ToolNavigationContext.Provider>);
  expect(screen.getByLabelText("Raw signed transaction")).toHaveValue("0x02f8"); expect(decodeRawTransaction).not.toHaveBeenCalled();
  expect(consume).toHaveBeenCalledExactlyOnceWith("one");
  fireEvent.click(screen.getByRole("button", { name: "离线解析交易" }));
  await screen.findByText("9007199254740995");
  expect(screen.getByLabelText("Raw signed transaction")).toHaveValue("");
  expect(screen.getByText("9007199254740993")).toBeInTheDocument();
  expect(screen.queryByRole("button", { name: /广播/ })).toBeNull();
  fireEvent.click(screen.getByRole("button", { name: "送入 ABI 解码" }));
  expect(navigate).toHaveBeenCalledWith("abi", { kind: "abi-decode", data: reply.input });
  view.rerender(<ToolNavigationContext.Provider value={{ ...context, request: { ...request } }}><RawTransactionPanel /></ToolNavigationContext.Provider>);
  expect(screen.getByLabelText("Raw signed transaction")).toHaveValue("");
});
it("clears hidden raw input and ignores a delayed decode after editing or hiding", async () => {
  let resolve; decodeRawTransaction.mockReturnValue(new Promise(done => { resolve = done; }));
  const view = render(<RawTransactionPanel />);
  fireEvent.change(screen.getByLabelText("Raw signed transaction"), { target: { value: "0x02f8" } });
  fireEvent.click(screen.getByRole("button", { name: "离线解析交易" }));
  fireEvent.change(screen.getByLabelText("Raw signed transaction"), { target: { value: "0x03" } });
  view.rerender(<RawTransactionPanel active={false} />);
  await act(async () => resolve(reply));
  expect(screen.getByLabelText("Raw signed transaction")).toHaveValue("");
  expect(screen.queryByText(reply.hash)).toBeNull();
  expect(decodeRawTransaction.mock.calls[0][1].signal.aborted).toBe(true);
});

it("defers rendering large calldata until its details are opened", async () => {
  const input = "0x" + "ab".repeat(8192);
  decodeRawTransaction.mockResolvedValue({ ...reply, input });
  render(<RawTransactionPanel />);
  fireEvent.change(screen.getByLabelText("Raw signed transaction"), { target: { value: "0x02f8" } });
  fireEvent.click(screen.getByRole("button", { name: "离线解析交易" }));
  await screen.findByText("完整 Calldata · 8192 bytes");
  expect(screen.queryByText(input)).toBeNull();
  fireEvent.click(screen.getByText("完整 Calldata · 8192 bytes"));
  expect(await screen.findByText(input)).toBeInTheDocument();
});
