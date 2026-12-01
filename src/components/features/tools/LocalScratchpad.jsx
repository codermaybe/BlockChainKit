import { useEffect, useRef, useState } from "react";
import { Alert, Button, Input, Select } from "antd";
import { useI18n } from "../../../lib/i18n.jsx";
import { useToolActive } from "../../../state/ToolLifecycleContext.jsx";
import { runScratchpad } from "../../../native/scratchpad.js";
import { CopyButton, Field, FormPanel, FormSection, ResultPanel, TechDetails, StateTag, ToolLayout } from "../../kit/workspace.jsx";

const MODES = {
  hash: [["function", "函数签名", "Function signature"], ["event", "事件签名 / Topic0", "Event signature / Topic0"], ["utf8", "UTF-8 文本", "UTF-8 text"], ["hex", "0x Hex 字节", "0x Hex bytes"]],
  convert: [["hex", "0x Hex 字节", "0x Hex bytes"], ["utf8", "UTF-8 文本", "UTF-8 text"], ["bytes32", "Bytes32", "Bytes32"], ["decimal", "十进制 uint256", "Decimal uint256"], ["base64", "Base64", "Base64"]],
  timestamp: [["seconds", "Unix 秒", "Unix seconds"], ["milliseconds", "Unix 毫秒", "Unix milliseconds"], ["utc", "UTC 日期", "UTC date"]],
};
const LABELS = {
  keccak256: ["Keccak256 / Topic0", "Keccak256 / Topic0"], selector: ["前 4 字节 / Selector", "First 4 bytes / Selector"], signature: ["规范签名", "Canonical signature"], bytes: ["字节数", "Bytes"],
  hex: ["Hex", "Hex"], base64: ["Base64 编码", "Base64 encoded"], utf8: ["UTF-8（原始文本）", "UTF-8 (raw text)"], decimal: ["十进制（大端无符号）", "Decimal (unsigned big endian)"],
  bytes32_left: ["Bytes32 左补零（整数 / 地址）", "Bytes32, left padded (integer / address)"], bytes32_right: ["Bytes32 右补零（固定字节 / 文本）", "Bytes32, right padded (fixed bytes / text)"], bytes32_text: ["Bytes32 文本（去除末尾零）", "Bytes32 text (trailing zero bytes removed)"],
  checksum: ["EIP-55 校验和地址", "EIP-55 checksum address"], lowercase: ["小写地址", "Lowercase address"], checksum_status: ["输入校验状态", "Input checksum status"], seconds: ["Unix 秒（向下取整）", "Unix seconds (floor)"], milliseconds: ["Unix 毫秒", "Unix milliseconds"], utc: ["UTC", "UTC"],
};
export default function LocalScratchpad({ kind = "hash", active: requestedActive = true }) {
  const active = useToolActive(requestedActive);
  const { locale } = useI18n(); const zh = locale === "zh";
  const [encoding, setEncoding] = useState(MODES[kind]?.[0]?.[0]);
  const [input, setInput] = useState(""); const [result, setResult] = useState(null);
  const [error, setError] = useState(""); const [busy, setBusy] = useState(false);
  const generation = useRef({ value: 0 }); const pending = useRef(false);
  useEffect(() => { const counter = generation.current; pending.current = false; setBusy(false); return () => { counter.value++; }; }, [active]);
  function invalidate() { generation.current.value++; pending.current = false; setBusy(false); setResult(null); setError(""); }
  async function run() {
    if (!active || pending.current) return;
    const ticket = ++generation.current.value; pending.current = true; setBusy(true); setError(""); setResult(null);
    try { const next = await runScratchpad({ kind, input, ...(kind !== "checksum" ? { encoding } : {}) }); if (ticket === generation.current.value) setResult(next); }
    catch (cause) { if (ticket === generation.current.value) setError(cause.message); }
    finally { if (ticket === generation.current.value) { pending.current = false; setBusy(false); } }
  }
  const onEnter = event => {
    if (event.key !== "Enter" || event.shiftKey || event.nativeEvent?.isComposing || event.keyCode === 229) return;
    event.preventDefault(); void run();
  };
  const placeholder = kind === "hash" ? (encoding === "event" ? "Transfer(address indexed from,address indexed to,uint256 value)" : encoding === "function" ? "transfer(address,uint256)" : "0x1234") : kind === "timestamp" ? (encoding === "utc" ? "2026-11-29T00:00:00Z" : "0") : kind === "checksum" ? "0x…" : "0x48656c6c6f";
  return <ToolLayout form={<FormPanel footer={<>
    {error && <Alert type="error" showIcon title={error} />}
    <Button type="primary" block disabled={!active} loading={busy} onClick={run}>{zh ? "计算" : "Calculate"}</Button>
  </>}><FormSection>
    {MODES[kind] && <Field label={zh ? "输入格式" : "Input format"}><Select aria-label={zh ? "输入格式" : "Input format"} value={encoding} options={MODES[kind].map(([value, cn, en]) => ({ value, label: zh ? cn : en }))} onChange={next => { invalidate(); setEncoding(next); }} /></Field>}
    <Field label={zh ? "输入" : "Input"} htmlFor={`scratch-${kind}`}><Input.TextArea id={`scratch-${kind}`} value={input} onChange={event => { invalidate(); setInput(event.target.value); }} onKeyDown={onEnter} rows={5} maxLength={128 * 1024 + 2} spellCheck={false} className="!font-mono !text-xs" placeholder={placeholder} /></Field>
    {(kind === "timestamp" || kind === "convert") && <TechDetails summary={zh ? "输入格式说明" : "Input format details"}>{() => <p className="m-0 text-xs text-muted-foreground">{kind === "timestamp" ? (zh ? "UTC 输入：YYYY-MM-DDTHH:mm:ssZ。" : "UTC input: YYYY-MM-DDTHH:mm:ssZ.") : (zh ? "Bytes32 左补零用于整数，右补零用于文本；输入最多 32 字节。" : "Bytes32 integers are left padded; text is right padded. Maximum input: 32 bytes.")}</p>}</TechDetails>}
  </FormSection></FormPanel>}
    result={<ResultPanel title={zh ? "计算结果" : "Result"} empty={!result} emptyText={zh ? "Enter 计算，Shift+Enter 换行。" : "Enter to calculate; Shift+Enter for a new line."}>
      {result && <div className="flex flex-col gap-4">{result.fields.map(({ name, value }) => <Field key={name} label={LABELS[name]?.[zh ? 0 : 1] || name} extra={<CopyButton value={value} />}>
        {name === "checksum_status" ? <StateTag tone={value === "invalid" ? "danger" : value === "valid" ? "success" : "warning"}>{({ valid: zh ? "有效" : "Valid", invalid: zh ? "混合大小写校验失败" : "Invalid mixed-case checksum", not_checksummed: zh ? "未带校验和" : "Not checksummed" })[value]}</StateTag>
          : <Input.TextArea readOnly value={value} autoSize={{ minRows: 1, maxRows: 8 }} className="!font-mono !text-xs" aria-label={LABELS[name]?.[zh ? 0 : 1] || name} />}
      </Field>)}</div>}
    </ResultPanel>} />;
}
