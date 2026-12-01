import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, expect, it, vi } from "vitest";

import fixture from "../../../../../fixtures/ipc/evm-codec.json";
import { I18nProvider } from "../../../../lib/i18n.jsx";
import { decodeEvmAbi, describeEvmAbi, describeEvmCodecSignature, encodeEvmAbi } from "../../../../native/client.js";
import { ERC20_MIN_ABI } from "../../../../config/abis.js";
import AbiCodec from "./AbiCodec.jsx";
import { ToolNavigationContext } from "../../../../state/ToolNavigationContext.jsx";

vi.mock("../../../../native/client.js", () => ({ decodeEvmAbi: vi.fn(), describeEvmAbi: vi.fn(), describeEvmCodecSignature: vi.fn(), encodeEvmAbi: vi.fn() }));
vi.mock("../../../../native/abiDirectory.js", () => ({ readAbiFile: vi.fn(), readDirectoryAbi: vi.fn(), readDirectoryDeployment: vi.fn(), scanAbiDirectory: vi.fn(), startAbiWatch: vi.fn(async () => ({ watch_id: "test-watch" })), stopAbiWatch: vi.fn(async () => {}), listenAbiDirectoryChanges: async () => () => {} }));
vi.mock("../../../../native/fileDialog.js", () => ({ chooseAbiDirectory: vi.fn(), chooseAbiFile: vi.fn() }));
vi.mock("antd", async () => {
  const { useState } = await import("react");
  const Input = (props) => { const attributes = { ...props }; delete attributes.autoSize; return <input {...attributes} />; };
  function TextArea(props) { const attributes = { ...props }; delete attributes.autoSize; return <textarea {...attributes} />; }
  Input.TextArea = TextArea;
  const Button = ({ children, onClick, disabled, loading, icon, "aria-label": label }) => <button aria-label={label} disabled={disabled || loading} onClick={onClick}>{icon}{children}</button>;
  function Select({ options, value, onChange, disabled, showSearch, "aria-label": label }) {
    const [search, setSearch] = useState("");
    const matching = showSearch ? options.filter(option => option[showSearch.optionFilterProp].toLowerCase().includes(search.toLowerCase())) : options;
    return <>
      {showSearch && <input aria-label={`${label} search`} value={search} onChange={event => setSearch(event.target.value)} />}
      <select aria-label={label} value={value || ""} disabled={disabled} onChange={event => onChange(event.target.value)}><option value="">Choose</option>{matching.map(option => <option key={option.value} value={option.value}>{option.label}</option>)}</select>
    </>;
  }
  return {
    Input, Button, Select,
    Segmented: ({ options, value, onChange, "aria-label": label }) => <div role="group" aria-label={label}>{options.map((option) => <button key={option.value} aria-pressed={value === option.value} onClick={() => onChange(option.value)}>{option.label}</button>)}</div>,
    Alert: ({ title, description }) => <div role="alert">{title}{description}</div>,
    message: { success: vi.fn(), error: vi.fn() },
  };
});

const result = {
  schema: fixture.schema, data: fixture.data, canonical_data: fixture.data,
  parameters: fixture.args.map((value, index) => ({ name: "", type: fixture.schema.inputs[index].type, value, input: value })),
};
const transfer = { name: "transfer", signature: fixture.signature, selector: "0xa9059cbb", inputs: [{ name: "to", type: "address" }, { name: "amount", type: "uint256" }], outputs: [{ name: "", type: "bool" }] };
const balance = { name: "balanceOf", signature: "balanceOf(address)", selector: "0x70a08231", inputs: [{ name: "owner", type: "address" }], outputs: [{ name: "", type: "uint256" }] };
const transferSchema = { ...transfer, signature: "transfer(address,uint256)(bool)", mode: "calldata" };
const balanceOutput = { ...balance, signature: "balanceOf(address)(uint256)", mode: "output" };
const transferDefinition = "transfer(address to,uint256 amount)(bool)";
const balanceDefinition = "balanceOf(address owner)(uint256)";
function deferred() { let resolve; const promise = new Promise(finish => { resolve = finish; }); return { promise, resolve }; }
const change = (label, value) => fireEvent.change(screen.getByLabelText(label), { target: { value } });
const click = (label) => fireEvent.click(screen.getByRole("button", { name: label }));
function mount() { return render(<I18nProvider><AbiCodec /></I18nProvider>); }
async function apply() {
  click("高级：签名 / 参数");
  change("函数签名 / 解析格式", fixture.signature);
  click("应用签名，生成参数行");
  await screen.findByLabelText("参数 1 值");
}
beforeEach(() => {
  vi.resetAllMocks();
  window.localStorage.setItem("chainkit-locale", "zh");
  describeEvmCodecSignature.mockResolvedValue(fixture.schema);
  describeEvmAbi.mockResolvedValue({ functions: [transfer, balance], events: [] });
  encodeEvmAbi.mockResolvedValue(result);
  decodeEvmAbi.mockResolvedValue(result);
});

it("accepts a calldata handoff as an unexecuted Decode draft and applies each token once", () => {
  const request = { id: "abi", token: 1, payload: { kind: "abi-decode", data: fixture.data } };
  const tree = active => <I18nProvider><ToolNavigationContext.Provider value={{ request, navigate: vi.fn() }}><AbiCodec active={active} /></ToolNavigationContext.Provider></I18nProvider>;
  const view = render(tree(true));
  expect(screen.getByLabelText("十六进制 data")).toHaveValue(fixture.data);
  expect(screen.getByLabelText("函数")).toBeDisabled();
  expect(screen.queryByLabelText("函数签名 / 解析格式")).toBeNull();
  click("高级：签名 / 参数");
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
  mount(); click("高级：签名 / 参数"); click("自定义参数行");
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
  mount(); click("高级：签名 / 参数"); change("函数签名 / 解析格式", fixture.signature); click("应用签名，生成参数行");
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
  mount(); click("高级：签名 / 参数"); change("数据格式", "output"); change("函数签名 / 解析格式", "balanceOf(address)(uint256)");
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
  click("高级：签名 / 参数");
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

it("selects ERC20 transfer by selector and generates named rows without executing", async () => {
  describeEvmCodecSignature.mockResolvedValue(transferSchema);
  encodeEvmAbi.mockResolvedValue({ ...result, schema: transferSchema });
  mount();
  expect(screen.queryByLabelText("函数签名 / 解析格式")).toBeNull();
  change("合约类型", "erc20");
  await waitFor(() => expect(screen.getByLabelText("函数")).toBeEnabled());
  expect(describeEvmAbi).toHaveBeenCalledWith(JSON.stringify(ERC20_MIN_ABI));
  change("函数 search", "a9059cbb");
  expect(screen.getByRole("option", { name: "transfer(address,uint256) · 0xa9059cbb" })).toBeVisible();
  expect(screen.queryByRole("option", { name: /balanceOf/ })).toBeNull();
  change("函数", transfer.signature);
  await screen.findByLabelText("参数 2 值");
  expect(screen.getByText("to · address")).toBeVisible();
  expect(screen.getByText("amount · uint256")).toBeVisible();
  expect(describeEvmCodecSignature).toHaveBeenCalledWith(transferDefinition, "calldata");
  expect(encodeEvmAbi).not.toHaveBeenCalled();
  expect(decodeEvmAbi).not.toHaveBeenCalled();
  change("参数 1 值", fixture.args[0]); change("参数 2 值", "9007199254740993"); click("生成编码");
  await screen.findByLabelText("十六进制 data");
  expect(encodeEvmAbi).toHaveBeenCalledWith(transferDefinition, "calldata", [fixture.args[0], "9007199254740993"]);
  click("单文件");
  expect(screen.queryByLabelText("十六进制 data")).toBeNull();
  expect(screen.queryByLabelText("参数 1 值")).toBeNull();
  expect(screen.getByRole("button", { name: "生成编码" })).toBeDisabled();
});

it("uses function outputs for encoding and decoding return data", async () => {
  describeEvmCodecSignature.mockResolvedValue(balanceOutput);
  mount(); change("合约类型", "erc20"); change("数据格式", "output");
  await waitFor(() => expect(screen.getByLabelText("函数")).toBeEnabled());
  change("函数", balance.signature);
  await screen.findByLabelText("参数 1 值");
  expect(screen.queryByLabelText("参数 2 值")).toBeNull();
  expect(screen.getByText("参数 1 · uint256")).toBeVisible();
  expect(screen.queryByText("owner · address")).toBeNull();
  change("参数 1 值", "42"); click("生成编码");
  await waitFor(() => expect(encodeEvmAbi).toHaveBeenCalledWith(balanceDefinition, "output", ["42"]));
  click("Decode"); change("数据格式", "output");
  change("十六进制 data", "0x002a");
  await waitFor(() => expect(screen.getByRole("button", { name: "解析数据" })).toBeEnabled());
  expect(decodeEvmAbi).not.toHaveBeenCalled();
  click("解析数据");
  await waitFor(() => expect(decodeEvmAbi).toHaveBeenCalledWith(balanceDefinition, "output", "0x002a"));
});

it("decodes a calldata handoff using a preset function without a handwritten signature", async () => {
  describeEvmCodecSignature.mockResolvedValue(transferSchema);
  const request = { id: "abi", token: "preset-handoff", payload: { kind: "abi-decode", data: fixture.data } };
  render(<I18nProvider><ToolNavigationContext.Provider value={{ request, navigate: vi.fn() }}><AbiCodec /></ToolNavigationContext.Provider></I18nProvider>);
  change("合约类型", "erc20");
  await waitFor(() => expect(screen.getByLabelText("函数")).toBeEnabled());
  change("函数", transfer.signature);
  await waitFor(() => expect(screen.getByRole("button", { name: "解析数据" })).toBeEnabled());
  expect(screen.getByLabelText("十六进制 data")).toHaveValue(fixture.data);
  expect(decodeEvmAbi).not.toHaveBeenCalled();
  click("解析数据");
  await waitFor(() => expect(decodeEvmAbi).toHaveBeenCalledWith(transferDefinition, "calldata", fixture.data));
});

it("keeps overloaded functions distinct and ignores a late selection parse", async () => {
  const short = { name: "safeTransferFrom", signature: "safeTransferFrom(address,address,uint256)", selector: "0x42842e0e", inputs: [{ name: "from", type: "address" }, { name: "to", type: "address" }, { name: "tokenId", type: "uint256" }], outputs: [] };
  const long = { ...short, signature: "safeTransferFrom(address,address,uint256,bytes)", selector: "0xb88d4fde", inputs: [...short.inputs, { name: "data", type: "bytes" }] };
  const first = deferred();
  describeEvmAbi.mockResolvedValue({ functions: [short, long], events: [] });
  describeEvmCodecSignature.mockReturnValueOnce(first.promise).mockResolvedValue({ ...long, mode: "calldata" });
  mount(); change("合约类型", "erc721");
  await waitFor(() => expect(screen.getByLabelText("函数")).toBeEnabled());
  expect(screen.getByRole("option", { name: `${short.signature} · ${short.selector}` })).toBeVisible();
  expect(screen.getByRole("option", { name: `${long.signature} · ${long.selector}` })).toBeVisible();
  change("函数", short.signature);
  await waitFor(() => expect(describeEvmCodecSignature).toHaveBeenCalledTimes(1));
  change("函数", long.signature);
  await screen.findByLabelText("参数 4 值");
  await act(async () => first.resolve({ ...short, mode: "calldata" }));
  expect(screen.getByLabelText("函数")).toHaveValue(long.signature);
  expect(screen.getByLabelText("参数 4 值")).toHaveValue("");
  expect(encodeEvmAbi).not.toHaveBeenCalled();
});

it("rejects stale ABI descriptions and function parses after the source changes", async () => {
  const oldAbi = deferred();
  describeEvmAbi.mockReturnValueOnce(oldAbi.promise);
  mount(); change("ABI", '["function old()"]');
  await waitFor(() => expect(describeEvmAbi).toHaveBeenCalledTimes(1));
  change("合约类型", "erc20");
  await waitFor(() => expect(screen.getByLabelText("函数")).toBeEnabled());
  await act(async () => oldAbi.resolve({ functions: [{ name: "old", signature: "old()", selector: "0x00000000", inputs: [], outputs: [] }], events: [] }));
  expect(screen.queryByRole("option", { name: /old\(\)/ })).toBeNull();
  const oldFunction = deferred();
  describeEvmCodecSignature.mockReturnValueOnce(oldFunction.promise);
  change("函数", transfer.signature);
  await waitFor(() => expect(describeEvmCodecSignature).toHaveBeenCalledTimes(1));
  click("高级：签名 / 参数");
  await act(async () => oldFunction.resolve(transferSchema));
  expect(screen.queryByLabelText("参数 1 值")).toBeNull();
  expect(screen.getByRole("button", { name: "生成编码" })).toBeDisabled();
});

it("keeps a selected function but rejects its late parse while hidden", async () => {
  const first = deferred(); const reopened = deferred();
  describeEvmCodecSignature.mockReturnValueOnce(first.promise).mockReturnValueOnce(reopened.promise);
  const tree = active => <I18nProvider><AbiCodec active={active} /></I18nProvider>;
  const view = render(tree(true)); change("合约类型", "erc20");
  await waitFor(() => expect(screen.getByLabelText("函数")).toBeEnabled());
  change("函数", transfer.signature);
  await waitFor(() => expect(describeEvmCodecSignature).toHaveBeenCalledTimes(1));
  view.rerender(tree(false));
  await act(async () => first.resolve(transferSchema));
  view.rerender(tree(true));
  expect(screen.getByLabelText("函数")).toHaveValue(transfer.signature);
  expect(screen.queryByLabelText("参数 1 值")).toBeNull();
  await waitFor(() => expect(describeEvmCodecSignature).toHaveBeenCalledTimes(2));
  await act(async () => reopened.resolve(transferSchema));
  expect(screen.getByLabelText("参数 1 值")).toHaveValue("");
  expect(encodeEvmAbi).not.toHaveBeenCalled();
  expect(decodeEvmAbi).not.toHaveBeenCalled();
});
