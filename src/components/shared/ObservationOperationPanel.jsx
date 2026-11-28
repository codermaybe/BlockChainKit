import { useToolActive } from "../../state/ToolLifecycleContext.jsx";
import { useEffect, useRef, useState } from "react";
import { Alert, Button, Table } from "antd";
import { cancelOperation, getEvmObservation, resumeEvmObservation, watchEvmObservation } from "../../native/client.js";
import { useI18n } from "../../lib/i18n.jsx";
import { operationStateTone, shortHash } from "../../utils/presentation.js";
import { DataList, TechDetails, Mono, StatusBanner } from "../kit/workspace.jsx";

export default function ObservationOperationPanel({ observation, active: requestedActive = true, onContinuation }) {
  const active = useToolActive(requestedActive);
  const { locale } = useI18n();
  const zh = locale === "zh";
  const [snapshot, setSnapshot] = useState(observation);
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  const view = useRef(null);
  const id = snapshot.operation.id;
  const update = (next) => setSnapshot((previous) => previous.operation.id === next.operation.id && previous.operation.last_event_seq > next.operation.last_event_seq ? previous : next);
  useEffect(() => {
    const controller = new AbortController();
    view.current = controller;
    setBusy(false);
    if (!active) { controller.abort(); return; }
    const stop = watchEvmObservation({ operationId:id, onSnapshot: (next) => { if (!controller.signal.aborted && next.operation.id === id) { update(next); setError(""); } }, onError: (cause) => { if (!controller.signal.aborted) setError(cause.message); } });
    return () => { controller.abort(); stop(); };
  }, [active, id]);
  const action = async (resume) => {
    const signal = view.current.signal;
    if (!active || signal.aborted || busy) return;
    setBusy(true); setError("");
    try {
      if (resume) {
        const next = await resumeEvmObservation(snapshot.operation);
        if (!signal.aborted) {
          if (next.operation.id !== id) { view.current.abort(); onContinuation?.(next); }
          update(next);
        }
      } else {
        await cancelOperation(id);
        if (!signal.aborted) {
          const next = await getEvmObservation(id);
          if (!signal.aborted) update(next);
        }
      }
    } catch (cause) { if (!signal.aborted) setError(cause.message); }
    finally { if (!signal.aborted) setBusy(false); }
  };
  const { operation, checkpoint } = snapshot;
  const plan = operation.plan_snapshot;
  const resumable = operation.state === "dormant" && checkpoint.polls_used < plan.max_polls && checkpoint.logs.length < plan.max_events && !["reorganization","record_limit","event_limit"].includes(checkpoint.stop_reason);
  const labels = zh ? {prepared:"观察计划已记录",running:"正在按预算观察事件",cancel_requested:"正在暂停观察",dormant:"观察已休眠，游标已保存",succeeded:"观察窗口已结束"} : {prepared:"Observation recorded",running:"Observing within budget",cancel_requested:"Pausing observation",dormant:"Dormant; checkpoint saved",succeeded:"Observation window ended"};
  const reasons = zh ? {paused:"已暂停",capacity:"执行容量暂时不足",read_error:"读取失败，可在剩余预算内继续",budget_exhausted:"观察预算已用完",reorganization:"区块发生重组，请创建新的观察范围",event_limit:"事件超出预算，请缩小新任务范围",record_limit:"记录超出大小限制，请缩小新任务范围"} : {paused:"Paused",capacity:"Execution capacity unavailable",read_error:"Read failed; may resume within remaining budget",budget_exhausted:"Observation budget exhausted",reorganization:"Block reorganization detected; create a new observation range",event_limit:"Event budget exceeded; narrow a new observation range",record_limit:"Record size exceeded; narrow a new observation range"};
  // "prepared" is a normal starting state for observations, not an authorization prompt.
  const tone = operation.state === "prepared" ? "info" : operationStateTone(operation.state);
  return <div className="flex flex-col gap-4">
    <StatusBanner
      tone={tone}
      title={labels[operation.state] || operation.state}
      meta={zh ? `#${id} · 轮询 ${checkpoint.polls_used} / ${plan.max_polls} · 事件 ${checkpoint.logs.length} / ${plan.max_events}` : `#${id} · polls ${checkpoint.polls_used} / ${plan.max_polls} · events ${checkpoint.logs.length} / ${plan.max_events}`}
      actions={<>
        {["prepared","running","cancel_requested"].includes(operation.state) && <Button loading={busy} onClick={() => action(false)}>{zh ? "暂停观察" : "Pause observation"}</Button>}
        {resumable && <Button type="primary" loading={busy} onClick={() => action(true)}>{zh ? "继续观察" : "Resume observation"}</Button>}
      </>}
    />
    {(error || checkpoint.last_error) && <Alert type="error" showIcon title={error || checkpoint.last_error.message} description={checkpoint.last_error ? JSON.stringify(checkpoint.last_error) : null} />}
    <DataList items={[
      {key:"address",label:zh ? "合约" : "Contract",wide:true,children:<Mono copyable>{plan.address}</Mono>},
      {key:"cursor",label:zh ? "下次读取区块" : "Next block",children:checkpoint.next_block || (zh ? "首次读取时定位最新区块" : "Anchors at first observed tip")},
      {key:"reason",label:zh ? "停止原因" : "Stop reason",children:reasons[checkpoint.stop_reason] || checkpoint.stop_reason || "—"},
    ]} />
    <Table rowKey="id" size="small" dataSource={checkpoint.logs} pagination={{pageSize:10,hideOnSinglePage:true,size:"small"}} scroll={{x:"max-content"}} locale={{emptyText:zh ? "暂未观察到事件" : "No events observed yet"}} columns={[
      {title:zh ? "区块" : "Block",dataIndex:"block_number"},
      {title:zh ? "事件" : "Event",dataIndex:"signature",render:(value) => <Mono copyable>{value}</Mono>},
      {title:zh ? "参数" : "Arguments",dataIndex:"args",render:(args) => <Mono className="text-muted-foreground">{JSON.stringify(args)}</Mono>},
      {title:zh ? "交易哈希" : "Transaction hash",dataIndex:"transaction_hash",render:(value) => <Mono copyable title={value}>{shortHash(value)}</Mono>},
    ]} />
    <TechDetails summary={zh ? "观察说明" : "Observation details"}><p className="m-0 text-xs text-muted-foreground">{zh ? "关闭页面后继续观察；重启后休眠。继续观察会创建关联任务，沿用剩余预算。事件可能受链重组影响。" : "Observation continues after closing this view and becomes dormant on restart. Resuming creates a linked task with the remaining budget. Events may change after a reorganization."}</p></TechDetails>
  </div>;
}
