import { useToolActive } from "../../state/ToolLifecycleContext.jsx";
import { useEffect, useRef, useState } from "react";
import { Alert, Button, Table } from "antd";
import { cancelOperation, executeEvmWriteBatch, formatNativeUnits, getEvmWriteBatch, reconcileEvmWriteBatch, watchEvmWriteBatch } from "../../native/client.js";
import { useI18n } from "../../lib/i18n.jsx";
import { downloadCsv, operationStateLabel, operationStateTone, shortHash } from "../../utils/presentation.js";
import { DataList, Hint, Mono, StateTag, StatusBanner, TechDetails } from "../kit/workspace.jsx";

function mergeSnapshot(previous, next) {
  return {
    operation: previous.operation.last_event_seq > next.operation.last_event_seq ? previous.operation : next.operation,
    children: next.children.map((child) => {
      const current = previous.children.find((record) => record.id === child.id);
      return current && current.last_event_seq > child.last_event_seq ? current : child;
    }),
  };
}

export default function BatchOperationPanel({ batch, active: requestedActive = true }) {
  const active = useToolActive(requestedActive);
  const { locale } = useI18n();
  const zh = locale === "zh";
  const [snapshot, setSnapshot] = useState(batch);
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  const operationId = batch.operation.id;
  const view = useRef(null);
  const pendingAction = useRef(false);
  const [invalidatedId, setInvalidatedId] = useState(null);
  useEffect(() => {
    const controller = new AbortController();
    view.current = controller;
    pendingAction.current = false;
    setBusy(false);
    if (!active) { controller.abort(); setInvalidatedId(operationId); return; }
    let closed = false;
    const stop = watchEvmWriteBatch({ operationId,
      onSnapshot: (next) => {
        if (closed) return;
        setSnapshot((previous) => mergeSnapshot(previous, next));
      }, onError: (cause) => { if (!closed) setError(cause.message); },
    });
    return () => { closed = true; controller.abort(); stop(); };
  }, [active, operationId]);
  const run = async (action) => {
    const signal = view.current.signal;
    if (signal.aborted || pendingAction.current) return;
    pendingAction.current = true;
    setBusy(true); setError("");
    try {
      await action();
      if (signal.aborted) return;
      const next = await getEvmWriteBatch(operationId);
      if (!signal.aborted) setSnapshot((previous) => mergeSnapshot(previous, next));
    } catch (cause) { if (!signal.aborted) setError(cause.message); }
    finally { if (!signal.aborted) { pendingAction.current = false; setBusy(false); } }
  };
  const { operation, children } = snapshot;
  const first = operation.plan_snapshot.children[0];
  const maximumFee = operation.plan_snapshot.children.reduce((total, child) => total + BigInt(child.transaction.gas_limit) * BigInt(child.transaction.fees.max_fee_per_gas || child.transaction.fees.gas_price), 0n);
  const totalValue = operation.plan_snapshot.children.reduce((total, child) => total + BigInt(child.transaction.value), 0n);
  const stopped = ["cancelled", "interrupted"].includes(operation.state);
  const pending = children.filter((child) => ["broadcasting", "submitted", "indeterminate"].includes(child.state)).length;
  const succeeded = children.filter((child) => child.state === "succeeded").length;
  const labels = zh
    ? { prepared: "批次待确认", running: "按顺序执行子任务", cancel_requested: "正在停止未提交的子任务", submitted: "已提交子任务，回执待核对", indeterminate: "部分结果不确定，后续发送已停止", succeeded: "全部子任务已有成功回执", failed: "批次未全部成功，请查看各子任务", cancelled: "未提交的子任务已取消", interrupted: "批次执行已中断，不会自动继续" }
    : { prepared: "Batch awaiting confirmation", running: "Executing children in nonce order", cancel_requested: "Stopping unsubmitted children", submitted: "Children submitted; receipts pending", indeterminate: "Outcome uncertain; further sends stopped", succeeded: "All children have successful receipts", failed: "Batch did not fully succeed; inspect children", cancelled: "Unsubmitted children cancelled", interrupted: "Execution interrupted; no automatic continuation" };
  const exportCsv = () => downloadCsv(`batch-${operation.id}.csv`, [
    ["batch_id", "operation_id", "network", "sender", "recipient", "amount", "nonce", "state", "tx_hash", "error"],
    ...children.map((child) => [operation.id, child.id, first.transaction.chain_id, first.transaction.from, child.plan_snapshot.intent.to, child.plan_snapshot.intent.amount, child.plan_snapshot.transaction.nonce, child.state, child.result?.value || "", child.error?.message || ""]),
  ]);
  return <div className="flex flex-col gap-4">
    {operation.state === "prepared" && invalidatedId === operationId && <Hint>{zh ? "页面已切换，请重新准备批次。" : "This confirmation expired when the view was hidden. Prepare a new batch."}</Hint>}
    <StatusBanner
      tone={operationStateTone(operation.state)}
      title={labels[operation.state] || operation.state}
      meta={zh ? `#${operation.id} · 共 ${children.length} 项；成功 ${succeeded}；待核对 ${pending}` : `#${operation.id} · ${children.length} children; ${succeeded} succeeded; ${pending} await receipts`}
      actions={<>
        {active && invalidatedId !== operationId && operation.state === "prepared" && <Button danger type="primary" loading={busy} onClick={() => run(() => executeEvmWriteBatch(operation))}>{zh ? `确认并广播（${children.length} 笔）` : `Confirm and broadcast (${children.length})`}</Button>}
        {["prepared", "running", "cancel_requested"].includes(operation.state) && <Button loading={busy} onClick={() => run(() => cancelOperation(operation.id))}>{zh ? "停止未提交子任务" : "Stop unsubmitted children"}</Button>}
        {pending > 0 && !["running", "cancel_requested"].includes(operation.state) && <Button loading={busy} onClick={() => run(() => reconcileEvmWriteBatch(operation.id))}>{zh ? "核对所有待确认回执" : "Check pending receipts"}</Button>}
      </>}
    />
    {operation.state === "prepared" && <Hint tone="warning">{zh ? "确认后将按顺序签名并广播整个批次，已广播交易无法撤回。" : "Confirmation signs and broadcasts the batch in order. Broadcast transactions cannot be recalled."}</Hint>}
    {stopped && pending > 0 && <Hint tone="warning">{zh ? "批次停止不撤回已广播的交易，仍需核对这些子任务的回执。" : "Stopping does not recall submitted transactions. Check their receipts."}</Hint>}
    {(error || operation.error?.message) && <Alert type="error" showIcon title={error || operation.error.message} />}
    <DataList items={[
      { key: "sender", label: zh ? "签名地址" : "Signing address", children: <Mono copyable>{first.transaction.from}</Mono> },
      { key: "asset", label: zh ? "资产" : "Asset", children: first.intent.kind === "token_transfer" ? <Mono copyable>{first.intent.token}</Mono> : (zh ? "原生币" : "Native asset") },
      { key: "value", label: zh ? "原生币总额" : "Total native value", children: formatNativeUnits(totalValue.toString()) },
      { key: "fees", label: zh ? "手续费总上限（原生币）" : "Maximum total fees (native units)", children: formatNativeUnits(maximumFee.toString()) },
      { key: "expiry", label: zh ? "计划有效期" : "Plan expires", children: new Date(operation.plan_snapshot.valid_until_ms).toLocaleString() },
    ]} />
    <div className="flex items-center justify-between gap-2">
      <h4 className="m-0 text-xs font-semibold text-muted-foreground">{zh ? "子任务" : "Children"}</h4>
      <Button size="small" onClick={exportCsv}>{zh ? "导出当前记录 CSV" : "Export current records as CSV"}</Button>
    </div>
    <Table rowKey="id" dataSource={children} size="small" pagination={{ pageSize: 10, hideOnSinglePage: true, size: "small" }} scroll={{ x: "max-content" }} columns={[
      { title: "ID", dataIndex: "id" },
      { title: zh ? "接收地址" : "Recipient", render: (_, child) => <Mono copyable title={child.plan_snapshot.intent.to}>{shortHash(child.plan_snapshot.intent.to)}</Mono> },
      { title: zh ? "数量" : "Amount", align: "right", render: (_, child) => <Mono>{child.plan_snapshot.intent.amount}</Mono> },
      { title: "Nonce", render: (_, child) => child.plan_snapshot.transaction.nonce },
      { title: zh ? "状态" : "State", dataIndex: "state", render: (state) => <StateTag tone={operationStateTone(state)}>{operationStateLabel(state, locale)}</StateTag> },
      { title: zh ? "交易哈希" : "Transaction hash", render: (_, child) => child.result?.value ? <Mono copyable title={child.result.value}>{shortHash(child.result.value)}</Mono> : "—" },
      { title: zh ? "错误" : "Error", render: (_, child) => child.error?.message ? <span className="text-xs text-destructive">{child.error.message}</span> : "—" },
    ]} expandable={{ expandedRowRender: (child) => <pre className="m-0 overflow-auto whitespace-pre-wrap text-xs">{JSON.stringify(child.plan_snapshot, null, 2)}</pre> }} />
    <TechDetails summary={zh ? "连接信息" : "Connection"}>
      <DataList items={[
        { key: "id", label: zh ? "批次 ID" : "Batch ID", children: operation.id },
        { key: "network", label: zh ? "网络 ID" : "Network ID", children: first.transaction.chain_id },
        { key: "rpc", label: "RPC", wide: true, children: <Mono>{first.endpoint.replace("__bk_session_credential__", "{credential}")}</Mono> },
      ]} />
    </TechDetails>
  </div>;
}
