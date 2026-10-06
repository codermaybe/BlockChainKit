import { useEffect, useRef, useState } from "react";
import { Alert, Button, Descriptions, Space, Table, Typography } from "antd";
import { cancelOperation, getSolanaReadBatch, watchSolanaReadBatch } from "../../native/client.js";
import { useI18n } from "../../lib/i18n.jsx";
import { downloadCsv } from "../../utils/presentation.js";

export default function SolanaReadBatchPanel({ batch, active = true }) {
  const { locale } = useI18n();
  const zh = locale === "zh";
  const [snapshot, setSnapshot] = useState(batch);
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  const view = useRef(null);
  const id = batch.operation.id;
  const update = (next) => setSnapshot((previous) => previous.operation.last_event_seq > next.operation.last_event_seq || previous.children.some((child, index) => child.last_event_seq > next.children[index]?.last_event_seq) ? previous : next);
  useEffect(() => {
    const controller = new AbortController(); view.current = controller; setBusy(false);
    if (!active) { controller.abort(); return; }
    const stop = watchSolanaReadBatch({ operationId: id, onSnapshot: (next) => { if (!controller.signal.aborted) update(next); }, onError: (cause) => { if (!controller.signal.aborted) setError(cause.message); } });
    return () => { controller.abort(); stop(); };
  }, [active, id]);
  const cancel = async () => {
    const signal = view.current.signal; setBusy(true); setError("");
    try { await cancelOperation(id); if (!signal.aborted) { const next = await getSolanaReadBatch(id); if (!signal.aborted) update(next); } }
    catch (cause) { if (!signal.aborted) setError(cause.message); }
    finally { if (!signal.aborted) setBusy(false); }
  };
  const { operation, rows, children, metadata, observed_genesis_hash: observed } = snapshot;
  const plan = operation.plan_snapshot;
  const labels = zh ? { prepared: "固定查询已记录", running: "正在查询", cancel_requested: "正在停止", succeeded: "全部查询成功", failed: "查询有失败项，请查看证据", cancelled: "已停止，完成结果已保留", interrupted: "已中断，不会自动重跑" } : { prepared: "Frozen reads recorded", running: "Reading", cancel_requested: "Stopping", succeeded: "All reads succeeded", failed: "Some reads failed; inspect evidence", cancelled: "Stopped; completed results preserved", interrupted: "Interrupted; no automatic rerun" };
  return <Space orientation="vertical" style={{ width: "100%" }}>
    <Alert title={labels[operation.state] || operation.state} type={operation.state === "succeeded" ? "success" : "warning"} showIcon />
    <Descriptions column={1} size="small" items={[
      { key: "id", label: zh ? "批次 ID" : "Batch ID", children: id },
      { key: "rpc", label: "RPC", children: plan.endpoint },
      { key: "expected", label: zh ? "预期 genesis" : "Expected genesis", children: plan.expected_genesis_hash },
      { key: "observed", label: zh ? "已核验 genesis" : "Verified genesis", children: observed || "—" },
      { key: "commitment", label: "Commitment", children: plan.commitment },
      { key: "asset", label: zh ? "资产" : "Asset", children: plan.asset.kind === "sol" ? "SOL" : plan.asset.mint },
      { key: "mint", label: zh ? "Mint 元数据" : "Mint metadata", children: metadata ? `${metadata.program}; decimals=${metadata.decimals}; slot=${metadata.slot}` : "—" },
    ]} />
    <Typography.Text type="secondary">{zh ? "每项保留独立 slot，结果不代表同一时刻的快照。SPL/Token-2022 显示公开 token amount，不能据此判断可转出数量或隐藏余额。" : "Each read has its own slot, rather than a single atomic snapshot. SPL/Token-2022 values reflect public token amounts, not spendable or confidential balances."}</Typography.Text>
    {(error || operation.error?.message) && <Alert type="error" title={error || operation.error.message} />}
    {plan.asset.kind === "spl" && children[0]?.error && <Alert type="error" title={`Mint #${children[0].id}: ${children[0].error.message}`} />}
    <Space wrap>
      {["prepared", "running", "cancel_requested"].includes(operation.state) && <Button onClick={cancel} loading={busy}>{zh ? "停止查询" : "Stop reads"}</Button>}
      <Button onClick={() => downloadCsv(`solana-batch-${id}.csv`, [["batch_id", "operation_id", "address", "state", "amount", "display_value", "slot", "genesis_hash", "account_count", "program", "error"], ...rows.map((row) => [id, row.operation_id, row.address, row.state, row.raw_value ?? "", row.display_value ?? "", row.slot ?? "", row.genesis_hash ?? "", row.account_count ?? "", row.program ?? "", row.error?.message || ""])])}>{zh ? "导出当前记录 CSV" : "Export current records as CSV"}</Button>
    </Space>
    <Table rowKey="operation_id" size="small" dataSource={rows} pagination={{ pageSize: 10 }} scroll={{ x: "max-content" }} columns={[
      { title: "ID", dataIndex: "operation_id" }, { title: zh ? "地址" : "Address", dataIndex: "address" }, { title: zh ? "状态" : "State", dataIndex: "state" },
      { title: zh ? "余额" : "Balance", render: (_, row) => row.display_value == null ? "—" : `${row.display_value} ${plan.asset.kind === "sol" ? "SOL" : "SPL"}` },
      { title: zh ? "原始数量" : "Raw amount", dataIndex: "raw_value", render: (value) => value ?? "—" }, { title: "Slot", dataIndex: "slot" },
      { title: zh ? "账户数" : "Accounts", dataIndex: "account_count" }, { title: zh ? "错误" : "Error", render: (_, row) => row.error?.message || "—" },
    ]} />
  </Space>;
}
