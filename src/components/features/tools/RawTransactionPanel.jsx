import { useEffect, useRef, useState } from "react";
import { Alert, Button, Input, Table } from "antd";
import { decodeRawTransaction } from "../../../native/scratchpad.js";
import { formatNativeUnits } from "../../../native/client.js";
import { useToolActive } from "../../../state/ToolLifecycleContext.jsx";
import { useToolNavigation } from "../../../state/ToolNavigationContext.jsx";
import { useI18n } from "../../../lib/i18n.jsx";
import { DataList, Field, FormPanel, FormSection, Mono, ResultPanel, StateTag, TechDetails, ToolLayout } from "../../kit/workspace.jsx";

export default function RawTransactionPanel({ active: requestedActive = true }) {
  const active = useToolActive(requestedActive);
  const { locale } = useI18n(); const zh = locale === "zh";
  const { request, navigate, consume } = useToolNavigation();
  const [raw, setRaw] = useState("");
  const [result, setResult] = useState(null), [error, setError] = useState(""), [busy, setBusy] = useState(false);
  const view = useRef(null), consumed = useRef(null);
  useEffect(() => {
    const controller = new AbortController(); view.current = { controller, pending: false };
    if (!active) { controller.abort(); setRaw(""); } setBusy(false);
    return () => { controller.abort(); view.current?.controller.abort(); };
  }, [active]);
  const invalidate = () => {
    view.current?.controller.abort(); view.current = { controller: new AbortController(), pending: false };
    if (!active) view.current.controller.abort(); setBusy(false); setResult(null); setError("");
  };
  useEffect(() => {
    if (!active || request?.payload?.kind !== "raw-transaction" || !request.token || consumed.current === request.token) return;
    consumed.current = request.token;
    view.current?.controller.abort(); view.current = { controller: new AbortController(), pending: false };
    setBusy(false); setResult(null); setError(""); setRaw(typeof request.payload.raw === "string" ? request.payload.raw : "");
    consume?.(request.token);
  }, [active, request, setRaw, consume]);
  const decode = async () => {
    const current = view.current;
    if (!active || !current || current.pending || current.controller.signal.aborted || !raw.trim()) return;
    current.pending = true; setBusy(true); setResult(null); setError("");
    const input = raw.trim();
    try { const next = await decodeRawTransaction(input, { signal: current.controller.signal }); if (!current.controller.signal.aborted) setResult(next); }
    catch (cause) { if (!current.controller.signal.aborted) setError(cause.message); }
    finally { if (!current.controller.signal.aborted) { current.pending = false; setBusy(false); } }
  };
  const clear = () => { invalidate(); setRaw(""); };
  const onEnter = event => {
    if (event.key !== "Enter" || event.shiftKey || event.nativeEvent?.isComposing || event.keyCode === 229) return;
    event.preventDefault(); void decode();
  };
  return <ToolLayout form={<FormPanel footer={<>
    {error && <Alert type="error" showIcon title={error} />}
    <Button type="primary" block disabled={!active || !raw.trim()} loading={busy} onClick={decode}>{zh ? "离线解析交易" : "Decode transaction offline"}</Button>
  </>}><FormSection title="Raw Signed Transaction">
    <Field label={zh ? "已签名交易 Hex" : "Signed transaction hex"}><Input.TextArea aria-label="Raw signed transaction" value={raw} onChange={event => { invalidate(); setRaw(event.target.value); }} onKeyDown={onEnter} rows={9} spellCheck={false} autoComplete="off" maxLength={1024 * 1024 + 2} className="!font-mono !text-xs" placeholder="0x02f8…" /></Field>
    <Button disabled={!active} onClick={clear}>{zh ? "清除输入与结果" : "Clear input and result"}</Button>
    <TechDetails summary={zh ? "支持的交易格式" : "Supported transaction formats"}>{() => <p className="m-0 text-xs text-muted-foreground">{zh ? "Legacy / type 1、2、3、4。EIP-4844 使用交易本体，不含 blob sidecar。原始输入保留以便修改，切换页面时清空。" : "Legacy and types 1, 2, 3 and 4. EIP-4844 uses the transaction payload without blob sidecars. Input remains editable until this panel is hidden."}</p>}</TechDetails>
  </FormSection></FormPanel>} result={<ResultPanel title={zh ? "离线交易检查" : "Offline transaction inspection"} empty={!result} emptyText={zh ? "粘贴已签名交易后解析。" : "Paste a signed transaction to inspect it."}>
    {result && <div className="flex min-w-0 flex-col gap-4">
      <StateTag tone="success">{zh ? "EOA 签名恢复成功 · 规范编码" : "EOA signer recovered · canonical encoding"}</StateTag>
      <DataList items={[
        { key: "hash", label: "Transaction hash", wide: true, children: <Mono copyable>{result.hash}</Mono> },
        { key: "sender", label: zh ? "恢复的发送地址" : "Recovered sender", wide: true, children: <Mono copyable>{result.sender}</Mono> },
        { key: "to", label: zh ? "接收地址" : "Recipient", wide: true, children: result.to ? <Mono copyable>{result.to}</Mono> : "CREATE" },
        { key: "type", label: zh ? "交易类型" : "Transaction type", children: String(result.transaction_type) },
        { key: "chain", label: "Chain ID", children: result.chain_id ?? (zh ? "无重放保护" : "Unprotected") },
        { key: "nonce", label: "Nonce", children: <Mono>{result.nonce}</Mono> },
        { key: "gas", label: "Gas limit", children: <Mono>{result.gas_limit}</Mono> },
        { key: "value", label: "Value (Wei)", children: <Mono copyable>{result.value}</Mono> },
        { key: "native", label: zh ? "Value（18 位原生币单位）" : "Value (18-decimal native units)", children: formatNativeUnits(result.value) },
        ...[["gas_price", "Gas price"], ["max_fee_per_gas", "Max fee"], ["max_priority_fee_per_gas", "Priority fee"], ["max_fee_per_blob_gas", "Max blob fee"]].filter(([key]) => result[key] != null).map(([key, label]) => ({ key, label: `${label} (Wei / Gwei)`, children: <span><Mono>{result[key]}</Mono> / {formatNativeUnits(result[key], 9)}</span> })),
        { key: "selector", label: "4-byte Selector", children: <Mono copyable={result.input.length >= 10}>{result.input.length >= 10 ? result.input.slice(0, 10) : "—"}</Mono> },
        { key: "input", label: "Input / Calldata", wide: true, children: result.input.length > 4098
          ? <TechDetails active={active} summary={zh ? `完整 Calldata · ${(result.input.length - 2) / 2} bytes` : `Complete calldata · ${(result.input.length - 2) / 2} bytes`}>{() => <div className="max-h-52 overflow-auto"><Mono copyable>{result.input}</Mono></div>}</TechDetails>
          : <div className="max-h-52 overflow-auto"><Mono copyable>{result.input}</Mono></div> },
        { key: "bytes", label: zh ? "编码字节数" : "Encoded bytes", children: result.encoded_bytes },
      ]} />
      {navigate && <div><Button disabled={!active || result.input === "0x"} onClick={() => navigate("abi", { kind: "abi-decode", data: result.input })}>{zh ? "送入 ABI 解码" : "Open in ABI decoder"}</Button></div>}
      <TechDetails summary={zh ? "EOA 签名字段" : "EOA signature fields"}>{() => <DataList items={Object.entries(result.signature).map(([name, value]) => ({ key: name, label: name, wide: true, children: <Mono copyable>{value}</Mono> }))} />}</TechDetails>
      {!!result.access_list.length && <TechDetails summary={`Access list · ${result.access_list.length}`}>{() => <pre className="max-h-80 overflow-auto whitespace-pre-wrap break-all text-xs">{JSON.stringify(result.access_list, null, 2)}</pre>}</TechDetails>}
      {result.transaction_type === 3 && <>
        <TechDetails summary={`Blob versioned hashes · ${result.blob_versioned_hashes.length}`}>{() => <div className="max-h-80 overflow-auto">{result.blob_versioned_hashes.map((hash, i) => <Mono key={i} copyable>{hash}</Mono>)}</div>}</TechDetails>
      </>}
      {!!result.authorizations.length && <>
        <TechDetails summary={`EIP-7702 authorizations · ${result.authorizations.length}`}>{() => <Table size="small" rowKey="index" dataSource={result.authorizations.map((entry, index) => ({ ...entry, index }))} pagination={{ pageSize: 5, hideOnSinglePage: true }} scroll={{ x: "max-content" }} columns={[
          { key: "chain", title: "Chain ID", dataIndex: "chain_id" }, { key: "nonce", title: "Nonce", dataIndex: "nonce" },
          { key: "delegate", title: zh ? "委托目标" : "Delegate", dataIndex: "address", render: value => <Mono copyable>{value}</Mono> },
          { key: "signer", title: "Signer", render: (_, row) => row.signer ? <Mono copyable>{row.signer}</Mono> : <span className="text-destructive">{row.signature_error}</span> },
          { key: "signature", title: zh ? "签名" : "Signature", render: (_, row) => <TechDetails summary={row.signature_valid ? (zh ? "恢复成功" : "Recovered") : (zh ? "无效签名" : "Invalid signature")}>{() => <pre className="max-w-sm whitespace-pre-wrap break-all text-xs">{JSON.stringify(row.signature, null, 2)}</pre>}</TechDetails> },
        ]} />}</TechDetails>
      </>}
    </div>}
  </ResultPanel>} />;
}
