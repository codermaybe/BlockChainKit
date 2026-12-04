import { useMemo, useState } from "react";
import { Alert, Button, Checkbox, Pagination } from "antd";
import { useI18n } from "../../lib/i18n.jsx";
import RpcConsoleLink from "./RpcConsoleLink.jsx";
import { AddressName } from "./AddressInput.jsx";
import { DataList, Hint, Mono, StateTag, TechDetails } from "../kit/workspace.jsx";
import { useToolActive } from "../../state/ToolLifecycleContext.jsx";

const PAGE_SIZE = 10;

const TEXT = {
  zh: { candidatesHint: "目录 selector 候选", bindCandidate: "绑定此 ABI 到代码地址", moreCandidates: "候选超过 16 项，仅显示前 16 项；请缩小 ABI 目录。", failed: "仅看失败路径", noFailures: "调用树没有失败路径。", frames: "帧", raw: "原始调用树", code: "代码地址", context: "执行上下文地址", binding: "ABI 绑定地址", source: "ABI 来源", unbound: "未绑定 ABI", params: "参数", trace: "调用树", rpc: "送入 RPC 控制台", reason: "失败原因", empty: "节点未返回可用调用树，请查看原始证据。" },
  en: { candidatesHint: "Directory selector candidates", bindCandidate: "Bind this ABI to the code address", moreCandidates: "Only the first 16 candidates are shown; narrow the ABI directory.", failed: "Failed paths only", noFailures: "The tree has no failed paths.", frames: "frames", raw: "Raw call tree", code: "Code address", context: "Execution context", binding: "ABI binding address", source: "ABI source", unbound: "No ABI binding", params: "Parameters", trace: "Call tree", rpc: "Open in RPC console", reason: "Failure", empty: "The node returned no usable call tree. Inspect the raw evidence." },
};
function Decoded({ label, item, text }) {
  return <TechDetails summary={`${label}${item?.decoded?.signature ? ` · ${item.decoded.signature}` : ""}`}>
    {() => <div className="flex flex-col gap-2">
      {item?.status === "decoded" ? <><Mono>{item.decoded.signature}</Mono><pre className="m-0 overflow-auto whitespace-pre-wrap break-all text-xs">{JSON.stringify(item.decoded.parameters, null, 2)}</pre></> : <Hint>{item?.error?.message || text.unbound}</Hint>}
      <Mono copyable>{item?.raw || "0x"}</Mono>
    </div>}
  </TechDetails>;
}

// Collapsing descendants alone does not bound a wide trace: one call may have
// thousands of direct children. Page each expanded branch before creating JSX.
function ChildFrames({ calls, text, failedOnly, chainId, onBindCandidate, depth, path, branches }) {
  const [page, setPage] = useState(() => branches.get(path)?.page || 1);
  const visible = useMemo(() => failedOnly ? calls.filter(frame => frame.failed_path) : calls, [calls, failedOnly]);
  const current = Math.min(page, Math.max(1, Math.ceil(visible.length / PAGE_SIZE)));
  return <>
    {visible.slice((current - 1) * PAGE_SIZE, current * PAGE_SIZE).map(child => <Frame key={child.path} frame={child} text={text} failedOnly={failedOnly} chainId={chainId} onBindCandidate={onBindCandidate} depth={depth} branches={branches} />)}
    {visible.length > PAGE_SIZE && <nav aria-label={`${text.trace} · ${path}`}>
      <Pagination size="small" current={current} pageSize={PAGE_SIZE} total={visible.length} showSizeChanger={false} onChange={next => { branches.set(path, { ...branches.get(path), page: next }); setPage(next); }} showTotal={(total, range) => `${range[0]}–${range[1]} / ${total}`} />
    </nav>}
  </>;
}
function Frame({ frame, text, failedOnly, chainId, onBindCandidate, branches, depth = 0 }) {
  const [open, setOpen] = useState(() => branches.get(frame.path)?.open ?? depth === 0);
  const active = useToolActive();
  return <section className="min-w-0 rounded-md border border-border">
    <button type="button" aria-expanded={open} className="flex w-full flex-wrap items-center gap-2 bg-muted/30 p-3 text-left text-xs" onClick={() => { branches.set(frame.path, { ...branches.get(frame.path), open: !open }); setOpen(!open); }}>
      <span>{open ? "▾" : "▸"}</span><StateTag tone={frame.error ? "danger" : "info"}>{frame.call_type}</StateTag>
      <span className="min-w-0 break-all font-mono">{frame.input?.decoded?.signature || frame.code_address || frame.path}</span>
      {frame.gas_used != null && <span className="ml-auto text-muted-foreground">Gas: {frame.gas_used}</span>}
      {frame.error && <span className="text-destructive">{frame.error}</span>}
    </button>
    {open && <div className="flex min-w-0 flex-col gap-3 p-3">
      {active && <>
      <DataList items={[
        { key: "from", label: "From", children: <span><Mono copyable>{frame.from}</Mono><AddressName address={frame.from} chainId={chainId} /></span> },
        { key: "code", label: text.code, children: <span><Mono copyable>{frame.code_address || "—"}</Mono><AddressName address={frame.code_address} chainId={chainId} /></span> },
        { key: "context", label: text.context, children: <span><Mono copyable>{frame.context_address || "—"}</Mono><AddressName address={frame.context_address} chainId={chainId} /></span> },
        { key: "value", label: "Value (Wei)", children: <Mono copyable>{frame.value ?? "—"}</Mono> },
        { key: "gas", label: "Gas / Gas used", children: `${frame.gas ?? "—"} / ${frame.gas_used ?? "—"}` },
        { key: "binding", label: text.binding, children: frame.abi_binding_address ? <Mono copyable>{frame.abi_binding_address}</Mono> : text.unbound },
        frame.abi_source && { key: "source", label: text.source, wide: true, children: <Mono>{`${frame.abi_source.root}/${frame.abi_source.relative_path}`}</Mono> },
      ]} />
      {!!frame.candidates?.length && <div className="flex flex-col gap-2 rounded-md border border-border p-3">
        <span className="text-xs text-muted-foreground">{text.candidatesHint} ({frame.candidate_count})</span>
        {frame.candidates.map((candidate, index) => <div key={`${candidate.source.relative_path}:${candidate.signature}:${index}`} className="flex min-w-0 flex-col gap-1">
          <Mono>{candidate.signature}</Mono><span className="break-all text-xs text-muted-foreground">{candidate.source.root}/{candidate.source.relative_path}</span>
          {onBindCandidate && frame.code_address && <Button size="small" onClick={() => onBindCandidate(frame.code_address, candidate)}>{text.bindCandidate}</Button>}
        </div>)}
        {frame.candidate_count > frame.candidates.length && <Hint>{text.moreCandidates}</Hint>}
      </div>}
      </>}
      <Decoded label="Input" item={frame.input} text={text} />
      <Decoded label={frame.error ? "Revert" : "Output"} item={frame.output} text={text} />
      {!!frame.calls?.length && <ChildFrames calls={frame.calls} text={text} failedOnly={failedOnly} chainId={chainId} onBindCandidate={onBindCandidate} depth={depth + 1} path={frame.path} branches={branches} />}
    </div>}
  </section>;
}
export default function CallTraceView({ diagnostic, params, connection, operation, onBindCandidate }) {
  const { locale } = useI18n(); const text = TEXT[locale] || TEXT.en;
  const chainId = connection?.chainId || operation?.observed_chain_id || operation?.plan_snapshot?.expected_network;
  const [failedOnly, setFailedOnly] = useState(false);
  // Retain only small navigation metadata when a page leaves the rendered tree.
  const [branches] = useState(() => new Map());
  if (!diagnostic) return null;
  return <div className="flex min-w-0 flex-col gap-3">
    <div className="flex flex-wrap items-center justify-between gap-2"><StateTag>{diagnostic.source} · {diagnostic.frame_count} {text.frames}</StateTag><Checkbox checked={failedOnly} onChange={event => setFailedOnly(event.target.checked)}>{text.failed}</Checkbox></div>
    {diagnostic.error && <Alert type="warning" showIcon title={diagnostic.error.message} />}
    {diagnostic.root ? (failedOnly && !diagnostic.root.failed_path ? <Hint>{text.noFailures}</Hint> : <Frame frame={diagnostic.root} text={text} failedOnly={failedOnly} chainId={chainId} onBindCandidate={onBindCandidate} branches={branches} />) : <Hint>{text.empty}</Hint>}
    <TechDetails summary={text.raw}>{() => <pre className="m-0 max-h-80 overflow-auto whitespace-pre-wrap break-all text-xs">{JSON.stringify(diagnostic.raw, null, 2)}</pre>}</TechDetails>
    {params && <RpcConsoleLink method={diagnostic.source} params={params} operation={operation} connection={connection} />}
  </div>;
}
