import { useEffect, useRef, useState } from "react";
import { Alert, Button, Input, Select } from "antd";
import { calculateStorageSlot } from "../../native/scratchpad.js";
import { useToolActive } from "../../state/ToolLifecycleContext.jsx";
import { useI18n } from "../../lib/i18n.jsx";
import { AdvancedOptions, DataList, Field, Hint, Mono, TechDetails } from "../kit/workspace.jsx";

export default function StorageSlotCalculator({ active: requestedActive = true, contextKey = "", disabled = false, canQuery = false, onApply }) {
  const active = useToolActive(requestedActive);
  const { locale } = useI18n(); const zh = locale === "zh";
  const [kind, setKind] = useState("mapping"), [base, setBase] = useState("0"), [keys, setKeys] = useState([{ kind: "address", value: "" }]);
  const [index, setIndex] = useState("0"), [layout, setLayout] = useState("packed"), [bits, setBits] = useState("256"), [words, setWords] = useState("1"), [wordOffset, setWordOffset] = useState("0");
  const [namespace, setNamespace] = useState("");
  const [result, setResult] = useState(null), [error, setError] = useState(""), [busy, setBusy] = useState(false);
  const view = useRef(null);
  useEffect(() => {
    const controller = new AbortController(); view.current = { controller, pending: false };
    if (!active) controller.abort();
    setBusy(false); setResult(null); setError("");
    return () => { controller.abort(); view.current?.controller.abort(); };
  }, [active, contextKey]);
  const edit = (setter, value) => {
    view.current?.controller.abort(); view.current = { controller: new AbortController(), pending: false };
    if (!active) view.current.controller.abort();
    setBusy(false); setResult(null); setError(""); setter(value);
  };
  const calculate = async () => {
    const current = view.current;
    if (!active || disabled || !current || current.pending || current.controller.signal.aborted) return;
    current.pending = true; setBusy(true); setResult(null); setError("");
    const request = kind === "mapping" ? { kind, slot: base, keys } : kind === "erc7201" ? { kind, namespace }
      : { kind, slot: base, index, layout: layout === "packed" ? { kind: layout, bits } : { kind: layout, words, word_offset: wordOffset } };
    try { const next = await calculateStorageSlot(request, { signal: current.controller.signal }); if (!current.controller.signal.aborted) setResult(next); }
    catch (cause) { if (!current.controller.signal.aborted) setError(cause.message); }
    finally { if (!current.controller.signal.aborted) { current.pending = false; setBusy(false); } }
  };
  const lock = !active || disabled;
  const changeKey = (position, field, value) => edit(setKeys, keys.map((key, i) => i === position ? { ...key, [field]: value } : key));
  return <AdvancedOptions title={zh ? "Storage 槽位计算器" : "Storage slot calculator"} summary="mapping / array / ERC-7201">
    <Field label={zh ? "存储结构" : "Storage structure"}><Select aria-label="Storage layout" disabled={lock} value={kind} onChange={next => edit(setKind, next)} options={[{ value: "mapping", label: "Mapping / Nested mapping" }, { value: "dynamic_array", label: zh ? "动态数组" : "Dynamic array" }, { value: "erc7201", label: "ERC-7201 namespace" }]} /></Field>
    {kind !== "erc7201" && <Field label={zh ? "声明槽位 p" : "Declared slot p"}><Input aria-label="Base slot" disabled={lock} value={base} onChange={event => edit(setBase, event.target.value)} /></Field>}
    {kind === "mapping" && <>
      {keys.map((key, position) => <div className="flex min-w-0 flex-col gap-2" key={position}>
        <Field label={`Key ${position + 1}`}><Select aria-label={`Key ${position + 1} type`} disabled={lock} value={key.kind} onChange={next => changeKey(position, "kind", next)} options={["address", "uint256", "bytes32"].map(value => ({ value, label: value }))} /><Input aria-label={`Key ${position + 1} value`} disabled={lock} value={key.value} placeholder={key.kind === "uint256" ? "0" : "0x…"} onChange={event => changeKey(position, "value", event.target.value)} /></Field>
      </div>)}
      <Button size="small" disabled={lock} onClick={() => edit(setKeys, keys.length === 1 ? [...keys, { kind: "uint256", value: "" }] : keys.slice(0, 1))}>{keys.length === 1 ? (zh ? "添加第二层 Key" : "Add nested key") : (zh ? "移除第二层 Key" : "Remove nested key")}</Button>
    </>}
    {kind === "dynamic_array" && <>
      <Field label={zh ? "元素下标" : "Element index"}><Input aria-label="Array index" disabled={lock} value={index} onChange={event => edit(setIndex, event.target.value)} /></Field>
      <Field label={zh ? "元素布局" : "Element layout"}><Select aria-label="Array element layout" disabled={lock} value={layout} onChange={next => edit(setLayout, next)} options={[{ value: "packed", label: zh ? "值类型，按位宽打包" : "Value type, packed by width" }, { value: "words", label: zh ? "每元素占多个完整槽位" : "Multiple complete words per element" }]} /></Field>
      {layout === "packed" ? <Field label={zh ? "元素位宽（8 的倍数，8–256）" : "Element bits (8–256, multiples of 8)"}><Input aria-label="Element bits" disabled={lock} value={bits} onChange={event => edit(setBits, event.target.value)} /></Field> : <>
        <Field label={zh ? "每元素槽位数" : "Words per element"}><Input aria-label="Element words" disabled={lock} value={words} onChange={event => edit(setWords, event.target.value)} /></Field>
        <Field label={zh ? "元素内槽位偏移" : "Word offset in element"}><Input aria-label="Element word offset" disabled={lock} value={wordOffset} onChange={event => edit(setWordOffset, event.target.value)} /></Field>
      </>}
      <Hint>{zh ? "uint24[] 每槽 10 个，bool[] 使用 8 位。偏移从最低有效字节算起；结构体须显式给出槽位数，不推测成员布局。此工具不读取或验证数组长度。" : "uint24[] packs 10 elements per word; bool[] uses 8 bits. Offsets start at the least-significant byte. Specify a struct's word span explicitly; array length is not read or checked."}</Hint>
    </>}
    {kind === "erc7201" && <Field label="Namespace"><Input aria-label="Namespace" disabled={lock} value={namespace} maxLength={1024} placeholder="openzeppelin.storage.ERC20" onChange={event => edit(setNamespace, event.target.value)} /></Field>}
    <Button disabled={lock} loading={busy} onClick={calculate}>{zh ? "计算槽位" : "Calculate slot"}</Button>
    {error && <Alert type="error" showIcon title={error} />}
    {result && <>
      <DataList items={[
        { key: "slot", label: "Slot", wide: true, children: <Mono copyable>{result.slot_hex}</Mono> },
        { key: "offset", label: zh ? "字节 / 位偏移" : "Byte / bit offset", children: `${result.byte_offset} / ${result.bit_offset}` },
        result.bit_width && { key: "width", label: zh ? "读取位宽" : "Bit width", children: result.bit_width },
      ]} />
      <TechDetails summary={zh ? "计算公式与中间值" : "Formula and intermediate values"}>{() => <div className="flex min-w-0 flex-col gap-3"><Mono>{result.formula}</Mono>{result.steps.map(step => <Field key={step.name} label={step.name}><Mono copyable>{step.value}</Mono></Field>)}</div>}</TechDetails>
      <div className="flex flex-wrap gap-2"><Button disabled={lock || busy} onClick={() => onApply(result.slot_hex, false)}>{zh ? "填入槽位" : "Use slot"}</Button><Button disabled={lock || busy || !canQuery} onClick={() => onApply(result.slot_hex, true)}>{zh ? "填入并查询" : "Use slot and read"}</Button></div>
      <Hint>{zh ? "查询返回完整 32 字节存储字；按上方偏移和位宽解释所选元素。" : "The read returns the complete 32-byte word. Use the offset and bit width above to interpret the element."}</Hint>
    </>}
  </AdvancedOptions>;
}
