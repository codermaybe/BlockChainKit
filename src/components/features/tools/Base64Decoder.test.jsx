import { act, fireEvent, render, screen } from "@testing-library/react";
import { beforeEach, expect, it, vi } from "vitest";
import { I18nProvider } from "../../../lib/i18n.jsx";
import { decodeBase64 } from "../../../native/base64.js";
import Base64Decoder from "./Base64Decoder.jsx";

vi.mock("../../../native/base64.js", () => ({ decodeBase64: vi.fn() }));
vi.mock("antd", () => {
  const Input = () => null;
  Input.TextArea = function TextArea(props) { return <textarea {...props} />; };
  return {
    Input,
    Button: ({ children, onClick, loading }) => <button onClick={onClick} disabled={loading}>{children}</button>,
    Alert: ({ title, id }) => <div role="alert" id={id}>{title}</div>,
  };
});
const textResult = { byte_length: 5, hex: "0x48656c6c6f", content: { kind: "utf8", text: "Hello" } };
const edit = (value) => fireEvent.change(screen.getByLabelText("Base64 输入"), { target: { value } });
const run = () => fireEvent.click(screen.getByRole("button", { name: "解码" }));
function mount() { return render(<I18nProvider><Base64Decoder /></I18nProvider>); }
beforeEach(() => { vi.clearAllMocks(); localStorage.setItem("chainkit-locale", "zh"); decodeBase64.mockResolvedValue(textResult); });

it("presents text and exact bytes with the shared copy controls", async () => {
  const copy = vi.fn().mockResolvedValue(); Object.defineProperty(navigator, "clipboard", { configurable: true, value: { writeText: copy } });
  mount(); edit("SGVsbG8="); run();
  expect(await screen.findByLabelText("UTF-8 文本")).toHaveValue("Hello");
  fireEvent.click(screen.getByText("十六进制字节", { selector: "summary" }));
  expect(await screen.findByLabelText("十六进制字节")).toHaveValue(textResult.hex);
  fireEvent.click(screen.getByRole("button", { name: "复制文本" }));
  await screen.findByRole("button", { name: "已复制" });
  expect(copy).toHaveBeenCalledWith("Hello");
});

it("shows binary bytes without claiming UTF-8 text and clears old results on edit", async () => {
  decodeBase64.mockResolvedValue({ byte_length: 2, hex: "0xff00", content: { kind: "binary" } });
  mount(); edit("/wA="); run();
  expect(await screen.findByLabelText("十六进制字节")).toHaveValue("0xff00");
  expect(screen.queryByLabelText("UTF-8 文本")).toBeNull();
  edit("SGVsbG8=");
  expect(screen.queryByLabelText("十六进制字节")).toBeNull();
});

it("keeps field failures visible and ignores obsolete results after edit", async () => {
  decodeBase64.mockRejectedValueOnce(Object.assign(new Error("Invalid Base64"), { detail: { reason: "invalid_base64" } }));
  mount(); edit("bad"); run();
  expect(await screen.findByRole("alert")).toHaveTextContent("Base64 格式无效");
  expect(screen.getByLabelText("Base64 输入")).toHaveAttribute("aria-invalid", "true");
  let finish; decodeBase64.mockImplementationOnce(() => new Promise((resolve) => { finish = resolve; }));
  edit("SGVsbG8="); run(); edit("Zg==");
  await act(async () => finish(textResult));
  expect(screen.queryByLabelText("UTF-8 文本")).toBeNull();
  expect(screen.queryByRole("alert")).toBeNull();
});

it("accepts empty decoded text and uses Ctrl+Enter without intercepting composition", async () => {
  decodeBase64.mockResolvedValue({ byte_length: 0, hex: "0x", content: { kind: "utf8", text: "" } });
  mount();
  fireEvent.keyDown(screen.getByLabelText("Base64 输入"), { key: "Enter", ctrlKey: true, isComposing: true });
  expect(decodeBase64).not.toHaveBeenCalled();
  fireEvent.keyDown(screen.getByLabelText("Base64 输入"), { key: "Enter", ctrlKey: true });
  expect(await screen.findByLabelText("UTF-8 文本")).toHaveValue("");
  expect(screen.getByRole("button", { name: "复制文本" })).toBeDisabled();
  expect(decodeBase64).toHaveBeenCalledWith("");
});

it("keeps drafts and completed results, but rejects a decode reply received while hidden", async () => {
  const tree = active => <I18nProvider><Base64Decoder active={active} /></I18nProvider>;
  const view = render(tree(true)); edit("SGVsbG8="); run();
  await screen.findByLabelText("UTF-8 文本");
  view.rerender(tree(false)); view.rerender(tree(true));
  expect(screen.getByLabelText("UTF-8 文本")).toHaveValue("Hello");
  expect(screen.getByLabelText("Base64 输入")).toHaveValue("SGVsbG8=");
  expect(decodeBase64).toHaveBeenCalledTimes(1);
  let finish; decodeBase64.mockImplementationOnce(() => new Promise(resolve => { finish = resolve; }));
  edit("Zg=="); run(); view.rerender(tree(false));
  await act(async () => finish(textResult));
  view.rerender(tree(true));
  expect(screen.queryByLabelText("UTF-8 文本")).toBeNull();
  expect(screen.getByLabelText("Base64 输入")).toHaveValue("Zg==");
  expect(screen.getByRole("button", { name: "解码" })).not.toBeDisabled();
  expect(decodeBase64).toHaveBeenCalledTimes(2);
});
