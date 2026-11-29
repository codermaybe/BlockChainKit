import { useToolActive } from "../../state/ToolLifecycleContext.jsx";
import { useToolNavigation } from "../../state/ToolNavigationContext.jsx";
import { transactionRescueHandoff } from "./transactionRescueHandoff.js";
import { useCallback, useEffect, useRef, useState } from "react";
import { Alert, Button, Table } from "antd";
import { cancelOperation, getPendingTransactions, resumePendingTransactions, watchPendingTransactions } from "../../native/client.js";
import { useI18n } from "../../lib/i18n.jsx";
import { operationStateTone, shortHash } from "../../utils/presentation.js";
import { DataList, Mono, StatusBanner, TechDetails } from "../kit/workspace.jsx";

const TEXT = {
  zh: { prepared: "准备监听", running: "正在监听交易池", cancel_requested: "正在停止", dormant: "监听已休眠", succeeded: "监听已结束", failed: "监听失败", stop: "停止监听", resume: "继续监听", hash: "交易哈希", at: "观察时间", inspect: "查交易", empty: "暂未观察到新交易", reason: "结束原因", scope: "观察范围", scopeValue: "当前节点可见的新增待处理交易", details: "监听详情", gap: "监听存在间隔，期间的交易无法补齐。", cleanup: "节点过滤器未确认释放", paused: "手动停止", time_limit: "时长已用完", recovery_interrupted: "应用重启", hash_limit: "条数已达上限", read_error: "读取失败", record_limit: "记录已达上限", capacity: "执行容量暂时不足", note: "离开页面后按预算继续；重启后休眠。哈希出现不代表交易一定会入块。", count: "条", elapsed: "已用", seconds: "秒" },
  en: { prepared: "Preparing observation", running: "Observing pending transactions", cancel_requested: "Stopping", dormant: "Observation dormant", succeeded: "Observation ended", failed: "Observation failed", stop: "Stop", resume: "Resume", hash: "Transaction hash", at: "Observed at", inspect: "Inspect", empty: "No new transactions observed yet", reason: "Stop reason", scope: "Scope", scopeValue: "New pending transactions visible to this node", details: "Observation details", gap: "This observation has a gap; transactions during it cannot be recovered.", cleanup: "Node filter release is unconfirmed", paused: "Stopped by operator", time_limit: "Time limit reached", recovery_interrupted: "Application restarted", hash_limit: "Hash limit reached", read_error: "Read failed", record_limit: "Record limit reached", capacity: "Execution capacity unavailable", note: "Continues within its budget after leaving this page; becomes dormant on restart. An observed hash does not guarantee inclusion in a block.", count: "hashes", elapsed: "elapsed", seconds: "s" },
};

export default function PendingTransactionsPanel({ observation, active: requestedActive = true, onChange, onContinuation, onInspect }) {
  const active = useToolActive(requestedActive);
  const { locale } = useI18n();
  const { navigate } = useToolNavigation();
  const text = TEXT[locale] || TEXT.en;
  const [snapshot, setSnapshot] = useState(observation);
  const latest = useRef(observation);
  const callbacks = useRef({ onChange, onContinuation });
  callbacks.current = { onChange, onContinuation };
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  const view = useRef(null);
  const id = snapshot.operation.id;
  const receive = useCallback((next, continuation = false) => {
    const previous = latest.current;
    if (previous.operation.id !== next.operation.id && !continuation) return;
    if (previous.operation.id === next.operation.id && previous.operation.last_event_seq > next.operation.last_event_seq) return;
    latest.current = next;
    setSnapshot(next);
    callbacks.current.onChange?.(next);
  }, []);
  useEffect(() => {
    const controller = new AbortController();
    const current = { signal: controller.signal, pending: false };
    view.current = current;
    setBusy(false);
    if (!active) { controller.abort(); return; }
    const stop = watchPendingTransactions({ operationId: id,
      // A continuation can replace the task before this subscription's passive
      // cleanup runs. Reject both data and errors from that previous task.
      onSnapshot: (next) => { if (!current.signal.aborted && latest.current.operation.id === id && next.operation.id === id) { receive(next); setError(""); } },
      onError: (cause) => { if (!current.signal.aborted && latest.current.operation.id === id) setError(cause.message); },
    });
    return () => { controller.abort(); stop(); };
  }, [active, id, receive]);
  const run = async (resume) => {
    const current = view.current;
    if (!current || current.signal.aborted || current.pending) return;
    current.pending = true; setBusy(true); setError("");
    try {
      if (resume) {
        const next = await resumePendingTransactions(latest.current.operation);
        if (!current.signal.aborted) { receive(next, true); callbacks.current.onContinuation?.(next); }
      } else {
        await cancelOperation(id);
        if (current.signal.aborted) return;
        const next = await getPendingTransactions(id);
        if (!current.signal.aborted) receive(next);
      }
    } catch (cause) { if (!current.signal.aborted) setError(cause.message); }
    finally { current.pending = false; if (!current.signal.aborted) setBusy(false); }
  };
  const { operation, checkpoint } = snapshot;
  const plan = operation.plan_snapshot;
  const hashes = checkpoint.hashes;
  const rescueDraft = (hash) => ({ kind: "transaction-rescue", hash, endpoint: plan.endpoint, expectedNetwork: operation.observed_chain_id || plan.expected_network });
  const resumable = operation.state === "dormant" && checkpoint.elapsed_ms < plan.max_duration_ms && hashes.length < plan.max_hashes && !["record_limit", "hash_limit", "time_limit"].includes(checkpoint.stop_reason);
  return <div className="flex flex-col gap-4">
    <StatusBanner tone={operation.state === "prepared" ? "info" : operationStateTone(operation.state)} title={text[operation.state] || operation.state}
      meta={`#${id} · ${hashes.length} / ${plan.max_hashes} ${text.count} · ${text.elapsed} ${Math.ceil(checkpoint.elapsed_ms / 1000)} / ${plan.max_duration_ms / 1000} ${text.seconds}`}
      actions={<>
        {["prepared", "running", "cancel_requested"].includes(operation.state) && <Button loading={busy} onClick={() => run(false)}>{text.stop}</Button>}
        {resumable && <Button loading={busy} onClick={() => run(true)}>{text.resume}</Button>}
      </>} />
    {(error || checkpoint.last_error || operation.error) && <Alert type="error" showIcon title={error || checkpoint.last_error?.message || operation.error?.message} />}
    {checkpoint.observation_gap && <p className="m-0 text-xs text-muted-foreground">{text.gap}</p>}
    <DataList items={[
      { key: "scope", label: text.scope, wide: true, children: text.scopeValue },
      ...(checkpoint.stop_reason ? [{ key: "reason", label: text.reason, children: text[checkpoint.stop_reason] || checkpoint.stop_reason }] : []),
    ]} />
    <Table rowKey="hash" size="small" dataSource={hashes} pagination={{ pageSize: 10, hideOnSinglePage: true }} scroll={{ x: "max-content" }} locale={{ emptyText: text.empty }} columns={[
      { title: text.hash, dataIndex: "hash", render: (value) => <Mono copyable title={value}>{shortHash(value)}</Mono> },
      { title: text.at, dataIndex: "observed_at_ms", render: (value) => <span className="whitespace-nowrap text-xs">{new Date(value).toLocaleTimeString()}</span> },
      ...(onInspect ? [{ title: "", key: "inspect", render: (_, row) => <Button size="small" onClick={() => onInspect(row.hash)}>{text.inspect}</Button> }] : []),
      ...(navigate ? [{ title: "", key: "rescue", render: (_, row) => <Button size="small" disabled={!active || !transactionRescueHandoff(rescueDraft(row.hash))} onClick={() => navigate("transfer", rescueDraft(row.hash))}>{locale === "zh" ? "处理卡单" : "Manage pending"}</Button> }] : []),
    ]} />
    <TechDetails summary={text.details}>{() => <>
      <p className="m-0 text-xs text-muted-foreground">{text.note}</p>
      {checkpoint.filter_cleanup === "uncertain" && <p className="mt-2 text-xs text-muted-foreground">{text.cleanup}</p>}
      {checkpoint.cleanup_error && <pre className="mt-2 whitespace-pre-wrap break-all text-xs">{JSON.stringify(checkpoint.cleanup_error, null, 2)}</pre>}
    </>}</TechDetails>
  </div>;
}
