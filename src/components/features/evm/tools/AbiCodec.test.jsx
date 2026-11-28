import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, expect, it, vi } from "vitest";

import fixture from "../../../../../fixtures/ipc/evm-codec.json";
import { I18nProvider } from "../../../../lib/i18n.jsx";
import { decodeEvmAbi, describeEvmCodecSignature, encodeEvmAbi } from "../../../../native/client.js";
import AbiCodec from "./AbiCodec.jsx";
import { ToolNavigationContext } from "../../../../state/ToolNavigationContext.jsx";

vi.mock("../../../../native/client.js", () => ({ decodeEvmAbi: vi.fn(), describeEvmCodecSignature: vi.fn(), encodeEvmAbi: vi.fn() }));
vi.mock("antd", () => {
  const Input = (props) => { const attributes = { ...props }; delete attributes.autoSize; return <input {...attributes} />; };
  function TextArea(props) { const attributes = { ...props }; delete attributes.autoSize; return <textarea {...attributes} />; }
  Input.TextArea = TextArea;
  const Button = ({ children, onClick, disabled, loading, icon, "aria-label": label }) => <button aria-label={label} disabled={disabled || loading} onClick={onClick}>{icon}{children}</button>;
  return {
    Input, Button,
    Select: ({ options, value, onChange, "aria-label": label }) => <select aria-label={label} value={value} onChange={(event) => onChange(event.target.value)}>{options.map((option) => <option key={option.value} value={option.value}>{option.label}</option>)}</select>,
    Segmented: ({ options, value, onChange, "aria-label": label }) => <div role="group" aria-label={label}>{options.map((option) => <button key={option.value} aria-pressed={value === option.value} onClick={() => onChange(option.value)}>{option.label}</button>)}</div>,
    Alert: ({ title, description }) => <div role="alert">{title}{description}</div>,
    message: { success: vi.fn(), error: vi.fn() },
  };
});

const result = {
  schema: fixture.schema, data: fixture.data, canonical_data: fixture.data,
  parameters: fixture.args.map((value, index) => ({ name: "", type: fixture.schema.inputs[index].type, value, input: value })),
};
const change = (label, value) => fireEvent.change(screen.getByLabelText(label), { target: { value } });
const click = (label) => fireEvent.click(screen.getByRole("button", { name: label }));
function mount() { return render(<I18nProvider><AbiCodec /></I18nProvider>); }
async function apply() {
  change("函数签名 / 解析格式", fixture.signature);
  click("应用签名，生成参数行");
  await screen.findByLabelText("参数 1 值");
}
beforeEach(() => {
  vi.clearAllMocks();
  window.localStorage.setItem("chainkit-locale", "zh");
  describeEvmCodecSignature.mockResolvedValue(fixture.schema);
  encodeEvmAbi.mockResolvedValue(result);
  decodeEvmAbi.mockResolvedValue(result);
});

it("accepts a calldata handoff as an unexecuted Decode draft and applies each token once", () => {
  const request = { id: "abi", token: 1, payload: { kind: "abi-decode", data: fixture.data } };
  const tree = active => <I18nProvider><ToolNavigationContext.Provider value={{ request, navigate: vi.fn() }}><AbiCodec active={active} /></ToolNavigationContext.Provider></I18nProvider>;
  const view = render(tree(true));
  expect(screen.getByLabelText("十六进制 data")).toHaveValue(fixture.data);
  expect(screen.getByLabelText("函数签名 / 解析格式")).toHaveValue("");
  expect(decodeEvmAbi).not.toHaveBeenCalled();
  change("函数签名 / 解析格式", "transfer(address,uint256)");
  view.rerender(tree(false)); view.rerender(tree(true));
  expect(screen.getByLabelText("函数签名 / 解析格式")).toHaveValue("transfer(address,uint256)");
});

it("generates parameter rows and completes Encode -> Decode -> editable Encode", async () => {
  mount(); await apply();
  change("参数 1 值", fixture.args[0]); change("参数 2 值", fixture.args[1]);
  click("生成编码");
  expect(await screen.findByLabelText("十六进制 data")).toHaveValue(fixture.data);
  expect(encodeEvmAbi).toHaveBeenCalledWith(fixture.signature, "calldata", fixture.args);
  click("送入 Decode");
  expect(screen.getByLabelText("十六进制 data")).toHaveValue(fixture.data);
  expect(screen.getByLabelText("函数签名 / 解析格式")).toHaveValue(fixture.signature);
  click("解析数据"); await screen.findByRole("button", { name: "送入 Encode 修改" });
  expect(decodeEvmAbi).toHaveBeenCalledWith(fixture.signature, "calldata", fixture.data);
  click("送入 Encode 修改");
  expect(screen.getByLabelText("参数 2 值")).toHaveValue("1000");
  change("参数 2 值", "9007199254740993"); click("生成编码");
  await waitFor(() => expect(encodeEvmAbi).toHaveBeenLastCalledWith(fixture.signature, "calldata", [fixture.args[0], "9007199254740993"]));
});

it("custom rows preserve their values through reordering and deletion", async () => {
  mount(); click("自定义参数行");
  change("数据格式", "parameters");
  click("添加参数"); change("参数 1 值", "9007199254740993");
  click("添加参数"); change("参数 2 类型", "bool"); change("参数 2 值", "true");
  click("上移参数 2");
  expect(screen.getByLabelText("参数 1 值")).toHaveValue("true");
  click("生成编码");
  await waitFor(() => expect(encodeEvmAbi).toHaveBeenLastCalledWith("f(bool,uint256)", "parameters", ["true", "9007199254740993"]));
  click("删除参数 1");
  expect(screen.queryByLabelText("十六进制 data")).toBeNull();
  expect(screen.getByLabelText("参数 1 值")).toHaveValue("9007199254740993");
  click("生成编码");
  await waitFor(() => expect(encodeEvmAbi).toHaveBeenLastCalledWith("f(uint256)", "parameters", ["9007199254740993"]));
});

it("keeps parameter errors visible and invalidates them when a value changes", async () => {
  mount(); await apply();
  encodeEvmAbi.mockRejectedValueOnce(Object.assign(new Error("invalid amount"), { detail: { field: "args", parameter_index: 1 } }));
  change("参数 1 值", fixture.args[0]); change("参数 2 值", "bad"); click("生成编码");
  await screen.findByRole("alert");
  expect(screen.getByLabelText("参数 2 值")).toHaveAttribute("aria-invalid", "true");
  expect(screen.getByLabelText("参数 1 值")).toHaveAttribute("aria-invalid", "false");
  change("参数 2 值", "1000");
  expect(screen.queryByRole("alert")).toBeNull();
});

it("discards obsolete signature and decode replies after editing the draft", async () => {
  let finishSignature;
  describeEvmCodecSignature.mockImplementationOnce(() => new Promise((resolve) => { finishSignature = resolve; }));
  mount(); change("函数签名 / 解析格式", fixture.signature); click("应用签名，生成参数行");
  change("函数签名 / 解析格式", "ping()");
  await act(async () => finishSignature(fixture.schema));
  expect(screen.queryByLabelText("参数 1 值")).toBeNull();
  let finishDecode;
  decodeEvmAbi.mockImplementationOnce(() => new Promise((resolve) => { finishDecode = resolve; }));
  click("Decode"); change("函数签名 / 解析格式", fixture.signature); change("十六进制 data", fixture.data); click("解析数据");
  change("十六进制 data", "0xdeadbeef");
  await act(async () => finishDecode(result));
  expect(screen.queryByRole("button", { name: "送入 Encode 修改" })).toBeNull();
  expect(screen.getByLabelText("十六进制 data")).toHaveValue("0xdeadbeef");
});

it("uses output mode for return values and keeps an empty parameter list valid", async () => {
  mount(); change("数据格式", "output"); change("函数签名 / 解析格式", "balanceOf(address)(uint256)");
  describeEvmCodecSignature.mockResolvedValueOnce({ ...fixture.schema, mode: "output", name: "balanceOf", signature: "balanceOf(address)(uint256)", inputs: [{name:"",type:"address"}], outputs: [{name:"",type:"uint256"}] });
  click("应用签名，生成参数行"); await screen.findByLabelText("参数 1 值");
  expect(screen.queryByLabelText("参数 2 值")).toBeNull();
  change("参数 1 值", "42"); click("生成编码");
  await waitFor(() => expect(encodeEvmAbi).toHaveBeenLastCalledWith("balanceOf(address)(uint256)", "output", ["42"]));
  change("函数签名 / 解析格式", "ping()");
  describeEvmCodecSignature.mockResolvedValueOnce({ ...fixture.schema, inputs: [], outputs: [] });
  click("应用签名，生成参数行");
  await waitFor(() => expect(screen.getByRole("button", {name:"生成编码"})).toBeEnabled());
});

it("keeps the editable signature and rejects a late parse when the tool is hidden", async () => {
  let finish; describeEvmCodecSignature.mockImplementationOnce(() => new Promise(resolve => { finish = resolve; }));
  const tree = active => <I18nProvider><AbiCodec active={active} /></I18nProvider>;
  const view = render(tree(true));
  change("函数签名 / 解析格式", fixture.signature); click("应用签名，生成参数行");
  view.rerender(tree(false));
  await act(async () => finish(fixture.schema));
  view.rerender(tree(true));
  expect(screen.getByLabelText("函数签名 / 解析格式")).toHaveValue(fixture.signature);
  expect(screen.queryByLabelText("参数 1 值")).toBeNull();
  expect(screen.getByRole("button", { name: "应用签名，生成参数行" })).not.toBeDisabled();
  expect(describeEvmCodecSignature).toHaveBeenCalledTimes(1);
  expect(encodeEvmAbi).not.toHaveBeenCalled();
});
