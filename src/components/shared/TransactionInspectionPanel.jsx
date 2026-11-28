import { Alert } from "antd";
import { useI18n } from "../../lib/i18n.jsx";
import { OperationLink } from "../../state/TaskCenterContext.jsx";
import { DataList, Mono, StateTag, StatusBanner, TechDetails } from "../kit/workspace.jsx";

const TEXT = {
  zh: { hash: "交易哈希", not_found: "未找到", pending: "待打包", mined: "已入块", from: "发送地址", to: "接收地址", creation: "创建合约", value: "金额（Wei）", block: "区块", execution: "执行结果", success: "成功", failed: "失败", noReceipt: "暂无回执", unknown: "回执未提供执行状态", absent: "当前节点未返回该交易", gas: "Gas 上限", gasUsed: "Gas 已用", gasPrice: "实际 Gas 价格（Wei）", details: "交易详情", contract: "创建的合约", unavailable: "交易结果不可用" },
  en: { hash: "Transaction hash", not_found: "Not found", pending: "Pending", mined: "Mined", from: "From", to: "To", creation: "Contract creation", value: "Value (Wei)", block: "Block", execution: "Execution", success: "Succeeded", failed: "Failed", noReceipt: "No receipt yet", unknown: "Receipt has no execution status", absent: "The current node did not return this transaction", gas: "Gas limit", gasUsed: "Gas used", gasPrice: "Effective gas price (Wei)", details: "Transaction details", contract: "Created contract", unavailable: "Transaction result unavailable" },
};

export default function TransactionInspectionPanel({ operation }) {
  const { locale } = useI18n();
  const text = TEXT[locale] || TEXT.en;
  const result = operation.result?.transaction_inspection;
  if (!operation.error && !result && ["prepared", "running", "cancel_requested"].includes(operation.state)) {
    return <StatusBanner tone="info" title={locale === "zh" ? "正在查询交易与回执" : "Reading the transaction and receipt"} actions={<OperationLink id={operation.id} />} />;
  }
  if (operation.error || !result) return <Alert type="error" showIcon title={operation.error?.message || text.unavailable} />;
  const tx = result.transaction;
  const receipt = result.receipt;
  return <div className="flex flex-col gap-4">
    <div className="flex items-center justify-between gap-2">
      <StateTag tone={result.state === "mined" ? "info" : "muted"}>{text[result.state] || result.state}</StateTag>
      <OperationLink id={operation.id} />
    </div>
    {result.state === "not_found" && <p className="m-0 text-xs text-muted-foreground">{text.absent}</p>}
    <DataList items={[
      { key: "hash", label: text.hash, wide: true, children: <Mono copyable>{result.hash}</Mono> },
      ...(tx ? [
        { key: "from", label: text.from, children: <Mono copyable>{tx.from}</Mono> },
        { key: "to", label: text.to, children: tx.to ? <Mono copyable>{tx.to}</Mono> : text.creation },
        { key: "value", label: text.value, children: <Mono>{tx.value}</Mono> },
        { key: "nonce", label: "Nonce", children: tx.nonce },
        { key: "block", label: text.block, children: tx.block_number ?? "—" },
        { key: "execution", label: text.execution, children: receipt?.execution_success == null ? (receipt ? text.unknown : text.noReceipt) : <StateTag tone={receipt.execution_success ? "success" : "danger"}>{receipt.execution_success ? text.success : text.failed}</StateTag> },
        { key: "gas", label: text.gas, children: tx.gas },
        { key: "gasUsed", label: text.gasUsed, children: receipt?.gas_used ?? "—" },
        { key: "gasPrice", label: text.gasPrice, children: receipt?.effective_gas_price ?? "—" },
      ] : []),
      ...(receipt?.contract_address ? [{ key: "contract", label: text.contract, children: <Mono copyable>{receipt.contract_address}</Mono> }] : []),
    ]} />
    <TechDetails summary={text.details}>{() => <pre className="m-0 max-h-80 overflow-auto whitespace-pre-wrap break-all text-xs">{JSON.stringify(result, null, 2)}</pre>}</TechDetails>
  </div>;
}
