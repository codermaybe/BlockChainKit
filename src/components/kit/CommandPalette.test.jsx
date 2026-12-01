import { fireEvent, render, screen } from "@testing-library/react";
import { expect, it, vi } from "vitest";
import CommandPalette, { suggestedDestinations } from "./CommandPalette.jsx";
vi.mock("../../lib/i18n.jsx", () => ({ useI18n: () => ({ locale: "zh", t: key => key }) }));
vi.mock("antd", () => ({
  Input: props => <input {...props} />,
  Modal: ({ open, children }) => open ? <div role="dialog">{children}</div> : null,
}));
it("suggests typed destinations without treating ambiguous hex as a decoded transaction", () => {
  const address = `0x${"a".repeat(40)}`;
  const hash = `0x${"a".repeat(64)}`;
  expect(suggestedDestinations(address, true).map(item => item.payload.kind)).toEqual(["account-balance", "account-storage", "account-delegation", "account-history"]);
  expect(suggestedDestinations(hash, true).map(item => item.payload.kind)).toEqual(["transaction-inspection", "transaction-debug"]);
  expect(suggestedDestinations(`${hash}1234`, true).map(item => item.payload.kind)).toEqual(["abi-decode", "raw-transaction"]);
  expect(suggestedDestinations("0xzz", true)).toEqual([]);
});
it("keyboard selection carries an explicit read intent and ignores composition Enter", () => {
  const select = vi.fn(); const close = vi.fn();
  render(<CommandPalette open onClose={close} onSelect={select} />);
  const input = screen.getByLabelText("工具名、地址、交易哈希或 Calldata");
  const hash = `0x${"a".repeat(64)}`;
  fireEvent.change(input, { target: { value: hash } });
  fireEvent.keyDown(input, { key: "Enter", isComposing: true });
  expect(select).not.toHaveBeenCalled();
  fireEvent.keyDown(input, { key: "ArrowDown" });
  fireEvent.keyDown(input, { key: "Enter" });
  expect(select).toHaveBeenCalledWith("contract", { kind: "transaction-debug", hash });
  expect(close).toHaveBeenCalledOnce();
});
it("recognizes selector-only and short even-byte calldata but rejects odd bytes", () => {
  expect(suggestedDestinations("0x12345678", false)[0].payload).toEqual({ kind: "abi-decode", data: "0x12345678" });
  expect(suggestedDestinations("0x1234567890", false)).toHaveLength(2);
  expect(suggestedDestinations("0x123456789", false)).toEqual([]);
});
it("does not display unrecognized sensitive clipboard content", () => {
  render(<CommandPalette open clipboardRequest={{ sequence: 1, value: "secret recovery words" }} onClose={vi.fn()} onSelect={vi.fn()} />);
  expect(screen.getByLabelText("工具名、地址、交易哈希或 Calldata").value).toBe("");
  expect(screen.queryByText("secret recovery words")).toBeNull();
});
it("suggests recognized clipboard destinations without rendering clipboard bytes or auto-selecting", () => {
  const select = vi.fn(); const value = "0x12345678";
  render(<CommandPalette open clipboardRequest={{ sequence: 1, value }} onClose={vi.fn()} onSelect={select} />);
  expect(screen.getByLabelText("工具名、地址、交易哈希或 Calldata")).toHaveValue("");
  expect(screen.queryByText(value)).toBeNull(); expect(select).not.toHaveBeenCalled();
  fireEvent.click(screen.getByText("解码 Calldata"));
  expect(select).toHaveBeenCalledWith("abi", { kind: "abi-decode", data: value });
});
