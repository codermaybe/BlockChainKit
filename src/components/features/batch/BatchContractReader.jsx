import { useEffect, useRef, useState } from "react";
import { Alert, Button, Input, InputNumber, Select } from "antd";
import { CONTRACT_PRESETS } from "../../../config/abis.js";
import { useAbiDescription } from "../../../hooks/useAbiDescription.js";
import { useChainRpc } from "../../../hooks/useChainRpc.js";
import { useI18n } from "../../../lib/i18n.jsx";
import { startEvmReadBatch } from "../../../native/client.js";
import { useToolActive } from "../../../state/ToolLifecycleContext.jsx";
import { AdvancedOptions, Field, FormPanel, FormSection, Mono, TechDetails, ResultPanel, ToolLayout } from "../../kit/workspace.jsx";
import ChainRpcSelector from "../../shared/ChainRpcSelector.jsx";
import ContractSourceControl from "../../shared/ContractSourceControl.jsx";
import ReadBatchOperationPanel from "../../shared/ReadBatchOperationPanel.jsx";
import TextFileImport from "../../shared/TextFileImport.jsx";
import AddressInput from "../../shared/AddressInput.jsx";

// This only separates the draft into strings. Native validates ABI mutability,
// typed arguments, limits, network identity and the immutable execution plan.
export function argumentRows(text, zh, inputCount = 1) {
  if (text.length > 256 * 1024) throw new Error(zh ? "参数草稿超过 256 KiB" : "Argument draft exceeds 256 KiB");
  const lines = text.split(/\r?\n/).map((line, index) => ({ line: line.trim(), number: index + 1 })).filter(({ line }) => line);
  if (!lines.length || lines.length > 50) throw new Error(zh ? "请输入 1–50 行参数" : "Enter 1–50 argument rows");
  return lines.map(({ line, number }) => {
    let row;
    if (line.startsWith("[")) {
      try { row = JSON.parse(line); } catch { /* show the line number below */ }
      if (!Array.isArray(row) || !row.every(arg => typeof arg === "string")) {
        throw new Error(zh ? `第 ${number} 行 JSON 请使用字符串数组；也可直接填写普通值。` : `Row ${number}: use a JSON array of strings, or enter plain values.`);
      }
    } else if (inputCount === 1 && !line.startsWith('"')) row = [line];
    else {
      row = []; let field = ""; let quoted = false; let closed = false; let fieldQuoted = false;
      for (let i = 0; i < line.length; i++) {
        const char = line[i];
        if (quoted) {
          if (char === '"' && line[i + 1] === '"') { field += '"'; i++; }
          else if (char === '"') { quoted = false; closed = true; }
          else field += char;
        } else if (char === ',') { row.push(fieldQuoted ? field : field.trim()); field = ""; closed = false; fieldQuoted = false; }
        else if (char === '"' && !field.trim() && !closed) { quoted = true; fieldQuoted = true; field = ""; }
        else if (char === '"' || (closed && char.trim())) throw new Error(zh ? `第 ${number} 行 CSV 引号格式无效` : `Row ${number}: invalid CSV quoting`);
        else if (!closed) field += char;
      }
      if (quoted) throw new Error(zh ? `第 ${number} 行 CSV 引号未闭合` : `Row ${number}: unclosed CSV quote`);
      row.push(fieldQuoted ? field : field.trim());
    }
    if (row.length !== inputCount) throw new Error(zh ? `第 ${number} 行需要 ${inputCount} 个参数，当前为 ${row.length} 个` : `Row ${number}: expected ${inputCount} arguments, received ${row.length}`);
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
        asset: { kind: "contract_calls", contract: address.trim(), abi: typeof document.abi === "string" ? document.abi : JSON.stringify(document.abi), function: selected.signature, rows: argumentRows(draft, zh, selected.inputs.length) },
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
      <Field label={zh ? "合约地址" : "Contract address"}><AddressInput chainId={chain.chainId} aria-label={zh ? "合约地址" : "Contract address"} className="font-mono" value={address} disabled={busy} onChange={event => setAddress(event.target.value)} placeholder="0x..." /></Field>
      <ContractSourceControl active={active} disabled={busy} presets={CONTRACT_PRESETS} value={document} chainId={chain.chainId} onApply={next => { setDocument(next); setSignature(""); }} />
      <Field label={zh ? "只读函数" : "Read function"} hint={zh ? "仅显示 view / pure 函数。" : "Only view / pure functions are listed."}>
        <Select aria-label={zh ? "只读函数" : "Read function"} className="w-full" showSearch={{ optionFilterProp: "label" }} value={selected?.signature} loading={loading} disabled={busy || loading} placeholder={zh ? "请选择函数" : "Select a function"} options={functions.map(fn => ({ value: fn.signature, label: `${fn.signature} · ${fn.selector}` }))} onChange={setSignature} />
      </Field>
      {selected && <><Mono copyable>{selected.selector}</Mono><p className="m-0 text-xs text-muted-foreground">{selected.inputs.map((param, index) => `${param.name || `arg${index + 1}`}: ${param.type}`).join(" · ") || (zh ? "无参数函数：每行填 []。" : "No arguments: enter [] on each row.")}</p></>}
    </FormSection>
    <FormSection title={zh ? "多行参数" : "Argument rows"}>
      <TextFileImport disabled={busy} onImport={setDraft} draftKey={`${chain.rpc}|${document.abi}|${address}|${signature}|${draft}`} />
      <Field extra={`${count} / 50`} hint={zh ? "单参数：每行一个值。多参数：用逗号分隔。" : "One value per line for a single argument; comma-separated values for multiple arguments."}>
        <Input.TextArea aria-label={zh ? "多行参数" : "Argument rows"} rows={7} className="font-mono !text-xs" value={draft} disabled={busy} onChange={event => setDraft(event.target.value)} placeholder={selected?.inputs.length > 1 ? "arg1, arg2\narg1, arg2" : "0x…\n0x…"} />
      </Field>
      <TechDetails summary={zh ? "复杂参数与读取方式" : "Complex arguments and read details"}><p className="m-0 text-xs text-muted-foreground">{zh ? '复杂类型可每行填写 JSON 字符串数组，例如 ["[1,2]", "(3,true)"]。每行独立 eth_call，可能来自不同区块。' : 'Complex arguments accept a JSON string array per line, e.g. ["[1,2]", "(3,true)"]. Each row runs eth_call independently and may observe a different block.'}</p></TechDetails>
    </FormSection>
    <FormSection><AdvancedOptions title={zh ? "高级选项" : "Advanced"} summary={`${zh ? "并发" : "Concurrency"} ${concurrency}`}>
      <Field label={zh ? "并发上限" : "Concurrency limit"}><InputNumber aria-label={zh ? "并发上限" : "Concurrency limit"} min={1} max={8} precision={0} value={concurrency} disabled={busy} onChange={value => setConcurrency(value || 1)} /></Field>
    </AdvancedOptions></FormSection>
  </FormPanel>} result={<ResultPanel title={zh ? "批量结果" : "Batch results"} empty={!batch} emptyText={zh ? "选择只读函数并填入多行参数后开始查询。" : "Select a read function and enter argument rows to begin."}>
    {batch && <ReadBatchOperationPanel active={active} key={batch.operation.id} batch={batch} />}
  </ResultPanel>} />;
}
