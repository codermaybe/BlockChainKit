import { useToolActive } from "../../state/ToolLifecycleContext.jsx";
import { useEffect, useRef, useState } from "react";
import { Alert, Button, Table } from "antd";
import { cancelOperation, getEvmReadBatch, watchEvmReadBatch } from "../../native/client.js";
import { useI18n } from "../../lib/i18n.jsx";
import DiagnosticRows from "./DiagnosticRows.jsx";
import { downloadCsv, operationStateLabel, operationStateTone } from "../../utils/presentation.js";
import { DataList, Hint, Mono, StateTag, StatusBanner, TechDetails } from "../kit/workspace.jsx";

export default function ReadBatchOperationPanel({ batch, active: requestedActive = true }) {
  const active = useToolActive(requestedActive);
  const { locale } = useI18n();
  const zh = locale === "zh";
  const [snapshot, setSnapshot] = useState(batch);
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  const view = useRef(null);
  const id = batch.operation.id;
  const update = (next) => setSnapshot((previous) => {
    if (previous.operation.last_event_seq > next.operation.last_event_seq || previous.children.some((child, index) => child.last_event_seq > next.children[index]?.last_event_seq)) return previous;
    return next;
  });
  useEffect(() => {
    const controller = new AbortController();
    view.current = controller;
    setBusy(false);
    if (!active) { controller.abort(); return; }
    const stop = watchEvmReadBatch({ operationId:id, onSnapshot: (next) => { if (!controller.signal.aborted) update(next); }, onError: (cause) => { if (!controller.signal.aborted) setError(cause.message); } });
    return () => { controller.abort(); stop(); };
  }, [active, id]);
  const cancel = async () => {
    const signal = view.current.signal;
    if (!active || signal.aborted || busy) return;
    setBusy(true); setError("");
    try {
      await cancelOperation(id);
      if (signal.aborted) return;
      const next = await getEvmReadBatch(id);
      if (!signal.aborted) update(next);
    } catch (cause) { if (!signal.aborted) setError(cause.message); }
    finally { if (!signal.aborted) setBusy(false); }
  };
  const { operation, rows, children, decimals, symbol, diagnostics, contract_rows: contractRows } = snapshot;
  const plan = operation.plan_snapshot;
  const labels = zh ? { prepared:"查询待执行",running:"查询中",cancel_requested:"正在停止查询",succeeded:"全部查询完成",failed:"部分任务未成功，请查看详情",cancelled:"查询已停止，完成结果已保留",interrupted:"查询已中断，不会自动重跑" }
    : { prepared:"Query prepared",running:"Reading",cancel_requested:"Stopping reads",succeeded:"All reads completed",failed:"Some tasks failed; inspect details",cancelled:"Stopped; completed results preserved",interrupted:"Interrupted; no automatic rerun" };
  const metadataErrors = plan.asset.kind === "erc20" ? children.slice(0,2).filter((child) => child.error) : [];
  const asset = contractRows ? `${plan.asset.contract} · ${plan.asset.function}` : diagnostics ? (plan.asset.kind === "network_data" ? (zh ? "网络 / Gas" : "Network / gas") : (zh ? "账户" : "Account")) : plan.asset.kind === "native" ? (zh ? "原生币" : "Native asset") : plan.asset.token;
  const visibleRows = contractRows || rows;
  const meta = diagnostics ? `#${operation.id} · ${asset}` : (zh ? `#${operation.id} · 共 ${visibleRows.length} 项；成功 ${visibleRows.filter((row) => row.state === "succeeded").length}` : `#${operation.id} · ${visibleRows.length} rows; ${visibleRows.filter((row) => row.state === "succeeded").length} succeeded`);
  const exportCsv = () => downloadCsv(`read-batch-${id}.csv`, contractRows
    ? [["batch_id","operation_id","row","contract","function","args","state","value","error"], ...contractRows.map(row => [id,row.operation_id,row.row_index,plan.asset.contract,plan.asset.function,JSON.stringify(row.args),row.state,row.value ?? "",row.error?.message || ""])]
    : [["batch_id","operation_id","address","state","raw_value","display_value","symbol","error"],...rows.map((row) => [id,row.operation_id,row.address,row.state,row.raw_value ?? "",row.display_value ?? "",symbol || "",row.error?.message || ""])]);
  const contractValue = value => {
    if (value == null) return "—";
    const content = () => <Mono className="inline-block max-w-96 whitespace-pre-wrap break-all" copyable>{value === "" ? '""' : value}</Mono>;
    return value.length > 512 ? <TechDetails summary={zh ? "展开返回值" : "Expand output"}>{content}</TechDetails> : content();
  };
  return <div className="flex flex-col gap-4">
    <StatusBanner
      tone={operationStateTone(operation.state)}
      title={labels[operation.state] || operation.state}
      meta={meta}
      actions={<>
        {["prepared","running","cancel_requested"].includes(operation.state) && <Button loading={busy} onClick={cancel}>{zh ? "停止查询" : "Stop reads"}</Button>}
        {!diagnostics && <Button onClick={exportCsv}>{zh ? "导出当前记录 CSV" : "Export current records as CSV"}</Button>}
      </>}
    />
    {diagnostics && plan.asset.kind === "account_inspection" && <p className="m-0 break-all font-mono text-xs text-muted-foreground">{plan.addresses.join(", ")}</p>}
    {decimals == null && plan.asset.kind === "erc20" && <Hint tone="warning">{zh ? "代币精度尚未取得，仅保留原始数值，不默认使用 18。" : "Token decimals unavailable. Raw values are preserved without assuming 18."}</Hint>}
    {metadataErrors.map((child) => <Alert key={child.id} type="error" showIcon title={`#${child.id} ${child.error.message}`} />)}
    {(error || operation.error?.message) && <Alert type="error" showIcon title={error || operation.error.message} />}
    {diagnostics ? <DiagnosticRows rows={diagnostics} /> : contractRows ? <Table rowKey="operation_id" dataSource={contractRows} size="small" pagination={{pageSize:10,hideOnSinglePage:true,size:"small"}} scroll={{x:"max-content"}} columns={[
      {title:zh ? "行" : "Row",dataIndex:"row_index"},
      {title:"ID",dataIndex:"operation_id"},
      {title:zh ? "参数" : "Arguments",dataIndex:"args",render:args => <Mono className="inline-block max-w-72 whitespace-pre-wrap break-all" copyable>{JSON.stringify(args)}</Mono>},
      {title:zh ? "状态" : "State",dataIndex:"state",render:state => <StateTag tone={operationStateTone(state)}>{operationStateLabel(state, locale)}</StateTag>},
      {title:zh ? "返回值" : "Output",dataIndex:"value",render:contractValue},
      {title:zh ? "错误" : "Error",render:(_,row) => row.error?.message ? <span className="text-xs text-destructive">{row.error.message}</span> : "—"},
    ]} /> : <Table rowKey="operation_id" dataSource={rows} size="small" pagination={{pageSize:10,hideOnSinglePage:true,size:"small"}} scroll={{x:"max-content"}} columns={[
      {title:"ID",dataIndex:"operation_id"},
      {title:zh ? "地址" : "Address",dataIndex:"address",render:(value) => <Mono copyable>{value}</Mono>},
      {title:zh ? "状态" : "State",dataIndex:"state",render:(state) => <StateTag tone={operationStateTone(state)}>{operationStateLabel(state, locale)}</StateTag>},
      {title:zh ? "余额" : "Balance",align:"right",render:(_,row) => row.display_value == null ? "—" : <Mono className="font-medium">{`${row.display_value} ${symbol || ""}`.trim()}</Mono>},
      {title:zh ? "原始数值" : "Raw value",dataIndex:"raw_value",render:(value) => value == null ? "—" : <Mono className="text-muted-foreground">{value}</Mono>},
      {title:zh ? "错误" : "Error",render:(_,row) => row.error?.message ? <span className="text-xs text-destructive">{row.error.message}</span> : "—"},
    ]} />}
    <TechDetails summary={zh ? "数据与连接" : "Data and connection"}>
      <p className="mb-3 text-xs text-muted-foreground">{zh ? "各项读取独立执行，不代表同一区块快照；费用建议不等于交易报价。" : "Reads are independent and may come from different blocks. Fee suggestions are not transaction quotes."}</p>
      <DataList items={[
        { key:"id",label:zh ? "批次 ID" : "Batch ID",children:operation.id },
        { key:"network",label:zh ? "预期网络 ID" : "Expected network",children:plan.expected_network },
        { key:"asset",label:contractRows ? (zh ? "合约 / 函数" : "Contract / function") : (zh ? "资产" : "Asset"),children:asset },
        { key:"concurrency",label:zh ? "并发上限" : "Concurrency limit",children:plan.concurrency },
        { key:"rpc",label:"RPC",wide:true,children:<Mono>{plan.endpoint.replace("__bk_session_credential__","{credential}")}</Mono> },
      ]} />
    </TechDetails>
  </div>;
}
