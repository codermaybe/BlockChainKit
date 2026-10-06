import { useEffect, useRef, useState } from "react";
import { Alert, Button, Descriptions, Space, Table, Typography } from "antd";
import { cancelOperation, executeEvmWriteBatch, formatNativeUnits, getEvmWriteBatch, reconcileEvmWriteBatch, watchEvmWriteBatch } from "../../native/client.js";
import { useI18n } from "../../lib/i18n.jsx";
import { downloadCsv } from "../../utils/presentation.js";

function mergeSnapshot(previous, next) {
  return {
    operation: previous.operation.last_event_seq > next.operation.last_event_seq ? previous.operation : next.operation,
    children: next.children.map((child) => {
      const current = previous.children.find((record) => record.id === child.id);
      return current && current.last_event_seq > child.last_event_seq ? current : child;
    }),
  };
}

export default function BatchOperationPanel({ batch, active = true }) {
  const { locale } = useI18n();
  const zh = locale === "zh";
  const [snapshot, setSnapshot] = useState(batch);
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  const operationId = batch.operation.id;
  const view = useRef(null);
  useEffect(() => {
    const controller = new AbortController();
    view.current = controller;
    setBusy(false);
    if (!active) { controller.abort(); return; }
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
    if (signal.aborted) return;
    setBusy(true); setError("");
    try {
      await action();
      if (signal.aborted) return;
      const next = await getEvmWriteBatch(operationId);
      if (!signal.aborted) setSnapshot((previous) => mergeSnapshot(previous, next));
    } catch (cause) { if (!signal.aborted) setError(cause.message); }
    finally { if (!signal.aborted) setBusy(false); }
  };
  const { operation, children } = snapshot;
  const first = operation.plan_snapshot.children[0];
  const maximumFee = operation.plan_snapshot.children.reduce((total, child) => total + BigInt(child.transaction.gas_limit) * BigInt(child.transaction.fees.max_fee_per_gas || child.transaction.fees.gas_price), 0n);
  const totalValue = operation.plan_snapshot.children.reduce((total, child) => total + BigInt(child.transaction.value), 0n);
  const stopped = ["cancelled", "interrupted"].includes(operation.state);
  const pending = children.filter((child) => ["broadcasting", "submitted", "indeterminate"].includes(child.state)).length;
  const labels = zh
    ? { prepared: "固定批次待确认", running: "按顺序执行子任务", cancel_requested: "正在停止未提交的子任务", submitted: "已提交子任务，回执待核对", indeterminate: "部分结果不确定，后续发送已停止", succeeded: "全部子任务已有成功回执", failed: "批次未全部成功，请查看各子任务", cancelled: "未提交的子任务已取消", interrupted: "批次执行已中断，不会自动继续" }
    : { prepared: "Frozen batch awaiting authorization", running: "Executing children in nonce order", cancel_requested: "Stopping unsubmitted children", submitted: "Children submitted; receipts pending", indeterminate: "Outcome uncertain; further sends stopped", succeeded: "All children have successful receipts", failed: "Batch did not fully succeed; inspect children", cancelled: "Unsubmitted children cancelled", interrupted: "Execution interrupted; no automatic continuation" };
  return <Space orientation="vertical" style={{ width: "100%" }}>
    <Alert showIcon type={operation.state === "succeeded" ? "success" : "warning"} title={labels[operation.state] || operation.state} />
    <Descriptions column={1} size="small" items={[
      { key: "id", label: zh ? "批次 ID" : "Batch ID", children: operation.id },
      { key: "rpc", label: "RPC", children: first.endpoint.replace("__bk_session_credential__", "{credential}") },
      { key: "sender", label: zh ? "签名地址" : "Signing address", children: first.transaction.from },
      { key: "network", label: zh ? "网络 ID" : "Network ID", children: first.transaction.chain_id },
      { key: "asset", label: zh ? "资产" : "Asset", children: first.intent.kind === "token_transfer" ? first.intent.token : (zh ? "原生币" : "Native asset") },
      { key: "value", label: zh ? "原生币总额" : "Total native value", children: formatNativeUnits(totalValue.toString()) },
      { key: "fees", label: zh ? "手续费总上限（原生币）" : "Maximum total fees (native units)", children: formatNativeUnits(maximumFee.toString()) },
      { key: "expiry", label: zh ? "计划有效期" : "Plan expires", children: new Date(operation.plan_snapshot.valid_until_ms).toLocaleString() },
    ]} />
    <Typography.Text>{zh ? `共 ${children.length} 项；成功 ${children.filter((child) => child.state === "succeeded").length}；待核对 ${pending}` : `${children.length} children; ${children.filter((child) => child.state === "succeeded").length} succeeded; ${pending} await receipts`}</Typography.Text>
    {stopped && pending > 0 && <Alert type="warning" title={zh ? "批次停止不撤回已广播的交易，仍需核对这些子任务的回执。" : "Stopping does not recall submitted transactions. Check their receipts."} />}
    {(error || operation.error?.message) && <Alert type="error" title={error || operation.error.message} />}
    <Space wrap>
      {operation.state === "prepared" && <Button danger type="primary" loading={busy} onClick={() => run(() => executeEvmWriteBatch(operation))}>{zh ? "确认整个固定批次并广播" : "Authorize the entire frozen batch"}</Button>}
      {["prepared", "running", "cancel_requested"].includes(operation.state) && <Button loading={busy} onClick={() => run(() => cancelOperation(operation.id))}>{zh ? "停止未提交子任务" : "Stop unsubmitted children"}</Button>}
      {pending > 0 && !["running", "cancel_requested"].includes(operation.state) && <Button loading={busy} onClick={() => run(() => reconcileEvmWriteBatch(operation.id))}>{zh ? "核对所有待确认回执" : "Check pending receipts"}</Button>}
      <Button onClick={() => downloadCsv(`batch-${operation.id}.csv`, [
        ["batch_id", "operation_id", "network", "sender", "recipient", "amount", "nonce", "state", "tx_hash", "error"],
        ...children.map((child) => [operation.id, child.id, first.transaction.chain_id, first.transaction.from, child.plan_snapshot.intent.to, child.plan_snapshot.intent.amount, child.plan_snapshot.transaction.nonce, child.state, child.result?.value || "", child.error?.message || ""]),
      ])}>{zh ? "导出当前记录 CSV" : "Export current records as CSV"}</Button>
    </Space>
    <Table rowKey="id" dataSource={children} size="small" pagination={{ pageSize: 10 }} scroll={{ x: "max-content" }} columns={[
      { title: "ID", dataIndex: "id" },
      { title: zh ? "接收地址" : "Recipient", render: (_, child) => child.plan_snapshot.intent.to },
      { title: zh ? "数量" : "Amount", render: (_, child) => child.plan_snapshot.intent.amount },
      { title: "Nonce", render: (_, child) => child.plan_snapshot.transaction.nonce },
      { title: zh ? "状态" : "State", dataIndex: "state" },
      { title: zh ? "交易哈希" : "Transaction hash", render: (_, child) => child.result?.value || "—" },
      { title: zh ? "错误" : "Error", render: (_, child) => child.error?.message || "—" },
    ]} expandable={{ expandedRowRender: (child) => <pre className="overflow-auto whitespace-pre-wrap text-xs">{JSON.stringify(child.plan_snapshot, null, 2)}</pre> }} />
  </Space>;
}
