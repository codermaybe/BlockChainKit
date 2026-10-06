import { useEffect, useRef, useState } from "react";
import { Alert, Button, Descriptions, Space, Typography } from "antd";
import { executeEvmWrite, formatNativeUnits, getOperation, reconcileEvmWrite, waitForOperation } from "../../native/client.js";
import { useI18n } from "../../lib/i18n.jsx";

export default function WriteOperationPanel({ operation, onChange, active = true }) {
  const { locale } = useI18n();
  const zh = locale === "zh";
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const view = useRef(null);
  useEffect(() => {
    const controller = new AbortController();
    view.current = controller;
    if (!active) controller.abort();
    setBusy(false);
    return () => controller.abort();
  }, [active, operation?.id]);
  if (!operation) return null;
  const plan = operation.plan_snapshot;
  const tx = plan.transaction;
  const intent = plan.intent;
  const labels = zh
    ? { prepared: "待确认的固定交易计划", running: "正在核验并签名", broadcasting: "正在提交交易", submitted: "已提交，回执待核对", indeterminate: "结果不确定，请核对回执", succeeded: "链上执行成功", failed: "执行失败", cancelled: "已取消", interrupted: "已中断，请重新准备" }
    : { prepared: "Frozen transaction plan awaiting authorization", running: "Validating and signing", broadcasting: "Submitting transaction", submitted: "Submitted; check the receipt", indeterminate: "Outcome indeterminate; check the receipt", succeeded: "Execution succeeded", failed: "Execution failed", cancelled: "Cancelled", interrupted: "Interrupted; prepare a new operation" };
  const run = async (action) => {
    const signal = view.current.signal;
    if (signal.aborted) return;
    setBusy(true); setError("");
    try {
      const record = await action();
      if (signal.aborted) return;
      onChange(record);
      if (record.state === "running") {
        try {
          const current = await waitForOperation(record, { signal });
          if (!signal.aborted) onChange(current);
        } catch (cause) {
          if (signal.aborted) return;
          const current = await getOperation(record.id);
          if (signal.aborted) return;
          if (current) onChange(current);
          setError(cause?.message || "Native Core request failed");
        }
      }
    } catch (cause) { if (!signal.aborted) setError(cause?.message || "Native Core request failed"); }
    finally { if (!signal.aborted) setBusy(false); }
  };
  const items = [
    { key: "rpc", label: "RPC", children: plan.endpoint?.replace("__bk_session_credential__", "{credential}") },
    { key: "chain", label: zh ? "网络 ID" : "Network ID", children: String(tx.chain_id) },
    { key: "from", label: zh ? "发送地址" : "Sender", children: tx.from },
    { key: "to", label: zh ? "目标地址" : "Target", children: tx.to },
    { key: "value", label: zh ? "原生币数量" : "Native value", children: formatNativeUnits(tx.value) },
    { key: "nonce", label: "Nonce", children: String(tx.nonce) },
    { key: "gas", label: "Gas limit", children: String(tx.gas_limit) },
    { key: "fee", label: zh ? "最高单价" : "Maximum gas price", children: `${formatNativeUnits(tx.fees.max_fee_per_gas || tx.fees.gas_price, 9)} Gwei` },
    { key: "maximumFee", label: zh ? "手续费上限（原生币）" : "Maximum fee (native units)", children: formatNativeUnits((BigInt(tx.gas_limit) * BigInt(tx.fees.max_fee_per_gas || tx.fees.gas_price)).toString()) },
    { key: "expiry", label: zh ? "计划有效期" : "Quote valid until", children: plan.valid_until_ms ? new Date(plan.valid_until_ms).toLocaleString(zh ? "zh-CN" : "en-US") : "—" },
    { key: "intent", label: zh ? "执行意图" : "Intent", children: intent.kind === "contract_call" ? `${intent.function}(${intent.args.join(", ")})` : `${intent.to} · ${intent.amount}` },
  ];
  return <Space orientation="vertical" style={{ width: "100%" }}>
    <Alert showIcon type={operation.state === "succeeded" ? "success" : operation.state === "failed" ? "error" : "warning"} title={labels[operation.state] || operation.state} />
    <Descriptions size="small" column={1} items={items} />
    {operation.result?.value && <Typography.Text copyable>{operation.result.value}</Typography.Text>}
    {(error || operation.error?.message) && <Alert type="error" title={error || operation.error.message} />}
    {operation.state === "prepared" && plan.batch_request_id && <Alert type="info" title={zh ? "此子任务由固定批次统一授权，请查看父批次。" : "This child requires authorization through its frozen parent batch."} />}
    {operation.state === "prepared" && !plan.batch_request_id && <Button danger type="primary" loading={busy} onClick={() => run(() => executeEvmWrite(operation))}>{zh ? "确认此计划并广播" : "Authorize this plan and broadcast"}</Button>}
    {["submitted", "indeterminate"].includes(operation.state) && <Button loading={busy} onClick={() => run(() => reconcileEvmWrite(operation.id))}>{zh ? "核对链上回执" : "Check on-chain receipt"}</Button>}
  </Space>;
}
