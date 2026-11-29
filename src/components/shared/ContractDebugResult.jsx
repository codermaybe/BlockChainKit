import { useEffect, useState } from "react";
import { Alert, Button, Pagination, Segmented } from "antd";
import CallTraceView from "./CallTraceView.jsx";
import { useI18n } from "../../lib/i18n.jsx";
import { OperationLink } from "../../state/TaskCenterContext.jsx";
import { ToolActivityProvider, useToolActive } from "../../state/ToolLifecycleContext.jsx";
import { DataList, Mono, StateTag, StatusBanner, TechDetails } from "../kit/workspace.jsx";

const PAGE_SIZE = 10;
const TEXT = {
  zh: {
    trace: "调用树", getTrace: "获取调用树", noTrace: "点击获取调用树以查看所有子调用。",
    running: "正在读取交易并解码", unavailable: "交易调试结果不可用", mined: "已入块", pending: "待打包", not_found: "未找到",
    absent: "当前节点未返回该交易。", hash: "交易哈希", focus: "关注合约", to: "交易接收地址", creation: "创建合约", source: "采用的 ABI",
    success: "执行成功", failed: "执行失败", unknown: "执行状态未知", noReceipt: "暂无回执", view: "解码内容", input: "Input", error: "Error", events: "Events",
    noParams: "无参数", indexed: "indexed", hashed: "仅保留哈希，无法还原原值", undecoded: "无法使用当前 ABI 解码", raw: "原始数据", evidence: "原始诊断证据",
    noEvents: "回执中没有事件日志。", noEventReceipt: "尚无回执，事件日志不可用。", emitter: "发出地址", log: "日志", malformed: "无法解析", otherEmitter: "其他合约发出的日志，未使用当前 ABI 解码。",
    noError: "交易执行成功，无回滚错误。", noExecution: "尚无可用的失败执行结果。", noRevert: "交易失败，未取得回滚数据。", getRevert: "获取回滚数据",
    traceUnavailable: "节点未返回可用的回滚数据。", traceSource: "回滚数据来源：交易追踪", traceError: "回滚数据未能解码。",
  },
  en: {
    trace: "Call tree", getTrace: "Get call tree", noTrace: "Request a call tree to inspect all nested calls.",
    running: "Reading and decoding the transaction", unavailable: "Transaction debug result unavailable", mined: "Mined", pending: "Pending", not_found: "Not found",
    absent: "The current node did not return this transaction.", hash: "Transaction hash", focus: "Focused contract", to: "Transaction recipient", creation: "Contract creation", source: "Adopted ABI",
    success: "Execution succeeded", failed: "Execution failed", unknown: "Execution status unknown", noReceipt: "No receipt yet", view: "Decoded data", input: "Input", error: "Error", events: "Events",
    noParams: "No parameters", indexed: "indexed", hashed: "Hash only; original value cannot be recovered", undecoded: "Could not decode with the selected ABI", raw: "Raw data", evidence: "Raw diagnostic evidence",
    noEvents: "The receipt contains no event logs.", noEventReceipt: "No receipt yet; event logs are unavailable.", emitter: "Emitting address", log: "Log", malformed: "Unparseable", otherEmitter: "Emitted by another contract; not decoded with the selected ABI.",
    noError: "The transaction succeeded without a revert error.", noExecution: "No failed execution result is available yet.", noRevert: "Transaction failed; revert data has not been obtained.", getRevert: "Get revert data",
    traceUnavailable: "The node did not return usable revert data.", traceSource: "Revert data source: transaction trace", traceError: "Could not decode revert data.",
  },
};
function formatted(value) { return typeof value === "string" ? value : JSON.stringify(value, null, 2); }
function RawData({ value, text }) {
  return <TechDetails summary={text.raw}>{() => <pre className="m-0 max-h-64 overflow-auto whitespace-pre-wrap break-all font-mono text-xs">{formatted(value)}</pre>}</TechDetails>;
}
function DecodedItem({ item, text, raw }) {
  if (!item) return <p className="m-0 text-xs text-muted-foreground">{text.undecoded}</p>;
  const decoded = item.decoded;
  return <div className="flex min-w-0 flex-col gap-3">
    {item.status === "decoded" ? <>
      <div className="flex min-w-0 flex-wrap items-center gap-2"><Mono copyable>{decoded.signature}</Mono>{decoded.selector && <StateTag>{decoded.selector}</StateTag>}</div>
      {!decoded.parameters.length && <p className="m-0 text-xs text-muted-foreground">{text.noParams}</p>}
      {decoded.parameters.map((param, index) => <div key={index} className="min-w-0 rounded-md border border-border p-3">
        <div className="mb-1 flex flex-wrap items-center gap-2 text-xs"><span className="font-medium">{param.name || `#${index + 1}`}</span><StateTag>{param.type}</StateTag>{param.indexed && <StateTag>{text.indexed}</StateTag>}</div>
        {param.hashed && <p className="mb-1 mt-0 text-xs text-muted-foreground">{text.hashed}</p>}
        <pre className="m-0 whitespace-pre-wrap break-all font-mono text-xs">{formatted(param.value)}</pre>
      </div>)}
    </> : <Alert type="warning" showIcon title={item.error?.message || text.undecoded} />}
    <RawData value={raw === undefined ? item.raw : raw} text={text} />
  </div>;
}

// Read-only rendering shared by the contract workspace and the task center.
// A trace action is supplied only by a workspace with the matching live draft.
export default function ContractDebugResult({ operation, onRequestTrace, onBindCandidate, tracePending = false, active: requestedActive = true }) {
  const active = useToolActive(requestedActive);
  const { locale } = useI18n();
  const text = TEXT[locale] || TEXT.en;
  const [tab, setTab] = useState("input");
  const [page, setPage] = useState(1);
  const result = operation?.result?.transaction_debug;
  const execution = result?.inspection.receipt?.execution_success;
  useEffect(() => { setPage(1); setTab(execution === false ? "error" : "input"); }, [operation?.id, execution]);
  if (!operation) return null;
  if (!result) {
    return <div className="flex flex-col gap-3">
      {operation.error ? <Alert type="error" showIcon title={operation.error.message} /> : ["prepared", "running", "cancel_requested"].includes(operation.state)
        ? <StatusBanner title={text.running} /> : <Alert type="error" showIcon title={text.unavailable} />}
      <OperationLink id={operation.id} />
    </div>;
  }
  const { inspection, focus_address: focus, abi_source: source, input, events = [], error: diagnostic } = result;
  const receipt = inspection.receipt;
  const failed = execution === false;
  const canTrace = failed && ["not_requested", "unavailable"].includes(diagnostic?.status) && onRequestTrace;
  const eventPage = Math.min(page, Math.max(1, Math.ceil(events.length / PAGE_SIZE)));
  return <ToolActivityProvider active={active}><div className="flex min-w-0 flex-col gap-4">
    {operation.error && <Alert type="error" showIcon title={operation.error.message} />}
    <div className="flex flex-wrap items-center justify-between gap-2">
      <div className="flex flex-wrap gap-2"><StateTag>{text[inspection.state] || inspection.state}</StateTag><StateTag tone={execution === true ? "success" : failed ? "danger" : "muted"}>{execution === true ? text.success : failed ? text.failed : receipt ? text.unknown : text.noReceipt}</StateTag></div>
      <OperationLink id={operation.id} />
    </div>
    {inspection.state === "not_found" && <p className="m-0 text-xs text-muted-foreground">{text.absent}</p>}
    <DataList items={[
      { key: "hash", label: text.hash, wide: true, children: <Mono copyable>{inspection.hash}</Mono> },
      { key: "focus", label: text.focus, children: <Mono copyable>{focus}</Mono> },
      inspection.transaction && { key: "to", label: text.to, children: inspection.transaction.to ? <Mono copyable>{inspection.transaction.to}</Mono> : text.creation },
      source && { key: "source", label: text.source, wide: true, children: <span className="flex flex-col gap-1"><span>{source.contract_name}</span><Mono>{`${source.root}/${source.relative_path}`}</Mono></span> },
    ]} />
    {receipt && onRequestTrace && <Button loading={tracePending} disabled={!active || tracePending} onClick={onRequestTrace}>{text.getTrace}</Button>}
    <Segmented aria-label={text.view} block value={tab} options={[{ value: "input", label: text.input }, { value: "error", label: text.error }, { value: "events", label: `${text.events} (${events.length})` }, { value: "trace", label: text.trace }]} onChange={setTab} />
    {tab === "input" && <DecodedItem item={input} text={text} />}
    {tab === "error" && <div className="flex flex-col gap-3">
      {!failed ? <p className="m-0 text-xs text-muted-foreground">{execution === true ? text.noError : text.noExecution}</p> : diagnostic?.status === "decoded" && diagnostic.decode ? <DecodedItem item={diagnostic.decode} text={text} /> : <>
        <Alert type={diagnostic?.status === "error" ? "warning" : "info"} showIcon title={diagnostic?.status === "not_requested" ? text.noRevert : diagnostic?.error?.message || (diagnostic?.status === "error" ? text.traceError : text.traceUnavailable)} />
        {diagnostic?.raw && <RawData value={diagnostic.raw} text={text} />}
      </>}
      {diagnostic?.source === "transaction_trace" && <p className="m-0 text-xs text-muted-foreground">{text.traceSource}</p>}
      {canTrace && <Button onClick={onRequestTrace} disabled={!active || tracePending} loading={tracePending}>{text.getRevert}</Button>}
    </div>}
    {tab === "trace" && (result.call_trace ? <CallTraceView diagnostic={result.call_trace} operation={operation} onBindCandidate={onBindCandidate} params={[inspection.hash, { tracer: "callTracer", timeout: "5s", tracerConfig: { onlyTopCall: false } }]} /> : <p className="m-0 text-xs text-muted-foreground">{text.noTrace}</p>)}
    {tab === "events" && <div className="flex flex-col gap-3">
      {!events.length && <p className="m-0 text-xs text-muted-foreground">{receipt ? text.noEvents : text.noEventReceipt}</p>}
      {events.slice((eventPage - 1) * PAGE_SIZE, eventPage * PAGE_SIZE).map((event, index) => <section key={`${event.log_index}:${event.address}:${index}`} className="flex min-w-0 flex-col gap-3 rounded-md border border-border p-3">
        <div className="flex items-center justify-between gap-2"><span className="text-xs text-muted-foreground">{text.log} #{event.log_index ?? text.malformed}</span><Mono>{event.address ?? text.malformed}</Mono></div>
        {event.decode?.error?.kind !== "address_mismatch" ? <DecodedItem item={event.decode} text={text} raw={event.raw} /> : <>
          <p className="m-0 text-xs text-muted-foreground">{text.otherEmitter}</p>
          <RawData value={event.raw ?? { topics: event.topics, data: event.data }} text={text} />
        </>}
      </section>)}
      {events.length > PAGE_SIZE && <Pagination size="small" current={eventPage} pageSize={PAGE_SIZE} total={events.length} showSizeChanger={false} onChange={setPage} />}
    </div>}
    <TechDetails summary={text.evidence}>{() => <pre className="m-0 max-h-80 overflow-auto whitespace-pre-wrap break-all font-mono text-xs">{JSON.stringify(result, null, 2)}</pre>}</TechDetails>
  </div></ToolActivityProvider>;
}
