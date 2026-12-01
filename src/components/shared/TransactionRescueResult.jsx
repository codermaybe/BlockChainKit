import { Alert, Button, Table } from "antd";
import { formatNativeUnits } from "../../native/client.js";
import { useI18n } from "../../lib/i18n.jsx";
import { useToolActive } from "../../state/ToolLifecycleContext.jsx";
import { useToolNavigation } from "../../state/ToolNavigationContext.jsx";
import { OperationLink } from "../../state/TaskCenterContext.jsx";
import { DataList, Mono, StateTag, StatusBanner, TechDetails } from "../kit/workspace.jsx";
import { transactionConnection, transactionDebugHandoff } from "./transactionDebugHandoff.js";

const TEXT = {
  zh: {
    contract_creation: "合约部署交易暂不支持加速或取消",
    blob: "Blob 交易（Type 3）暂不支持加速或取消",
    authorization: "7702 授权交易（Type 4）暂不支持加速或取消",
    unknown_envelope: "该交易类型暂不支持加速或取消",
    unsupported: "原交易暂不支持替换，请查看交易类型与接收地址",
    inspect: "查看原交易", errorDetails: "错误详情", transactionType: "交易类型",
  },
  en: {
    contract_creation: "Contract creation is not yet supported for speed-up or cancellation",
    blob: "Blob transactions (type 3) are not yet supported for speed-up or cancellation",
    authorization: "7702 authorization transactions (type 4) are not yet supported for speed-up or cancellation",
    unknown_envelope: "This transaction type is not yet supported for speed-up or cancellation",
    unsupported: "Replacement is not supported. Inspect the transaction type and recipient.",
    inspect: "Inspect original transaction", errorDetails: "Error details", transactionType: "Transaction type",
  },
};

function TransactionFacts({ transaction, zh }) {
  const tx = transaction;
  if (!tx) return null;
  return <div className="flex min-w-0 flex-col gap-3">
    <DataList items={[
      { key: "from", label: zh ? "发送地址" : "Sender", wide: true, children: <Mono copyable>{tx.from}</Mono> },
      { key: "to", label: zh ? "接收地址" : "Recipient", wide: true, children: <Mono copyable>{tx.to}</Mono> },
      { key: "nonce", label: "Nonce", children: <Mono>{tx.nonce}</Mono> },
      { key: "type", label: zh ? "交易类型" : "Transaction type", children: String(tx.envelope?.transaction_type ?? "—") },
      { key: "value", label: zh ? "原生币数量" : "Native value", children: formatNativeUnits(tx.value) },
      { key: "gas", label: "Gas limit", children: <Mono>{tx.gas_limit}</Mono> },
      tx.fees?.gas_price != null && { key: "price", label: "Gas price (Gwei)", children: formatNativeUnits(tx.fees.gas_price, 9) },
      tx.fees?.max_fee_per_gas != null && { key: "maxFee", label: "Max fee (Gwei)", children: formatNativeUnits(tx.fees.max_fee_per_gas, 9) },
      tx.fees?.max_priority_fee_per_gas != null && { key: "priority", label: "Priority fee (Gwei)", children: formatNativeUnits(tx.fees.max_priority_fee_per_gas, 9) },
      { key: "selector", label: "4-byte Selector", children: <Mono copyable={tx.input?.length >= 10}>{tx.input?.length >= 10 ? tx.input.slice(0, 10) : "—"}</Mono> },
      { key: "input", label: "Input / Calldata", wide: true, children: <div className="max-h-48 overflow-auto"><Mono copyable>{tx.input}</Mono></div> },
    ]} />
    {!!tx.envelope?.access_list?.length && <TechDetails summary={`Access list · ${tx.envelope.access_list.length}`}>
      {() => <pre className="whitespace-pre-wrap break-all text-xs">{JSON.stringify(tx.envelope.access_list, null, 2)}</pre>}
    </TechDetails>}
  </div>;
}

function CallEvidence({ title, evidence, zh }) {
  if (!evidence) return null;
  return <div className="flex min-w-0 flex-col gap-2 rounded-md border border-border p-3">
    <div className="flex items-center gap-2 text-xs"><span>{title}</span><StateTag tone={evidence.success ? "success" : "danger"}>{evidence.success ? (zh ? "成功" : "Succeeded") : (zh ? "失败" : "Failed")}</StateTag></div>
    {evidence.result != null && <div className="max-h-40 overflow-auto"><Mono copyable>{typeof evidence.result === "string" ? evidence.result : JSON.stringify(evidence.result)}</Mono></div>}
    {evidence.error && <Alert type="error" showIcon title={evidence.error.message || String(evidence.error)} />}
    {evidence.error?.detail && <TechDetails summary={zh ? "错误证据" : "Error evidence"}>{() => <pre className="whitespace-pre-wrap break-all text-xs">{JSON.stringify(evidence.error.detail, null, 2)}</pre>}</TechDetails>}
  </div>;
}

// Read-only evidence shared by the workspace and Operation Center. Navigation
// only fills another draft; no identity or execution authorization is carried.
export default function TransactionRescueResult({ operation, active: requestedActive = true, onSelectHash }) {
  const active = useToolActive(requestedActive);
  const { locale } = useI18n(); const zh = locale === "zh";
  const text = TEXT[locale] || TEXT.en;
  const { navigate } = useToolNavigation();
  const value = operation?.result?.transaction_rescue;
  if (!operation) return null;
  const source = value?.kind === "source" ? value.source : null;
  const preview = value?.kind === "preview" ? value.preview : null;
  const pool = value?.kind === "pool" ? value : null;
  const endpoint = operation.plan_snapshot?.endpoint?.replaceAll("__bk_session_credential__", "{credential}");
  const expectedNetwork = operation.observed_chain_id || operation.plan_snapshot?.expected_network;
  const query = operation.plan_snapshot?.method?.transaction_rescue?.query;
  const originalHash = source?.hash || preview?.source_hash || (query?.kind === "source" ? query.hash : null);
  const inspectionDraft = { kind: "transaction-inspection", hash: originalHash, endpoint, expectedNetwork };
  const canInspect = active && navigate && /^0x[\da-f]{64}$/i.test(originalHash || "") && transactionConnection(inspectionDraft);
  const unsupported = operation.error?.code === "unsupported" && query?.kind === "source";
  const failureDetail = operation.error?.detail?.kind === "unsupported_rescue_transaction" ? operation.error.detail : null;
  const failureTitle = unsupported ? text[failureDetail?.reason] || text.unsupported : operation.error?.message;
  const debugDraft = source && { kind: "transaction-debug", hash: source.hash, address: source.transaction.to, endpoint, expectedNetwork };
  const canDebug = active && navigate && debugDraft && transactionDebugHandoff(debugDraft);
  const observedAt = (source || preview || pool)?.observed_at_ms;
  return <div className="flex min-w-0 flex-col gap-3">
    <OperationLink id={operation.id} />
    {operation.error && <Alert type="error" showIcon title={failureTitle} />}
    {canInspect && <div><Button size="small" onClick={() => navigate("chain-data", inspectionDraft)}>{text.inspect}</Button></div>}
    {unsupported && <TechDetails summary={text.errorDetails}>{() => <pre className="m-0 max-h-48 overflow-auto whitespace-pre-wrap break-all text-xs">{JSON.stringify(operation.error, null, 2)}</pre>}</TechDetails>}
    {!value && !operation.error && <StatusBanner title={zh ? "正在读取节点证据" : "Reading node evidence"} />}
    <DataList items={[
      { key: "chain", label: "Chain ID", children: expectedNetwork || "—" },
      failureDetail && { key: "type", label: text.transactionType, children: `Type ${failureDetail.transaction_type}` },
      observedAt != null && { key: "time", label: zh ? "观察时间" : "Observed at", children: new Date(observedAt).toLocaleString(locale) },
      { key: "endpoint", label: "RPC", wide: true, children: <Mono>{endpoint}</Mono> },
    ]} />
    {source && <>
      <DataList items={[
        { key: "hash", label: zh ? "原交易哈希" : "Source transaction", wide: true, children: <Mono copyable>{source.hash}</Mono> },
        { key: "latest", label: "Latest nonce", children: source.latest_nonce },
        { key: "pending", label: "Pending nonce", children: source.pending_nonce },
        { key: "block", label: zh ? "观察区块" : "Observed block", children: source.block.number },
        { key: "blockHash", label: zh ? "区块哈希" : "Block hash", wide: true, children: <Mono copyable>{source.block.hash}</Mono> },
      ]} />
      <TransactionFacts transaction={source.transaction} zh={zh} />
      {navigate && <div className="flex flex-wrap gap-2">
        <Button size="small" disabled={!active || source.transaction.input === "0x"} onClick={() => navigate("abi", { kind: "abi-decode", data: source.transaction.input })}>{zh ? "送入 ABI 解码" : "Open in ABI decoder"}</Button>
        <Button size="small" disabled={!canDebug} onClick={() => navigate("contract", debugDraft)}>{zh ? "选择 ABI 分析交易" : "Analyze transaction with ABI"}</Button>
      </div>}
    </>}
    {pool && <>
      <DataList items={[
        { key: "address", label: zh ? "账户" : "Account", wide: true, children: <Mono copyable>{pool.address}</Mono> },
        { key: "latest", label: "Latest nonce", children: pool.latest_nonce ?? "—" },
        { key: "pending", label: "Pending nonce", children: pool.pending_nonce ?? "—" },
      ]} />
      {pool.truncated && <StatusBanner tone="warning" title={zh ? "候选数量已达上限，结果已截断。" : "The candidate limit was reached; results are truncated."} />}
      <Table size="small" rowKey="hash" dataSource={pool.transactions} pagination={{ pageSize: 8, hideOnSinglePage: true }} scroll={{ x: "max-content" }} locale={{ emptyText: zh ? "当前节点未返回候选；可直接输入已知哈希查询。" : "No candidates from this node. You can inspect a known hash directly." }} columns={[
        { key: "nonce", title: "Nonce", dataIndex: "nonce", render: value => <Mono>{value}</Mono> },
        { key: "queue", title: zh ? "队列" : "Queue", dataIndex: "queue" },
        { key: "hash", title: zh ? "交易哈希" : "Transaction", dataIndex: "hash", render: value => <Mono copyable={value} title={value}>{`${value.slice(0, 12)}…${value.slice(-8)}`}</Mono> },
        { key: "fees", title: "Max / Gas price (Gwei)", render: (_, row) => formatNativeUnits(row.fees?.max_fee_per_gas ?? row.fees?.gas_price, 9) },
        { key: "priority", title: "Priority (Gwei)", render: (_, row) => formatNativeUnits(row.fees?.max_priority_fee_per_gas, 9) },
        ...(onSelectHash ? [{ key: "select", title: "", render: (_, row) => <Button size="small" disabled={!active} onClick={() => onSelectHash(row.hash)}>{zh ? "选择哈希" : "Select hash"}</Button> }] : []),
      ]} />
    </>}
    {preview && <>
      <StateTag tone={preview.ready ? "success" : "warning"}>{preview.ready ? (zh ? "预览通过，可准备签名计划" : "Preview passed; preparation available") : (zh ? "预览未通过" : "Preview did not pass")}</StateTag>
      <DataList items={[
        { key: "action", label: zh ? "替换操作" : "Replacement action", children: preview.action === "cancel" ? (zh ? "0 原生币自转取消" : "Zero-value self-transfer") : (zh ? "同 Nonce 加速" : "Speed up") },
        { key: "hash", label: zh ? "原交易哈希" : "Source transaction", wide: true, children: <Mono copyable>{preview.source_hash}</Mono> },
        { key: "tag", label: zh ? "模拟区块" : "Simulation block", children: `${preview.block.tag}${preview.block.number != null ? ` · ${preview.block.number}` : ""}` },
        preview.block.hash && { key: "blockHash", label: zh ? "区块哈希" : "Block hash", wide: true, children: <Mono copyable>{preview.block.hash}</Mono> },
      ]} />
      <TransactionFacts transaction={preview.transaction} zh={zh} />
      <CallEvidence title="eth_call" evidence={preview.call} zh={zh} />
      <CallEvidence title="eth_estimateGas" evidence={preview.estimate} zh={zh} />
      {preview.validation_error && <Alert type="error" showIcon title={preview.validation_error.message} />}
    </>}
  </div>;
}
