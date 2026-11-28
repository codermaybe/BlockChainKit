import { useEffect, useRef, useState } from "react";
import { Alert, Button, Input, Pagination } from "antd";
import { decodeReceiptLog } from "../../native/chainInspector.js";
import { useI18n } from "../../lib/i18n.jsx";
import { useToolActive } from "../../state/ToolLifecycleContext.jsx";
import { DataList, Field, Hint, Mono, StateTag, TechDetails } from "../kit/workspace.jsx";

const PAGE_SIZE = 10;
function ReceiptLog({ log, index }) {
  const { locale } = useI18n();
  const zh = locale === "zh";
  const active = useToolActive();
  const fields = log && typeof log === "object" ? log : {};
  const show = value => typeof value === "string" ? value : JSON.stringify(value) ?? "—";
  const [signature, setSignature] = useState("");
  const [result, setResult] = useState(null);
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  const view = useRef({ live: false, generation: 0, pending: false });
  useEffect(() => {
    const current = view.current; current.live = active; current.generation++; current.pending = false; setBusy(false);
    return () => { current.live = false; current.generation++; };
  }, [active, log]);
  useEffect(() => { setResult(null); setError(""); }, [log]);
  const decode = async () => {
    const current = view.current;
    if (!active || !current.live || current.pending) return;
    current.pending = true; const generation = ++current.generation;
    setBusy(true); setError(""); setResult(null);
    try {
      const next = await decodeReceiptLog(signature, log);
      if (current.live && current.generation === generation) setResult(next.decode);
    } catch (cause) { if (current.live && current.generation === generation) setError(cause.message); }
    finally { if (current.live && current.generation === generation) { current.pending = false; setBusy(false); } }
  };
  return <article className="flex flex-col gap-3 rounded-md border border-border p-3">
    <StateTag>Log {show(fields.logIndex ?? index)}</StateTag>
    <DataList items={[
      { key: "address", label: "Address", wide: true, children: <Mono copyable>{show(fields.address)}</Mono> },
      ...(Array.isArray(fields.topics) ? fields.topics.slice(0, 4).map((topic, i) => ({ key: `topic-${i}`, label: `Topic ${i}`, wide: true, children: <Mono copyable>{show(topic)}</Mono> })) : []),
    ]} />
    {Array.isArray(fields.topics) && fields.topics.length > 4 && <Hint tone="warning">{zh ? "节点返回超过 4 个 topics，此日志不符合 EVM 日志格式。" : "The node returned more than four topics; this is not a valid EVM log."}</Hint>}
    <TechDetails summary={`Data · ${typeof fields.data === "string" ? Math.max(0, (fields.data.length - 2) / 2) : "?"} bytes`}>{() => <div className="max-h-48 overflow-auto"><Mono copyable>{show(fields.data)}</Mono></div>}</TechDetails>
    <Field label={zh ? "事件定义（保留 indexed）" : "Event definition (include indexed)"} htmlFor={`receipt-event-${index}`}>
      <Input id={`receipt-event-${index}`} className="font-mono" value={signature} maxLength={4096} placeholder="Transfer(address indexed from,address indexed to,uint256 value)" onChange={event => { view.current.generation++; view.current.pending = false; setBusy(false); setSignature(event.target.value); setResult(null); setError(""); }} />
    </Field>
    <Button size="small" loading={busy} disabled={!signature.trim()} onClick={decode}>{zh ? "解码此日志" : "Decode this log"}</Button>
    {(error || result?.status === "error") && <Alert type="error" showIcon title={error || result.error.message} />}
    {result?.status === "decoded" && <div className="flex flex-col gap-3">
      <Mono>{result.decoded.signature}</Mono>
      <DataList items={result.decoded.parameters.map((parameter, i) => ({ key: String(i), wide: true,
        label: `${parameter.name || `#${i + 1}`} · ${parameter.type}${parameter.indexed ? " · indexed" : ""}${parameter.hashed ? " · hash" : ""}`,
        children: <Mono copyable>{typeof parameter.value === "string" ? parameter.value : JSON.stringify(parameter.value)}</Mono>,
      }))} />
    </div>}
  </article>;
}

export default function ReceiptLogsPanel({ receipt }) {
  const { locale } = useI18n();
  const zh = locale === "zh";
  const [page, setPage] = useState(1);
  useEffect(() => { setPage(1); }, [receipt.transaction_hash]);
  const logs = receipt.logs;
  if (!Array.isArray(logs)) return <Hint>{zh ? "此历史记录未包含原始日志，请重新查询交易。" : "This historical record contains no raw logs. Inspect the transaction again."}</Hint>;
  const first = (page - 1) * PAGE_SIZE;
  return <div className="flex flex-col gap-3">
    <div className="flex items-center justify-between gap-2"><h4 className="m-0 text-xs font-semibold">Receipt Logs</h4><StateTag>{logs.length}</StateTag></div>
    {!logs.length && <p className="m-0 text-xs text-muted-foreground">{zh ? "回执没有日志" : "The receipt contains no logs"}</p>}
    {!!logs.length && <Hint>{zh ? "事件定义必须包含 indexed 布局。indexed 字符串、数组等只返回哈希，无法还原原文。" : "Include the indexed layout. Indexed strings and arrays expose only their hash, not their original contents."}</Hint>}
    {logs.slice(first, first + PAGE_SIZE).map((log, index) => <ReceiptLog key={`${first + index}`} index={first + index} log={log} />)}
    {logs.length > PAGE_SIZE && <Pagination size="small" current={page} pageSize={PAGE_SIZE} total={logs.length} showSizeChanger={false} onChange={setPage} />}
    {!!receipt.logs_omitted && <Hint>{zh ? `另有 ${receipt.logs_omitted} 条日志超过展示预算，完整证据可在任务记录的 Artifact 查看。` : `${receipt.logs_omitted} logs exceed the display budget. Inspect the Operation artifact for full evidence.`}</Hint>}
  </div>;
}
