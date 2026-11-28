import { useEffect, useRef, useState } from "react";
import { Alert, Button, Input, InputNumber, Select } from "antd";
import { CONTRACT_PRESETS } from "../../../config/abis.js";
import { useAbiDescription } from "../../../hooks/useAbiDescription.js";
import { useChainRpc } from "../../../hooks/useChainRpc.js";
import { useI18n } from "../../../lib/i18n.jsx";
import { startEvmReadBatch } from "../../../native/client.js";
import { useToolActive } from "../../../state/ToolLifecycleContext.jsx";
import { AdvancedOptions, Field, FormPanel, FormSection, Hint, Mono, ResultPanel, ToolLayout } from "../../kit/workspace.jsx";
import ChainRpcSelector from "../../shared/ChainRpcSelector.jsx";
import ContractSourceControl from "../../shared/ContractSourceControl.jsx";
import ReadBatchOperationPanel from "../../shared/ReadBatchOperationPanel.jsx";
import TextFileImport from "../../shared/TextFileImport.jsx";

// This only separates the draft into strings. Native validates ABI mutability,
// typed arguments, limits, network identity and the immutable execution plan.
function argumentRows(text, zh) {
  if (text.length > 256 * 1024) throw new Error(zh ? "参数草稿超过 256 KiB" : "Argument draft exceeds 256 KiB");
  const lines = text.split(/\r?\n/).filter(line => line.trim());
  if (!lines.length || lines.length > 50) throw new Error(zh ? "请输入 1–50 行参数" : "Enter 1–50 argument rows");
  return lines.map((line, index) => {
    let row;
    try { row = JSON.parse(line); } catch { /* reported with the row number below */ }
    if (!Array.isArray(row) || !row.every(arg => typeof arg === "string")) {
      throw new Error(zh ? `第 ${index + 1} 行必须为 JSON 字符串数组；数字也请加双引号。` : `Row ${index + 1} must be a JSON array of strings; quote numbers too.`);
    }
    return row;
  });
}

export default function BatchContractReader({ active: requestedActive = true }) {
  const active = useToolActive(requestedActive);
  const { locale } = useI18n();
  const zh = locale === "zh";
  const chain = useChainRpc();
  const [document, setDocument] = useState({ abi: "", source: null, label: "" });
  const [address, setAddress] = useState("");
  const [signature, setSignature] = useState("");
  const [draft, setDraft] = useState("");
  const [concurrency, setConcurrency] = useState(8);
  const [batch, setBatch] = useState(null);
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  const { description, loading, error: abiError } = useAbiDescription(document.abi, active);
  const functions = description.functions.filter(fn => fn.isReadOnly);
  const selected = functions.find(fn => fn.signature === signature);
  const view = useRef(null);
  const pending = useRef(false);
  useEffect(() => {
    const controller = new AbortController(); view.current = controller;
    pending.current = false; setBusy(false); setError("");
    if (!active) controller.abort();
    return () => controller.abort();
  }, [active, chain.chainKey, chain.rpc, chain.chainId, address, document, signature, draft, concurrency]);
  useEffect(() => { setBatch(null); }, [chain.chainKey, chain.rpc, chain.chainId, address, document, signature, draft, concurrency]);
  async function start() {
    const signal = view.current?.signal;
    if (!active || !signal || signal.aborted || pending.current || !selected) return;
    pending.current = true; setBusy(true); setError("");
    try {
      const result = await startEvmReadBatch({
        endpoint: chain.rpc, expectedNetwork: chain.chainId, addresses: [], concurrency,
        asset: { kind: "contract_calls", contract: address.trim(), abi: typeof document.abi === "string" ? document.abi : JSON.stringify(document.abi), function: selected.signature, rows: argumentRows(draft, zh) },
      });
      if (!signal.aborted) setBatch(result);
    } catch (cause) { if (!signal.aborted) setError(cause.message); }
    finally { if (!signal.aborted) { pending.current = false; setBusy(false); } }
  }
  const count = draft.split(/\r?\n/).filter(line => line.trim()).length;
  return <ToolLayout form={<FormPanel footer={<>
    {(error || abiError) && <Alert type="error" showIcon title={error || abiError} />}
    <Button type="primary" block loading={busy} disabled={!active || !selected || !address.trim() || !draft.trim()} onClick={start}>{zh ? "开始批量只读" : "Start contract reads"}</Button>
  </>}>
    <FormSection title={zh ? "网络" : "Network"}><ChainRpcSelector {...chain} disabled={busy} /></FormSection>
    <FormSection title={zh ? "合约与 ABI" : "Contract and ABI"}>
      <Field label={zh ? "合约地址" : "Contract address"}><Input aria-label={zh ? "合约地址" : "Contract address"} className="font-mono" value={address} disabled={busy} onChange={event => setAddress(event.target.value)} placeholder="0x..." /></Field>
      <ContractSourceControl active={active} disabled={busy} presets={CONTRACT_PRESETS} value={document} onApply={next => { setDocument(next); setSignature(""); }} />
      <Field label={zh ? "只读函数" : "Read function"} hint={zh ? "仅显示 view / pure 函数。" : "Only view / pure functions are listed."}>
        <Select aria-label={zh ? "只读函数" : "Read function"} className="w-full" showSearch={{ optionFilterProp: "label" }} value={selected?.signature} loading={loading} disabled={busy || loading} placeholder={zh ? "请选择函数" : "Select a function"} options={functions.map(fn => ({ value: fn.signature, label: `${fn.signature} · ${fn.selector}` }))} onChange={setSignature} />
      </Field>
      {selected && <><Mono copyable>{selected.selector}</Mono><Hint>{selected.inputs.map((param, index) => `${param.name || `arg${index + 1}`}: ${param.type}`).join(" · ") || (zh ? "无参数函数：每行填 []。" : "No arguments: enter [] on each row.")}</Hint></>}
    </FormSection>
    <FormSection title={zh ? "多行参数" : "Argument rows"}>
      <TextFileImport disabled={busy} onImport={setDraft} draftKey={`${chain.rpc}|${document.abi}|${address}|${signature}|${draft}`} />
      <Field extra={`${count} / 50`} hint={zh ? '每行一个 JSON 字符串数组，如 ["123"] 或 ["0xOwner", "0xSpender"]。所有参数都加双引号，数组或 tuple 参数放在字符串内。' : 'One JSON array of strings per line, e.g. ["123"] or ["0xOwner", "0xSpender"]. Quote all arguments; put array or tuple literals inside a string.'}>
        <Input.TextArea aria-label={zh ? "多行参数" : "Argument rows"} rows={7} className="font-mono !text-xs" value={draft} disabled={busy} onChange={event => setDraft(event.target.value)} placeholder={'["1"]\n["2"]'} />
      </Field>
      <Hint>{zh ? "每行独立 eth_call，结果可能来自不同区块；失败项不会自动重试。" : "Each row is an independent eth_call and may observe a different block. Failed rows are not retried automatically."}</Hint>
    </FormSection>
    <FormSection><AdvancedOptions title={zh ? "高级选项" : "Advanced"} summary={`${zh ? "并发" : "Concurrency"} ${concurrency}`}>
      <Field label={zh ? "并发上限" : "Concurrency limit"}><InputNumber aria-label={zh ? "并发上限" : "Concurrency limit"} min={1} max={8} precision={0} value={concurrency} disabled={busy} onChange={value => setConcurrency(value || 1)} /></Field>
    </AdvancedOptions></FormSection>
  </FormPanel>} result={<ResultPanel title={zh ? "批量结果" : "Batch results"} empty={!batch} emptyText={zh ? "选择只读函数并填入多行参数后开始查询。" : "Select a read function and enter argument rows to begin."}>
    {batch && <ReadBatchOperationPanel active={active} key={batch.operation.id} batch={batch} />}
  </ResultPanel>} />;
}
