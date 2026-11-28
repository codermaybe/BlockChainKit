import { act, fireEvent, render, screen } from "@testing-library/react";
import { beforeEach, expect, it, vi } from "vitest";
import { I18nProvider } from "../../lib/i18n.jsx";
import { ToolActivityProvider } from "../../state/ToolLifecycleContext.jsx";
import { decodeReceiptLog } from "../../native/chainInspector.js";
import ReceiptLogsPanel from "./ReceiptLogsPanel.jsx";
vi.mock("../../native/chainInspector.js", () => ({ decodeReceiptLog: vi.fn() }));
vi.mock("antd", () => ({
  Alert: ({ title }) => <div role="alert">{title}</div>,
  Button: ({ children, onClick, loading, disabled }) => <button disabled={loading || disabled} onClick={onClick}>{children}</button>,
  Input: props => <input {...props} />,
  Pagination: ({ onChange }) => <button onClick={() => onChange(2)}>Next</button>,
}));
const log = { address: `0x${"11".repeat(20)}`, topics: [`0x${"ab".repeat(32)}`], data: `0x${"ff".repeat(32)}` };
beforeEach(() => { vi.resetAllMocks(); localStorage.setItem("chainkit-locale", "zh"); });
const tree = (receipt, active = true) => <I18nProvider><ToolActivityProvider active={active}><ReceiptLogsPanel receipt={receipt} /></ToolActivityProvider></I18nProvider>;
it("decodes an explicitly selected log and preserves exact values and indexed hashes", async () => {
  decodeReceiptLog.mockResolvedValueOnce({ decode: { status: "decoded", decoded: { signature: "Paid(uint256)", parameters: [{ name: "amount", type: "uint256", value: "9007199254740993", indexed: false, hashed: false }] } } });
  render(tree({ logs: [log] }));
  expect(screen.getByText(log.address)).toBeInTheDocument(); expect(screen.getByText(log.topics[0])).toBeInTheDocument();
  fireEvent.change(screen.getByLabelText("事件定义（保留 indexed）"), { target: { value: "Paid(uint256 amount)" } });
  fireEvent.click(screen.getByRole("button", { name: "解码此日志" }));
  expect(await screen.findByText("9007199254740993")).toBeInTheDocument();
  expect(decodeReceiptLog).toHaveBeenCalledExactlyOnceWith("Paid(uint256 amount)", log);
});
it("discards decoder replies after hiding and tolerates malformed raw evidence", async () => {
  let resolve; decodeReceiptLog.mockReturnValueOnce(new Promise(done => { resolve = done; }));
  const receipt = { logs: [log, null, { topics: [null], address: {} }] };
  const view = render(tree(receipt));
  fireEvent.change(screen.getAllByLabelText("事件定义（保留 indexed）")[0], { target: { value: "Paid(uint256 amount)" } });
  fireEvent.click(screen.getAllByRole("button", { name: "解码此日志" })[0]);
  view.rerender(tree(receipt, false));
  await act(async () => resolve({ decode: { status: "error", error: { message: "stale" } } }));
  expect(screen.queryByText("stale")).toBeNull();
});
it("drops a decoded value when a different receipt replaces the raw log", async () => {
  decodeReceiptLog.mockResolvedValueOnce({ decode: { status: "decoded", decoded: { signature: "Paid(uint256)", parameters: [{ name: "amount", type: "uint256", value: "42" }] } } });
  const view = render(tree({ transaction_hash: "first", logs: [log] }));
  fireEvent.change(screen.getByLabelText("事件定义（保留 indexed）"), { target: { value: "Paid(uint256 amount)" } });
  fireEvent.click(screen.getByRole("button", { name: "解码此日志" }));
  expect(await screen.findByText("42")).toBeInTheDocument();
  view.rerender(tree({ transaction_hash: "second", logs: [{ ...log, data: "0x" }] }));
  expect(screen.queryByText("42")).not.toBeInTheDocument();
});
