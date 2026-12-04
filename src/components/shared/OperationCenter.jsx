import CallTraceView from "./CallTraceView.jsx";
import { operationStateLabel, operationStateTone } from "../../utils/presentation.js";
import { useEffect, useRef, useState } from "react";
import { Alert, Button, Table } from "antd";
import { cancelOperation, getTracePage, watchOperationPage } from "../../native/client.js";
import { useI18n } from "../../lib/i18n.jsx";
import SolanaReadBatchPanel from "./SolanaReadBatchPanel.jsx";
import { getSolanaReadBatch } from "../../native/client.js";
import WriteOperationPanel from "./WriteOperationPanel.jsx";
import BatchOperationPanel from "./BatchOperationPanel.jsx";
import ReadBatchOperationPanel from "./ReadBatchOperationPanel.jsx";
import ObservationOperationPanel from "./ObservationOperationPanel.jsx";
import PendingTransactionsPanel from "./PendingTransactionsPanel.jsx";
import TransactionInspectionPanel from "./TransactionInspectionPanel.jsx";
import ContractDebugResult from "./ContractDebugResult.jsx";
import { SolanaInspectionResult } from "../features/solana/SolanaInspector.jsx";
import { getEvmReadBatch, getEvmWriteBatch, getEvmObservation, getOperation, getPendingTransactions } from "../../native/client.js";
import { DataList, Mono, StateTag, TechDetails } from "../kit/workspace.jsx";
import ArtifactViewer from "./ArtifactViewer.jsx";
import SignatureResult from "./SignatureResult.jsx";
import TransactionRescueResult from "./TransactionRescueResult.jsx";
import { useToolNavigation } from "../../state/ToolNavigationContext.jsx";
import { transactionRescueHandoff } from "./transactionRescueHandoff.js";

const PAGE_SIZE = 50;
const CANCELLABLE = new Set(["prepared", "running", "cancel_requested"]);
const json = (value) => JSON.stringify(value, null, 2);

function operationLabel(record) {
  const plan = record.plan_snapshot;
  if (plan.kind === "evm_message_signature") return "EVM Message Signature";
  if (plan.kind === "rpc_console") return `RPC ${plan.request.method}`;
  if (plan.kind === "solana_inspection") return `Solana ${plan.query.kind}`;
  if (plan.kind === "solana_read_batch") return "Solana Read Batch";
  if (plan.kind === "solana_read") return `Solana ${plan.read.kind}`;
  if (plan.kind === "explorer_read") return `Explorer ${plan.query.kind}`;
  if (plan.kind === "evm_write_preparation") return "EVM Write Preparation";
  if (plan.kind === "evm_write_batch") return "EVM Batch";
  if (plan.kind === "evm_log_observation") return "EVM Observation";
  if (plan.kind === "evm_pending_transactions") return "EVM Pending Transactions";
  if (plan.kind === "evm_read_batch") return "EVM Read Batch";
  if (plan.intent?.kind) return plan.intent.kind;
  if (typeof plan.method === "string") return plan.method;
  if (plan.method?.kind) return plan.method.kind;
  const [kind, detail] = Object.entries(plan.method || {})[0] || [];
  return kind === "rpc_read" ? detail.method : kind || record.effect_class;
}

export default function OperationCenter({ active, selectionRequest }) {
  const { locale } = useI18n();
  const zh = locale === "zh";
  const [cursor, setCursor] = useState(null);
  const [records, setRecords] = useState([]);
  const [selectedId, setSelectedId] = useState(null);
  const [error, setError] = useState("");
  const [loading, setLoading] = useState(true);
  const [linkedRecord, setLinkedRecord] = useState(null);
  const [linkError, setLinkError] = useState("");
  const listed = records.find((record) => record.id === selectedId);
  const linked = linkedRecord?.id === selectedId ? linkedRecord : null;
  const selected = listed && (!linked || listed.last_event_seq >= linked.last_event_seq) ? listed : linked;
  useEffect(() => {
    if (!active || !selectionRequest) return;
    let closed = false;
    setSelectedId(selectionRequest.id); setLinkedRecord(null); setLinkError("");
    getOperation(selectionRequest.id).then((record) => {
      if (closed) return;
      if (record) setLinkedRecord(record);
      else setLinkError(zh ? "找不到该任务" : "Task not found");
    }).catch((cause) => { if (!closed) setLinkError(cause.message); });
    return () => { closed = true; };
  }, [active, selectionRequest, zh]);

  useEffect(() => {
    if (!active) return;
    setLoading(true);
    return watchOperationPage({ afterId: cursor, limit: PAGE_SIZE,
      onSnapshot: (next) => {
        // Engine journal sequences version each record; keep unchanged pages
        // stable and do not replace a newer direct cancel/receipt response.
        setRecords((previous) => {
          if (previous.length === next.length && next.every((record, index) =>
            previous[index].id === record.id && previous[index].last_event_seq >= record.last_event_seq)) return previous;
          return next.map((record) => {
            const current = previous.find((item) => item.id === record.id);
            return current && current.last_event_seq >= record.last_event_seq ? current : record;
          });
        });
        setError(""); setLoading(false);
      },
      onError: (cause) => { setError(cause.message); setLoading(false); },
    });
  }, [active, cursor]);

  const changePage = (next) => { setRecords([]); setSelectedId(null); setCursor(next); };
  const update = (record) => {
    setRecords((previous) => previous.map((current) => current.id === record.id && current.last_event_seq <= record.last_event_seq ? record : current));
    setLinkedRecord((current) => current?.id === record.id && current.last_event_seq <= record.last_event_seq ? record : current);
  };
  return <div className="flex flex-col gap-4">
    <p className="m-0 text-xs text-muted-foreground">{zh ? "任务来自本机持久化记录；重新打开后可继续核对结果。刷新不会重新执行或广播交易。" : "Tasks load from durable local records. Refreshing checks outcomes without executing or broadcasting again."}</p>
    {(error || linkError) && <Alert type="error" showIcon title={error || linkError} />}
    <Table rowKey="id" size="small" loading={loading} dataSource={records} pagination={false} scroll={{ x: "max-content", y: selected ? 240 : undefined }}
      rowClassName={(record) => record.id === selectedId ? "!bg-accent/60" : ""}
      locale={{ emptyText: zh ? "暂无任务记录" : "No task records" }} columns={[
      { title: "ID", dataIndex: "id", width: 64 },
      { title: zh ? "任务" : "Task", render: (_, record) => <span className="text-[13px]">{operationLabel(record)}</span> },
      { title: zh ? "状态" : "State", dataIndex: "state", render: (state) => <StateTag tone={operationStateTone(state)}>{operationStateLabel(state, locale)}</StateTag> },
      { title: zh ? "更新时间" : "Updated", dataIndex: "updated_at_ms", render: (at) => <span className="whitespace-nowrap text-xs text-muted-foreground">{new Date(at).toLocaleString()}</span> },
      { title: zh ? "详情" : "Details", align: "right", render: (_, record) => <Button size="small" type={record.id === selectedId ? "primary" : "default"} onClick={() => setSelectedId(record.id)}>{zh ? "查看" : "View"} #{record.id}</Button> },
    ]} />
    <div className="flex justify-end gap-2">
      <Button size="small" disabled={cursor === null} onClick={() => changePage(null)}>{zh ? "最新任务" : "Newest tasks"}</Button>
      <Button size="small" disabled={records.length < PAGE_SIZE} onClick={() => changePage(records.at(-1).id)}>{zh ? "更早任务" : "Older tasks"}</Button>
    </div>
    {selected && <OperationDetail key={selected.id} operation={selected} onChange={update} onContinuation={(next) => {setRecords((previous) => [next.operation,...previous.filter((record) => record.id !== next.operation.id)].slice(0,PAGE_SIZE));setSelectedId(next.operation.id);}} active={active} zh={zh} />}
  </div>;
}

function OperationDetail({ operation, onChange, onContinuation, active, zh }) {
  const { navigate } = useToolNavigation();
  const [busy, setBusy] = useState(false);
  const [notice, setNotice] = useState("");
  const view=useRef(null);
  const rescue = operation.result?.transaction_rescue;
  const rescueDraft = rescue && { kind: "transaction-rescue", hash: rescue.source?.hash || rescue.preview?.source_hash,
    address: rescue.kind === "pool" ? rescue.address : undefined, action: rescue.preview?.action,
    endpoint: operation.plan_snapshot.endpoint, expectedNetwork: operation.observed_chain_id || operation.plan_snapshot.expected_network };
  useEffect(() => {const controller=new AbortController();view.current=controller;setBusy(false);if (!active) controller.abort();return () => controller.abort();},[active,operation.id]);
  let preparedReference;
  if (operation.state === "succeeded" && operation.result?.kind === "write_preparation") {
    try { preparedReference=JSON.parse(operation.result.value); } catch { /* An invalid reference remains inspectable in the durable result. */ }
  }
  const openPrepared = async () => {
    const signal=view.current.signal;setBusy(true);setNotice("");
    try {
      const next=await getOperation(preparedReference.operation_id);
      if (signal.aborted) return;
      if (!next || next.source_operation_id !== operation.id || next.plan_digest !== preparedReference.plan_digest) throw new Error(zh ? "准备任务与写计划的关联不一致" : "Prepared write link mismatch");
      onContinuation({operation:next});
    } catch (cause) { if (!signal.aborted) setNotice(cause.message); }
    finally { if (!signal.aborted) setBusy(false); }
  };

  const isPending = operation.plan_snapshot.kind === "evm_pending_transactions";
  const isObservation = isPending || operation.plan_snapshot.kind === "evm_log_observation";
  const isSolana = operation.plan_snapshot.kind === "solana_read_batch";
  const isReadBatch = operation.plan_snapshot.kind === "evm_read_batch";
  const isBatch = isSolana || isReadBatch || operation.plan_snapshot.kind === "evm_write_batch";
  const [batch, setBatch] = useState(null);
  useEffect(() => {
    if (!active || (!isBatch && !isObservation)) return;
    let closed = false;
    const query = isPending ? getPendingTransactions : isSolana ? getSolanaReadBatch : isObservation ? getEvmObservation : isReadBatch ? getEvmReadBatch : getEvmWriteBatch;
    void query(operation.id).then((next) => { if (!closed) setBatch(next); }).catch((cause) => { if (!closed) setNotice(cause.message); });
    return () => { closed = true; };
  }, [active, isBatch, isReadBatch, isObservation, isPending, isSolana, operation.id]);
  const [traceCursor, setTraceCursor] = useState(null);
  const [trace, setTrace] = useState(null);
  const [traceError, setTraceError] = useState("");
  useEffect(() => {
    if (!active) return;
    let closed = false;
    setTrace(null); setTraceError("");
    void getTracePage(operation.id, { afterSeq: traceCursor, limit: PAGE_SIZE }).then((page) => {
      if (!closed) { setTrace(page); if (!page) setTraceError(zh ? "任务记录不存在" : "Operation record not found"); }
    }).catch((cause) => { if (!closed) setTraceError(cause.message); });
    return () => { closed = true; };
  }, [operation.id, operation.last_event_seq, traceCursor, active, zh]);
  const cancel = async () => {
    const signal=view.current.signal;
    if(signal.aborted)return;
    setBusy(true); setNotice("");
    try {
      const outcome = await cancelOperation(operation.id);
      if(signal.aborted)return;
      onChange(outcome.operation);
      setNotice(outcome.too_late ? (operation.plan_snapshot.kind === "rpc_console" ? (zh ? "请求已派发，无法取消；请检查节点实际结果。" : "The request was dispatched; inspect the node to establish its outcome.") : (zh ? "交易已进入广播，无法取消；请核对回执。" : "Broadcast has begun; cancellation is too late. Check the receipt."))
        : outcome.already_terminal ? (zh ? "任务已结束。" : "Task has already ended.")
          : (zh ? "取消请求已记录；正在执行的任务会在安全检查点停止。" : "Cancellation recorded; running work stops at a safe checkpoint."));
    } catch (cause) { if(!signal.aborted)setNotice(cause.message); }
    finally { if(!signal.aborted)setBusy(false); }
  };
  const artifacts = new Map();
  if (operation.result?.artifact) artifacts.set(operation.result.artifact.id, operation.result.artifact);
  for (const entry of trace?.entries || []) {
    const artifact = entry.detail?.artifact || (entry.kind === "artifact_stored" ? entry.detail : null);
    if (artifact?.id) artifacts.set(artifact.id, artifact);
  }
  return <section className="flex flex-col gap-4 rounded-lg border border-border p-4">
    <div className="flex flex-wrap items-center justify-between gap-2">
      <h3 className="m-0 flex items-center gap-2 text-sm font-semibold text-foreground">{zh ? "任务详情" : "Task details"} #{operation.id}<StateTag tone={operationStateTone(operation.state)}>{operation.state}</StateTag></h3>
      <div className="flex flex-wrap gap-2">
        {!isBatch && !isObservation && CANCELLABLE.has(operation.state) && <Button size="small" loading={busy} onClick={cancel}>{zh ? "取消任务" : "Cancel task"}</Button>}
        {preparedReference && <Button size="small" loading={busy} onClick={openPrepared}>{zh ? "查看交易计划" : "View transaction plan"} #{preparedReference.operation_id}</Button>}
        {navigate && transactionRescueHandoff(rescueDraft) && <Button size="small" disabled={!active} onClick={() => navigate("transfer", rescueDraft)}>{zh ? "载入卡单处理草稿" : "Load stuck transaction draft"}</Button>}
      </div>
    </div>
    <DataList items={[
      { key: "network", label: zh ? "实际网络" : "Observed network", children: operation.observed_chain_id || "—" },
      { key: "digest", label: zh ? "计划摘要" : "Plan digest", children: <Mono>{operation.plan_digest}</Mono> },
    ]} />
    {notice && <Alert title={notice} type="info" showIcon />}
    {isPending ? (batch && <PendingTransactionsPanel key={operation.id} observation={batch} active={active} onChange={(next) => onChange(next.operation)} onContinuation={onContinuation} />) : isObservation ? (batch && <ObservationOperationPanel key={operation.id} observation={batch} active={active} onContinuation={onContinuation} />) : isBatch ? (batch && (isSolana ? <SolanaReadBatchPanel key={operation.id} batch={batch} active={active} /> : isReadBatch ? <ReadBatchOperationPanel key={operation.id} batch={batch} active={active} /> : <BatchOperationPanel key={operation.id} batch={batch} active={active} />)) : operation.effect_class === "broadcast" && operation.plan_snapshot.transaction
      ? <WriteOperationPanel operation={operation} onChange={onChange} active={active} />
      : operation.plan_snapshot.kind === "evm_message_signature" ? <SignatureResult operation={operation} />
      : operation.plan_snapshot.kind === "solana_inspection" ? <SolanaInspectionResult operation={operation} />
      : operation.result?.call_debug ? <CallTraceView diagnostic={operation.result.call_debug.call_trace} params={operation.result.call_debug.params} operation={operation} />
      : operation.result?.transaction_debug ? <ContractDebugResult operation={operation} active={active} />
      : operation.result?.transaction_rescue || operation.plan_snapshot.method?.transaction_rescue ? <TransactionRescueResult operation={operation} active={active} />
      : operation.result?.transaction_inspection ? <TransactionInspectionPanel operation={operation} active={active} />
      : <>
        {operation.error && <Alert type="error" showIcon title={operation.error.message} description={json(operation.error)} />}
        {operation.result && <TechDetails summary={zh ? "原始结果" : "Raw result"}>{() => <pre className="m-0 max-h-72 overflow-auto whitespace-pre-wrap text-xs">{json(operation.result)}</pre>}</TechDetails>}
      </>}
    <TechDetails summary={zh ? "计划详情" : "Plan details"}>{() => <pre className="m-0 max-h-80 overflow-auto whitespace-pre-wrap text-xs">{json(operation.plan_snapshot)}</pre>}</TechDetails>
    <div className="flex flex-col gap-2">
      <div className="flex items-center justify-between gap-2">
        <h4 className="m-0 text-xs font-semibold text-muted-foreground">{zh ? "执行证据（Trace）" : "Execution evidence (Trace)"}</h4>
        <div className="flex gap-2">
          <Button size="small" disabled={traceCursor === null} onClick={() => setTraceCursor(null)}>{zh ? "起始证据" : "First evidence"}</Button>
          <Button size="small" disabled={trace?.next_after == null} onClick={() => setTraceCursor(trace.next_after)}>{zh ? "后续证据" : "Next evidence"}</Button>
        </div>
      </div>
      {traceError && <Alert type="error" showIcon title={traceError} />}
      <Table rowKey="seq" size="small" dataSource={trace?.entries || []} pagination={false} columns={[
        { title: "Seq", dataIndex: "seq", width: 64 },
        { title: zh ? "时间" : "Time", dataIndex: "at_ms", render: (at) => <span className="whitespace-nowrap text-xs">{new Date(at).toLocaleString()}</span> },
        { title: zh ? "证据" : "Evidence", dataIndex: "kind", render: (kind) => <Mono>{kind}</Mono> },
      ]} expandable={{ expandedRowRender: (entry) => <pre className="m-0 overflow-auto whitespace-pre-wrap text-xs">{json(entry.detail)}</pre> }} />
      {[...artifacts.values()].map((artifact) => <ArtifactViewer key={`${operation.id}:${artifact.id}`} operationId={operation.id} artifact={artifact} active={active} />)}
    </div>
  </section>;
}
