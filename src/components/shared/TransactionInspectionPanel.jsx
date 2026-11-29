import { AddressName } from "./AddressInput.jsx";
import RpcConsoleLink from "./RpcConsoleLink.jsx";
import { Alert, Button } from "antd";
import { useI18n } from "../../lib/i18n.jsx";
import { useToolNavigation } from "../../state/ToolNavigationContext.jsx";
import { useToolActive } from "../../state/ToolLifecycleContext.jsx";
import { transactionDebugHandoff } from "./transactionDebugHandoff.js";
import { transactionRescueHandoff } from "./transactionRescueHandoff.js";
import { formatNativeUnits } from "../../native/client.js";
import ReceiptLogsPanel from "./ReceiptLogsPanel.jsx";
import { OperationLink } from "../../state/TaskCenterContext.jsx";
import { DataList, Mono, StateTag, StatusBanner, TechDetails } from "../kit/workspace.jsx";

const TEXT = {
  zh: { hash: "交易哈希", not_found: "未找到", pending: "待打包", mined: "已入块", from: "发送地址", to: "接收地址", creation: "创建合约", value: "金额（Wei）", block: "区块", execution: "执行结果", success: "成功", failed: "失败", noReceipt: "暂无回执", unknown: "回执未提供执行状态", absent: "当前节点未返回该交易", gas: "Gas 上限", gasUsed: "Gas 已用", gasPrice: "实际 Gas 价格（Wei）", details: "交易详情", contract: "创建的合约", unavailable: "交易结果不可用" },
  en: { hash: "Transaction hash", not_found: "Not found", pending: "Pending", mined: "Mined", from: "From", to: "To", creation: "Contract creation", value: "Value (Wei)", block: "Block", execution: "Execution", success: "Succeeded", failed: "Failed", noReceipt: "No receipt yet", unknown: "Receipt has no execution status", absent: "The current node did not return this transaction", gas: "Gas limit", gasUsed: "Gas used", gasPrice: "Effective gas price (Wei)", details: "Transaction details", contract: "Created contract", unavailable: "Transaction result unavailable" },
};

export default function TransactionInspectionPanel({ operation, symbol, active: requestedActive = true }) {
  const active = useToolActive(requestedActive);
  const { locale } = useI18n();
  const { navigate } = useToolNavigation();
  const text = TEXT[locale] || TEXT.en;
  const nativeSymbol = symbol || (locale === "zh" ? "原生币" : "native");
  const result = operation.result?.transaction_inspection;
  if (!operation.error && !result && ["prepared", "running", "cancel_requested"].includes(operation.state)) {
    return <StatusBanner tone="info" title={locale === "zh" ? "正在查询交易与回执" : "Reading the transaction and receipt"} actions={<OperationLink id={operation.id} />} />;
  }
  if (operation.error || !result) return <Alert type="error" showIcon title={operation.error?.message || text.unavailable} />;
  const tx = result.transaction;
  const receipt = result.receipt;
  const debugDraft = { kind: "transaction-debug", hash: result.hash, address: tx?.to || "", endpoint: operation.plan_snapshot?.endpoint, expectedNetwork: operation.observed_chain_id || operation.plan_snapshot?.expected_network };
  const canDebug = active && !!navigate && operation.state === "succeeded" && !operation.error && !!transactionDebugHandoff(debugDraft);
  const rescueDraft = { kind: "transaction-rescue", hash: result.hash, endpoint: operation.plan_snapshot?.endpoint, expectedNetwork: operation.observed_chain_id || operation.plan_snapshot?.expected_network };
  const canRescue = active && !!navigate && operation.state === "succeeded" && result.state === "pending" && !!tx?.to && !!transactionRescueHandoff(rescueDraft);
  const quantity = (raw, decimals) => raw == null ? "—" : formatNativeUnits(raw, decimals);
  const totalFee = receipt?.gas_used != null && receipt?.effective_gas_price != null
    ? (BigInt(receipt.gas_used) * BigInt(receipt.effective_gas_price)).toString() : null;
  return <div className="flex flex-col gap-4">
    <div className="flex items-center justify-between gap-2">
      <StateTag tone={result.state === "mined" ? "info" : "muted"}>{text[result.state] || result.state}</StateTag>
      <OperationLink id={operation.id} />
    </div>
    {result.state === "not_found" && <p className="m-0 text-xs text-muted-foreground">{text.absent}</p>}
    {canRescue && <div><Button size="small" onClick={() => navigate("transfer", rescueDraft)}>{locale === "zh" ? "处理卡单 / 加速 / 取消" : "Manage pending transaction"}</Button></div>}
    <DataList items={[
      { key: "hash", label: text.hash, wide: true, children: <Mono copyable>{result.hash}</Mono> },
      ...(tx ? [
        { key: "from", label: text.from, children: <><Mono copyable>{tx.from}</Mono><AddressName address={tx.from} chainId={operation.observed_chain_id} /></> },
        { key: "to", label: text.to, children: tx.to ? <><Mono copyable>{tx.to}</Mono><AddressName address={tx.to} chainId={operation.observed_chain_id} /></> : text.creation },
        { key: "value", label: text.value, children: <Mono>{tx.value}</Mono> },
        { key: "nativeValue", label: `${locale === "zh" ? "金额" : "Value"} (${nativeSymbol})`, children: quantity(tx.value, 18) },
        { key: "nonce", label: "Nonce", children: tx.nonce },
        { key: "block", label: text.block, children: tx.block_number ?? "—" },
        { key: "execution", label: text.execution, children: receipt?.execution_success == null ? (receipt ? text.unknown : text.noReceipt) : <StateTag tone={receipt.execution_success ? "success" : "danger"}>{receipt.execution_success ? text.success : text.failed}</StateTag> },
        { key: "gas", label: text.gas, children: tx.gas },
        { key: "gasUsed", label: text.gasUsed, children: receipt?.gas_used ?? "—" },
        { key: "gasPrice", label: text.gasPrice, children: receipt?.effective_gas_price ?? "—" },
        { key: "gasPriceGwei", label: "Effective Gas (Gwei)", children: quantity(receipt?.effective_gas_price, 9) },
        tx.max_fee_per_gas != null && { key: "maxFee", label: "Max Fee (Gwei)", children: quantity(tx.max_fee_per_gas, 9) },
        tx.max_priority_fee_per_gas != null && { key: "priorityFee", label: "Priority Fee (Gwei)", children: quantity(tx.max_priority_fee_per_gas, 9) },
        { key: "totalFee", label: `${locale === "zh" ? "执行 Gas 费" : "Execution gas fee"} (${nativeSymbol})`, children: quantity(totalFee, 18) },
      ] : []),
      ...(receipt?.contract_address ? [{ key: "contract", label: text.contract, children: <Mono copyable>{receipt.contract_address}</Mono> }] : []),
    ]} />
    {totalFee != null && <p className="m-0 text-xs text-muted-foreground">{locale === "zh" ? "Gas 已用 × 实际 Gas 单价；不含 Blob 费或链特有的 L1 数据费。" : "Gas used × effective gas price; excludes blob fees and chain-specific L1 data fees."}</p>}
    {tx?.input != null && <div className="flex flex-col gap-2">
      <DataList items={[
        { key: "selector", label: "4-byte Selector", children: !tx.to ? (locale === "zh" ? "创建合约字节码，无函数 selector" : "Creation bytecode; no function selector") : tx.input.length >= 10 ? <Mono copyable>{tx.input.slice(0, 10)}</Mono> : (locale === "zh" ? "不足 4 bytes" : "Fewer than 4 bytes") },
        { key: "input", label: `Input / Calldata · ${Math.max(0, (tx.input.length - 2) / 2)} bytes`, wide: true, children: <div className="max-h-48 overflow-auto"><Mono copyable>{tx.input}</Mono></div> },
      ]} />
      {navigate && <div className="flex flex-wrap gap-2">
        <Button size="small" disabled={!active || tx.input === "0x" || !tx.to} onClick={() => navigate("abi", { kind: "abi-decode", data: tx.input })}>{locale === "zh" ? "送入 ABI 解码" : "Open in ABI decoder"}</Button>
        <Button size="small" disabled={!canDebug} onClick={() => navigate("contract", debugDraft)}>{locale === "zh" ? "选择 ABI 分析交易" : "Analyze transaction with ABI"}</Button>
      </div>}
    </div>}
    {receipt && <TechDetails summary={`Receipt Logs${Array.isArray(receipt.logs) ? ` (${receipt.logs.length})` : ""}`}>{() => <ReceiptLogsPanel receipt={receipt} />}</TechDetails>}
    <RpcConsoleLink method="eth_getTransactionByHash" params={[result.hash]} operation={operation} />
    <TechDetails summary={text.details}>{() => <pre className="m-0 max-h-80 overflow-auto whitespace-pre-wrap break-all text-xs">{JSON.stringify(result, null, 2)}</pre>}</TechDetails>
  </div>;
}
