import { act, fireEvent, render, screen } from "@testing-library/react";
import { beforeEach, expect, it, vi } from "vitest";
import RawTransactionPanel from "./RawTransactionPanel.jsx";
import { decodeRawTransaction } from "../../../native/scratchpad.js";
import { ToolNavigationContext } from "../../../state/ToolNavigationContext.jsx";
vi.mock("../../../native/scratchpad.js", () => ({ decodeRawTransaction: vi.fn() }));
vi.mock("../../../lib/i18n.jsx", () => ({ useI18n: () => ({ locale: "zh" }) }));
const reply = { transaction_type: 2, hash: "0x" + "ab".repeat(32), sender: "0x" + "12".repeat(20), to: null, chain_id: "9007199254740993", nonce: "9007199254740995", value: "1", gas_limit: "90000", max_fee_per_gas: "12000000001", max_priority_fee_per_gas: "1000000001", input: "0xaabbccdd", access_list: [], blob_versioned_hashes: [], authorizations: [], encoded_bytes: "120", signature: { r: "1", s: "2", y_parity: "0" } };
beforeEach(() => { vi.resetAllMocks(); decodeRawTransaction.mockResolvedValue(reply); });
it.each([{}, { ctrlKey: true }, { metaKey: true }])("decodes from Enter %j while retaining newlines and IME composition", async modifiers => {
  render(<RawTransactionPanel />);
  const input = screen.getByLabelText("Raw signed transaction");
  fireEvent.keyDown(input, { key: "Enter", ...modifiers });
  expect(decodeRawTransaction).not.toHaveBeenCalled();
  fireEvent.change(input, { target: { value: "0x02f8" } });
  expect(fireEvent.keyDown(input, { key: "Enter", shiftKey: true, ...modifiers })).toBe(true);
  fireEvent.keyDown(input, { key: "Enter", isComposing: true, ...modifiers });
  fireEvent.keyDown(input, { key: "Enter", keyCode: 229, ...modifiers });
  expect(decodeRawTransaction).not.toHaveBeenCalled();
  expect(fireEvent.keyDown(input, { key: "Enter", ...modifiers })).toBe(false);
  await screen.findByText(reply.hash);
  expect(decodeRawTransaction).toHaveBeenCalledExactlyOnceWith("0x02f8", expect.anything());
  expect(input).toHaveValue("0x02f8");
});
it("consumes a handoff only as a draft, keeps editable raw bytes and exports only calldata", async () => {
  const navigate = vi.fn(), request = { token: "one", id: "codecs", payload: { kind: "raw-transaction", raw: "0x02f8" } };
  const consume = vi.fn(), context = { navigate, request, consume };
  const view = render(<ToolNavigationContext.Provider value={context}><RawTransactionPanel /></ToolNavigationContext.Provider>);
  expect(screen.getByLabelText("Raw signed transaction")).toHaveValue("0x02f8"); expect(decodeRawTransaction).not.toHaveBeenCalled();
  expect(consume).toHaveBeenCalledExactlyOnceWith("one");
  fireEvent.click(screen.getByRole("button", { name: "离线解析交易" }));
  await screen.findByText("9007199254740995");
  expect(screen.getByLabelText("Raw signed transaction")).toHaveValue("0x02f8");
  expect(screen.getByText("9007199254740993")).toBeInTheDocument();
  expect(screen.queryByRole("button", { name: /广播/ })).toBeNull();
  fireEvent.click(screen.getByRole("button", { name: "送入 ABI 解码" }));
  expect(navigate).toHaveBeenCalledWith("abi", { kind: "abi-decode", data: reply.input });
  view.rerender(<ToolNavigationContext.Provider value={{ ...context, request: { ...request } }}><RawTransactionPanel /></ToolNavigationContext.Provider>);
  expect(screen.getByLabelText("Raw signed transaction")).toHaveValue("0x02f8");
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

it("defers large calldata, releases its hidden DOM and restores it without decoding again", async () => {
  const input = "0x" + "ab".repeat(8192);
  decodeRawTransaction.mockResolvedValue({ ...reply, input });
  const view = render(<RawTransactionPanel />);
  fireEvent.change(screen.getByLabelText("Raw signed transaction"), { target: { value: "0x02f8" } });
  fireEvent.click(screen.getByRole("button", { name: "离线解析交易" }));
  await screen.findByText("完整 Calldata · 8192 bytes");
  expect(screen.queryByText(input)).toBeNull();
  fireEvent.click(screen.getByText("完整 Calldata · 8192 bytes"));
  expect(await screen.findByText(input)).toBeInTheDocument();
  view.rerender(<RawTransactionPanel active={false} />);
  expect(screen.queryByText(input)).toBeNull();
  expect(screen.getByLabelText("Raw signed transaction")).toHaveValue("");
  view.rerender(<RawTransactionPanel active />);
  expect(await screen.findByText(input)).toBeInTheDocument();
  expect(decodeRawTransaction).toHaveBeenCalledTimes(1);
});

it("preserves a rejected input for correction and decodes the corrected text", async () => {
  decodeRawTransaction.mockRejectedValueOnce(new Error("Truncated transaction"));
  render(<RawTransactionPanel />);
  const input = screen.getByLabelText("Raw signed transaction");
  fireEvent.change(input, { target: { value: "  0x02  " } });
  fireEvent.click(screen.getByRole("button", { name: "离线解析交易" }));
  await screen.findByText("Truncated transaction");
  expect(input).toHaveValue("  0x02  ");
  fireEvent.change(input, { target: { value: "0x02f8" } });
  // The fading loading icon remains accessible until its CSS animation ends.
  const decodeButton = screen.getByRole("button", { name: /离线解析交易/ });
  expect(decodeButton).toBeEnabled();
  fireEvent.click(decodeButton);
  await screen.findByText(reply.hash);
  expect(input).toHaveValue("0x02f8");
  expect(decodeRawTransaction).toHaveBeenNthCalledWith(1, "0x02", expect.anything());
  expect(decodeRawTransaction).toHaveBeenNthCalledWith(2, "0x02f8", expect.anything());
});
