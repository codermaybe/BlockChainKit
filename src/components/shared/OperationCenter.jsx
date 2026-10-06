import { operationStateLabel } from "../../utils/presentation.js";
import { useEffect, useRef, useState } from "react";
import { Alert, Button, Descriptions, Space, Table, Tag, Typography } from "antd";
import { cancelOperation, getTracePage, watchOperationPage } from "../../native/client.js";
import { useI18n } from "../../lib/i18n.jsx";
import SolanaReadBatchPanel from "./SolanaReadBatchPanel.jsx";
import { getSolanaReadBatch } from "../../native/client.js";
import WriteOperationPanel from "./WriteOperationPanel.jsx";
import BatchOperationPanel from "./BatchOperationPanel.jsx";
import ReadBatchOperationPanel from "./ReadBatchOperationPanel.jsx";
import ObservationOperationPanel from "./ObservationOperationPanel.jsx";
import { getEvmReadBatch, getEvmWriteBatch, getEvmObservation, getOperation } from "../../native/client.js";

const PAGE_SIZE = 50;
const CANCELLABLE = new Set(["prepared", "running", "cancel_requested"]);
const COLORS = { succeeded: "green", failed: "red", interrupted: "orange", submitted: "gold", indeterminate: "orange" };
const json = (value) => JSON.stringify(value, null, 2);

function operationLabel(record) {
  const plan = record.plan_snapshot;
  if (plan.kind === "solana_read_batch") return "Solana Read Batch";
  if (plan.kind === "solana_read") return `Solana ${plan.read.kind}`;
  if (plan.kind === "explorer_read") return `Explorer ${plan.query.kind}`;
  if (plan.kind === "evm_write_preparation") return "EVM Write Preparation";
  if (plan.kind === "evm_write_batch") return "EVM Batch";
  if (plan.kind === "evm_log_observation") return "EVM Observation";
  if (plan.kind === "evm_read_batch") return "EVM Read Batch";
  if (plan.intent?.kind) return plan.intent.kind;
  if (typeof plan.method === "string") return plan.method;
  if (plan.method?.kind) return plan.method.kind;
  const [kind, detail] = Object.entries(plan.method || {})[0] || [];
  return kind === "rpc_read" ? detail.method : kind || record.effect_class;
}

export default function OperationCenter({ active }) {
  const { locale } = useI18n();
  const zh = locale === "zh";
  const [cursor, setCursor] = useState(null);
  const [records, setRecords] = useState([]);
  const [selectedId, setSelectedId] = useState(null);
  const [error, setError] = useState("");
  const [loading, setLoading] = useState(true);
  const selected = records.find((record) => record.id === selectedId);

  useEffect(() => {
    if (!active) return;
    setLoading(true);
    return watchOperationPage({ afterId: cursor, limit: PAGE_SIZE,
      onSnapshot: (next) => {
        // A direct cancel/receipt response may be newer than an in-flight list.
        setRecords((previous) => next.map((record) => {
          const current = previous.find((item) => item.id === record.id);
          return current && current.last_event_seq > record.last_event_seq ? current : record;
        }));
        setError(""); setLoading(false);
      },
      onError: (cause) => { setError(cause.message); setLoading(false); },
    });
  }, [active, cursor]);

  const changePage = (next) => { setRecords([]); setSelectedId(null); setCursor(next); };
  const update = (record) => setRecords((previous) => previous.map((current) => current.id === record.id && current.last_event_seq <= record.last_event_seq ? record : current));
  return <Space orientation="vertical" style={{ width: "100%" }}>
    <Typography.Text type="secondary">{zh ? "任务来自本机持久化记录；重新打开后可继续核对结果。刷新不会重新执行或广播交易。" : "Tasks load from durable local records. Refreshing checks outcomes without executing or broadcasting again."}</Typography.Text>
    {error && <Alert type="error" showIcon title={error} />}
    <Table rowKey="id" size="small" loading={loading} dataSource={records} pagination={false} scroll={{ x: "max-content" }} columns={[
      { title: "ID", dataIndex: "id" },
      { title: zh ? "任务" : "Task", render: (_, record) => operationLabel(record) },
      { title: zh ? "状态" : "State", dataIndex: "state", render: (state) => <Tag color={COLORS[state]}>{operationStateLabel(state, locale)}</Tag> },
      { title: zh ? "更新时间" : "Updated", dataIndex: "updated_at_ms", render: (at) => new Date(at).toLocaleString() },
      { title: zh ? "详情" : "Details", render: (_, record) => <Button onClick={() => setSelectedId(record.id)}>{zh ? "查看" : "View"} #{record.id}</Button> },
    ]} />
    <Space>
      <Button disabled={cursor === null} onClick={() => changePage(null)}>{zh ? "最新任务" : "Newest tasks"}</Button>
      <Button disabled={records.length < PAGE_SIZE} onClick={() => changePage(records.at(-1).id)}>{zh ? "更早任务" : "Older tasks"}</Button>
    </Space>
    {selected && <OperationDetail key={selected.id} operation={selected} onChange={update} onContinuation={(next) => {setRecords((previous) => [next.operation,...previous.filter((record) => record.id !== next.operation.id)].slice(0,PAGE_SIZE));setSelectedId(next.operation.id);}} active={active} zh={zh} />}
  </Space>;
}

function OperationDetail({ operation, onChange, onContinuation, active, zh }) {
  const [busy, setBusy] = useState(false);
  const [notice, setNotice] = useState("");
  const view=useRef(null);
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

  const isObservation = operation.plan_snapshot.kind === "evm_log_observation";
  const isSolana = operation.plan_snapshot.kind === "solana_read_batch";
  const isReadBatch = operation.plan_snapshot.kind === "evm_read_batch";
  const isBatch = isSolana || isReadBatch || operation.plan_snapshot.kind === "evm_write_batch";
  const [batch, setBatch] = useState(null);
  useEffect(() => {
    if (!active || (!isBatch && !isObservation)) return;
    let closed = false;
    const query = isSolana ? getSolanaReadBatch : isObservation ? getEvmObservation : isReadBatch ? getEvmReadBatch : getEvmWriteBatch;
    void query(operation.id).then((next) => { if (!closed) setBatch(next); }).catch((cause) => { if (!closed) setNotice(cause.message); });
    return () => { closed = true; };
  }, [active, isBatch, isReadBatch, isObservation, isSolana, operation.id]);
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
      setNotice(outcome.too_late ? (zh ? "交易已进入广播，无法取消；请核对回执。" : "Broadcast has begun; cancellation is too late. Check the receipt.")
        : outcome.already_terminal ? (zh ? "任务已结束。" : "Task has already ended.")
          : (zh ? "取消请求已记录；正在执行的任务会在安全检查点停止。" : "Cancellation recorded; running work stops at a safe checkpoint."));
    } catch (cause) { if(!signal.aborted)setNotice(cause.message); }
    finally { if(!signal.aborted)setBusy(false); }
  };
  return <Space orientation="vertical" style={{ width: "100%" }}>
    <Typography.Title level={5}>{zh ? "任务详情" : "Task details"} #{operation.id}</Typography.Title>
    <Descriptions column={1} size="small" items={[
      { key: "digest", label: zh ? "计划摘要" : "Plan digest", children: operation.plan_digest },
      { key: "network", label: zh ? "实际网络" : "Observed network", children: operation.observed_chain_id || "—" },
      { key: "state", label: zh ? "状态" : "State", children: operation.state },
    ]} />
    {!isBatch && !isObservation && CANCELLABLE.has(operation.state) && <Button loading={busy} onClick={cancel}>{zh ? "取消任务" : "Cancel task"}</Button>}
    {preparedReference && <Button loading={busy} onClick={openPrepared}>{zh ? "查看固定写计划" : "View frozen write plan"} #{preparedReference.operation_id}</Button>}
    {notice && <Alert title={notice} type="info" showIcon />}
    {isObservation ? (batch && <ObservationOperationPanel key={operation.id} observation={batch} active={active} onContinuation={onContinuation} />) : isBatch ? (batch && (isSolana ? <SolanaReadBatchPanel key={operation.id} batch={batch} active={active} /> : isReadBatch ? <ReadBatchOperationPanel key={operation.id} batch={batch} active={active} /> : <BatchOperationPanel key={operation.id} batch={batch} active={active} />)) : operation.effect_class === "broadcast" && operation.plan_snapshot.transaction
      ? <WriteOperationPanel operation={operation} onChange={onChange} active={active} />
      : <>
        {operation.error && <Alert type="error" title={operation.error.message} description={json(operation.error)} />}
        {operation.result && <pre className="overflow-auto whitespace-pre-wrap text-xs">{json(operation.result)}</pre>}
      </>}
    <details><summary>{zh ? "固定计划" : "Frozen plan"}</summary><pre className="overflow-auto whitespace-pre-wrap text-xs">{json(operation.plan_snapshot)}</pre></details>
    <Typography.Title level={5}>{zh ? "执行证据（Trace）" : "Execution evidence (Trace)"}</Typography.Title>
    {traceError && <Alert type="error" title={traceError} />}
    <Table rowKey="seq" size="small" dataSource={trace?.entries || []} pagination={false} columns={[
      { title: "Seq", dataIndex: "seq" },
      { title: zh ? "时间" : "Time", dataIndex: "at_ms", render: (at) => new Date(at).toLocaleString() },
      { title: zh ? "证据" : "Evidence", dataIndex: "kind" },
    ]} expandable={{ expandedRowRender: (entry) => <pre className="overflow-auto whitespace-pre-wrap text-xs">{json(entry.detail)}</pre> }} />
    <Space>
      <Button disabled={traceCursor === null} onClick={() => setTraceCursor(null)}>{zh ? "起始证据" : "First evidence"}</Button>
      <Button disabled={trace?.next_after == null} onClick={() => setTraceCursor(trace.next_after)}>{zh ? "后续证据" : "Next evidence"}</Button>
    </Space>
  </Space>;
}
