import { Alert } from "antd";
import { useI18n } from "../../lib/i18n.jsx";
import { DataList, Hint, Mono, TechDetails } from "../kit/workspace.jsx";

const TEXT = {
  zh: { authorization: "签名可用于授权转移资产或执行合约操作。请核对完整消息后再分享。", recovery: "仅校验 EOA 密码学恢复；不代表合约 EIP-1271 验签成功、业务授权有效或防重放检查通过。", sender: "恢复地址", expected: "预期地址", match: "与预期地址一致", mismatch: "与预期地址不一致", message: "完整消息", domain: "签名域", types: "完整类型与消息 JSON", signature: "签名（65 字节，v=27/28）", compact: "紧凑签名（ERC-2098）", invalid: "签名记录无法解析", high: "输入为 high-s 签名；展示的规范签名和紧凑签名已归一化。", original: "原始消息字节", plan: "计划摘要" },
  en: { authorization: "This signature can authorize asset transfers or contract actions. Review the complete message before sharing it.", recovery: "EOA cryptographic recovery only. This does not verify EIP-1271 contracts, application authorization or replay protection.", sender: "Recovered address", expected: "Expected address", match: "Matches expected address", mismatch: "Does not match expected address", message: "Complete message", domain: "Signing domain", types: "Complete types and message JSON", signature: "Signature (65 bytes, v=27/28)", compact: "Compact signature (ERC-2098)", invalid: "Signature record could not be decoded", high: "The input has high s. Canonical and compact signatures shown here are normalized.", original: "Original message bytes", plan: "Plan digest" },
};

export function SignaturePreviewDetails({ preview }) {
  const { locale } = useI18n(); const text = TEXT[locale] || TEXT.en;
  if (!preview) return null;
  const typed = preview.intent.kind === "typed_data";
  const visible = typed ? preview.message_json : preview.intent.message;
  return <div className="flex min-w-0 flex-col gap-3">
    <DataList items={[
      { key: "digest", label: "Signing digest", wide: true, children: <Mono copyable>{preview.signing_digest}</Mono> },
      preview.message_hash && { key: "hash", label: "Keccak256(message)", wide: true, children: <Mono copyable>{preview.message_hash}</Mono> },
      preview.message_bytes != null && { key: "bytes", label: "Message bytes", children: String(preview.message_bytes) },
      preview.primary_type && { key: "primary", label: "Primary type", children: <Mono>{preview.primary_type}</Mono> },
      preview.domain_separator && { key: "domain", label: "Domain separator", wide: true, children: <Mono copyable>{preview.domain_separator}</Mono> },
      preview.struct_hash && { key: "struct", label: "Struct hash", wide: true, children: <Mono copyable>{preview.struct_hash}</Mono> },
    ]} />
    {preview.domain_json != null && <div><div className="mb-1 text-xs font-medium">{text.domain}</div><pre className="max-h-48 overflow-auto whitespace-pre-wrap break-all rounded border border-border p-3 text-xs">{preview.domain_json}</pre></div>}
    <div><div className="mb-1 text-xs font-medium">{text.message}{!typed ? ` (${preview.intent.encoding})` : ""}</div><pre aria-label={text.message} className="max-h-64 overflow-auto whitespace-pre-wrap break-all rounded border border-border p-3 text-xs">{visible === "" ? "(empty)" : visible}</pre></div>
    {preview.warnings?.map(warning => <Hint key={warning} tone="warning">{warning}</Hint>)}
    {preview.message_hex != null && <TechDetails summary={text.original}>{() => <Mono copyable>{preview.message_hex}</Mono>}</TechDetails>}
    {typed && <TechDetails summary={text.types}>{() => <pre className="whitespace-pre-wrap break-all text-xs">{preview.intent.json}</pre>}</TechDetails>}
  </div>;
}

export default function SignatureResult({ operation, result: supplied, showPreview = true }) {
  const { locale } = useI18n(); const text = TEXT[locale] || TEXT.en;
  let result = supplied;
  if (!result && operation?.result?.value) {
    try { result = JSON.parse(operation.result.value); } catch { return <Alert type="error" title={text.invalid} />; }
  }
  if (!result) return operation?.error?.message ? <Alert type="error" title={operation.error.message} /> : null;
  return <div className="flex min-w-0 flex-col gap-3">
    <Hint tone="warning">{text.authorization}</Hint>
    <Hint>{text.recovery}</Hint>
    {result.matches_expected != null && <Alert type={result.matches_expected ? "success" : "warning"} showIcon title={result.matches_expected ? text.match : text.mismatch} />}
    <DataList items={[
      { key: "address", label: text.sender, wide: true, children: <Mono copyable>{result.recovered_address}</Mono> },
      result.expected_address && { key: "expected", label: text.expected, wide: true, children: <Mono copyable>{result.expected_address}</Mono> },
      { key: "signature", label: text.signature, wide: true, children: <Mono copyable>{result.canonical_signature}</Mono> },
      { key: "compact", label: text.compact, wide: true, children: <Mono copyable>{result.compact_signature}</Mono> },
    ]} />
    {result.input_is_low_s === false && <Hint tone="warning">{text.high}</Hint>}
    {showPreview && <SignaturePreviewDetails preview={result.preview || operation?.plan_snapshot?.preview} />}
  </div>;
}
