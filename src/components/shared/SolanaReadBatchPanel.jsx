import { useToolActive } from "../../state/ToolLifecycleContext.jsx";
import { useEffect, useRef, useState } from "react";
import { Alert, Button, Table } from "antd";
import { cancelOperation, getSolanaReadBatch, watchSolanaReadBatch } from "../../native/client.js";
import { useI18n } from "../../lib/i18n.jsx";
import { downloadCsv, operationStateLabel, operationStateTone, shortHash } from "../../utils/presentation.js";
import { DataList, Mono, StateTag, StatusBanner, TechDetails } from "../kit/workspace.jsx";

export default function SolanaReadBatchPanel({ batch, active: requestedActive = true }) {
  const active = useToolActive(requestedActive);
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
    const signal = view.current.signal;
    if (!active || signal.aborted || busy) return; setBusy(true); setError("");
    try { await cancelOperation(id); if (!signal.aborted) { const next = await getSolanaReadBatch(id); if (!signal.aborted) update(next); } }
    catch (cause) { if (!signal.aborted) setError(cause.message); }
    finally { if (!signal.aborted) setBusy(false); }
  };
  const { operation, rows, children, metadata, observed_genesis_hash: observed } = snapshot;
  const plan = operation.plan_snapshot;
  const labels = zh ? { prepared: "查询待执行", running: "正在查询", cancel_requested: "正在停止", succeeded: "全部查询成功", failed: "查询有失败项，请查看证据", cancelled: "已停止，完成结果已保留", interrupted: "已中断，不会自动重跑" } : { prepared: "Query prepared", running: "Reading", cancel_requested: "Stopping", succeeded: "All reads succeeded", failed: "Some reads failed; inspect evidence", cancelled: "Stopped; completed results preserved", interrupted: "Interrupted; no automatic rerun" };
  const unit = plan.asset.kind === "sol" ? "SOL" : "SPL";
  const exportCsv = () => downloadCsv(`solana-batch-${id}.csv`, [["batch_id", "operation_id", "address", "state", "amount", "display_value", "slot", "genesis_hash", "account_count", "program", "error"], ...rows.map((row) => [id, row.operation_id, row.address, row.state, row.raw_value ?? "", row.display_value ?? "", row.slot ?? "", row.genesis_hash ?? "", row.account_count ?? "", row.program ?? "", row.error?.message || ""])]);
  return <div className="flex flex-col gap-4">
    <StatusBanner
      tone={operationStateTone(operation.state)}
      title={labels[operation.state] || operation.state}
      meta={`#${id} · ${plan.asset.kind === "sol" ? "SOL" : shortHash(plan.asset.mint)} · ${plan.commitment}`}
      actions={<>
        {["prepared", "running", "cancel_requested"].includes(operation.state) && <Button onClick={cancel} loading={busy}>{zh ? "停止查询" : "Stop reads"}</Button>}
        <Button onClick={exportCsv}>{zh ? "导出当前记录 CSV" : "Export current records as CSV"}</Button>
      </>}
    />
    {(error || operation.error?.message) && <Alert type="error" showIcon title={error || operation.error.message} />}
    {plan.asset.kind === "spl" && children[0]?.error && <Alert type="error" showIcon title={`Mint #${children[0].id}: ${children[0].error.message}`} />}
    <Table rowKey="operation_id" size="small" dataSource={rows} pagination={{ pageSize: 10, hideOnSinglePage: true, size: "small" }} scroll={{ x: "max-content" }} columns={[
      { title: "ID", dataIndex: "operation_id" },
      { title: zh ? "地址" : "Address", dataIndex: "address", render: (value) => <Mono copyable title={value}>{shortHash(value, 6, 6)}</Mono> },
      { title: zh ? "状态" : "State", dataIndex: "state", render: (state) => <StateTag tone={operationStateTone(state)}>{operationStateLabel(state, locale)}</StateTag> },
      { title: zh ? "余额" : "Balance", align: "right", render: (_, row) => row.display_value == null ? "—" : <Mono className="font-medium">{`${row.display_value} ${unit}`}</Mono> },
      { title: zh ? "原始数量" : "Raw amount", dataIndex: "raw_value", render: (value) => value == null ? "—" : <Mono className="text-muted-foreground">{value}</Mono> },
      { title: "Slot", dataIndex: "slot" },
      { title: zh ? "账户数" : "Accounts", dataIndex: "account_count" },
      { title: zh ? "错误" : "Error", render: (_, row) => row.error?.message ? <span className="text-xs text-destructive">{row.error.message}</span> : "—" },
    ]} />
    <TechDetails summary={zh ? "网络核验" : "Network verification"}>
      <p className="mb-3 text-xs text-muted-foreground">{zh ? "每项读取保留独立 slot。SPL/Token-2022 显示公开数量，不代表可转出数量或隐藏余额。" : "Each read retains its own slot. SPL/Token-2022 values are public token amounts, not spendable or confidential balances."}</p>
      <DataList items={[
        { key: "id", label: zh ? "批次 ID" : "Batch ID", children: id },
        { key: "commitment", label: "Commitment", children: plan.commitment },
        { key: "expected", label: zh ? "预期 genesis" : "Expected genesis", wide: true, children: <Mono>{plan.expected_genesis_hash}</Mono> },
        { key: "observed", label: zh ? "已核验 genesis" : "Verified genesis", wide: true, children: <Mono>{observed || "—"}</Mono> },
        { key: "asset", label: zh ? "资产" : "Asset", wide: true, children: plan.asset.kind === "sol" ? "SOL" : <Mono>{plan.asset.mint}</Mono> },
        { key: "mint", label: zh ? "Mint 元数据" : "Mint metadata", wide: true, children: metadata ? `${metadata.program}; decimals=${metadata.decimals}; slot=${metadata.slot}` : "—" },
        { key: "rpc", label: "RPC", wide: true, children: <Mono>{plan.endpoint}</Mono> },
      ]} />
    </TechDetails>
  </div>;
}
