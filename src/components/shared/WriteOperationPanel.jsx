import TransactionReplacement from "./TransactionReplacement.jsx";
import { useToolActive } from "../../state/ToolLifecycleContext.jsx";
import { useToolNavigation } from "../../state/ToolNavigationContext.jsx";
import { transactionRescueHandoff } from "./transactionRescueHandoff.js";
import { useEffect, useRef, useState } from "react";
import { Alert, Button } from "antd";
import { executeEvmWrite, formatNativeUnits, getOperation, reconcileEvmWrite, startTransactionInspection, waitForOperation } from "../../native/client.js";
import { useOperationRefresh } from "../../hooks/useOperationRefresh.js";
import TransactionInspectionPanel from "./TransactionInspectionPanel.jsx";
import { OperationLink } from "../../state/TaskCenterContext.jsx";
import { useI18n } from "../../lib/i18n.jsx";
import { operationStateTone } from "../../utils/presentation.js";
import { DataList, Hint, Mono, StatusBanner, TechDetails } from "../kit/workspace.jsx";

export default function WriteOperationPanel({ operation, onChange, active: requestedActive = true }) {
  const active = useToolActive(requestedActive);
  const { locale } = useI18n();
  const { navigate } = useToolNavigation();
  const zh = locale === "zh";
  const [replacementAction, setReplacementAction] = useState(null);
  const [replacementOperation, setReplacementOperation] = useState(null);
  const [originalOperation, setOriginalOperation] = useState(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const view = useRef(null);
  const pendingAction = useRef(false);
  const [invalidatedId, setInvalidatedId] = useState(null);
  const hiddenId = useRef(null);
  const onChangeRef = useRef(onChange);
  onChangeRef.current = onChange;
  useEffect(() => {
    setReplacementAction(null);
    setReplacementOperation(null);
    setOriginalOperation(null);
  }, [operation?.id]);
  useEffect(() => {
    const controller = new AbortController();
    view.current = controller;
    pendingAction.current = false;
    if (!active) {
      controller.abort();
      hiddenId.current = operation?.id;
      setInvalidatedId(operation?.id);
    } else if (operation?.id && hiddenId.current === operation.id) {
      hiddenId.current = null;
      // Reopening reads the durable record; it never repeats authorization.
      (async () => {
        try {
          let current = await getOperation(operation.id);
          if (controller.signal.aborted || !current) return;
          onChangeRef.current?.(current);
          if (["running", "broadcasting", "cancel_requested"].includes(current.state)) {
            current = await waitForOperation(current, { signal: controller.signal });
            if (!controller.signal.aborted) onChangeRef.current?.(current);
          }
        } catch (cause) {
          if (controller.signal.aborted) return;
          if (cause.operation) onChangeRef.current?.(cause.operation);
          setError(cause?.message || "Native Core request failed");
        }
      })();
    }
    setBusy(false);
    return () => controller.abort();
  }, [active, operation?.id]);
  useOperationRefresh(originalOperation, active, setOriginalOperation, cause => setError(cause.message));
  if (!operation) return null;
  const plan = operation.plan_snapshot;
  const tx = plan.transaction;
  const intent = plan.intent;
  const isRevocation = intent.kind === "revoke_delegation";
  const revocation = operation.result?.revocation;
  const transactionHash = revocation?.transaction_hash || (operation.result?.kind !== "delegation_revocation" ? operation.result?.value : null);
  const labels = zh
    ? { prepared: "交易待确认", running: "正在核验并签名", broadcasting: "正在提交交易", submitted: "已提交，回执待核对", indeterminate: "结果不确定，请核对回执", succeeded: "链上执行成功", failed: "执行失败", cancelled: "已取消", interrupted: "已中断，请重新准备" }
    : { prepared: "Transaction awaiting confirmation", running: "Validating and signing", broadcasting: "Submitting transaction", submitted: "Submitted; check the receipt", indeterminate: "Outcome indeterminate; check the receipt", succeeded: "Execution succeeded", failed: "Execution failed", cancelled: "Cancelled", interrupted: "Interrupted; prepare a new operation" };
  const run = async (action) => {
    const signal = view.current.signal;
    if (signal.aborted || pendingAction.current) return;
    pendingAction.current = true;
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
    finally { if (!signal.aborted) { pendingAction.current = false; setBusy(false); } }
  };
  const gasPrice = tx.fees.max_fee_per_gas || tx.fees.gas_price;
  const canAuthorize = active && invalidatedId !== operation.id && operation.state === "prepared" && !plan.batch_request_id;
  const canReconcile = ["submitted", "indeterminate"].includes(operation.state);
  const canReplace = active && canReconcile && !isRevocation && !plan.batch_request_id;
  const replacement = tx.replacement;
  const rescueDraft = { kind: "transaction-rescue", hash: transactionHash, endpoint: plan.endpoint, expectedNetwork: tx.chain_id };
  const openReplacement = (action) => {
    if (!active || busy) return;
    if (navigate && transactionRescueHandoff(rescueDraft)) navigate("transfer", { ...rescueDraft, action });
    else setReplacementAction(action);
  };
  const inspectOriginal = async () => {
    const signal = view.current.signal;
    if (!active || signal.aborted || pendingAction.current) return;
    pendingAction.current = true; setBusy(true); setError("");
    try {
      const record = await startTransactionInspection({ endpoint: plan.endpoint.replaceAll("__bk_session_credential__", "{credential}"), expectedNetwork: tx.chain_id, hash: replacement.transaction_hash }, { signal });
      if (signal.aborted) return;
      setOriginalOperation(record);
      const next = await waitForOperation(record, { signal });
      if (!signal.aborted) setOriginalOperation(next);
    } catch (cause) {
      if (!signal.aborted) {
        if (cause.operation) setOriginalOperation(cause.operation);
        setError(cause.message);
      }
    } finally { if (!signal.aborted) { pendingAction.current = false; setBusy(false); } }
  };
  const items = [
    { key: "from", label: zh ? "发送地址" : "Sender", children: <Mono copyable>{tx.from}</Mono> },
    { key: "to", label: zh ? "目标地址" : "Target", children: <Mono copyable>{tx.to}</Mono> },
    { key: "value", label: zh ? "原生币数量" : "Native value", children: formatNativeUnits(tx.value) },
    { key: "maximumFee", label: zh ? "手续费上限（原生币）" : "Maximum fee (native units)", children: formatNativeUnits((BigInt(tx.gas_limit) * BigInt(gasPrice)).toString()) },
    { key: "fee", label: zh ? "最高单价" : "Maximum gas price", children: `${formatNativeUnits(gasPrice, 9)} Gwei` },
    tx.fees.max_priority_fee_per_gas && { key: "priority", label: zh ? "优先费上限" : "Maximum priority fee", children: `${formatNativeUnits(tx.fees.max_priority_fee_per_gas, 9)} Gwei` },
    { key: "gas", label: "Gas limit · Nonce", children: `${tx.gas_limit} · ${tx.nonce}` },
    tx.envelope && { key: "envelope", label: zh ? "交易类型 / Access list" : "Type / Access list", children: `${tx.envelope.transaction_type} · ${tx.envelope.access_list.length}` },
    intent.kind === "contract_call" && { key: "intent", label: zh ? "执行意图" : "Intent", wide: true, children: <Mono>{`${intent.function}(${intent.args.join(", ")})`}</Mono> },
    replacement && { key: "replacement", label: zh ? "替换意图" : "Replacement intent", wide: true, children: <div className="flex flex-wrap items-center gap-2"><span>{replacement.action === "cancel" ? (zh ? "0 原生币自转取消" : "Zero-value self-transfer") : (zh ? "同 Nonce 加速" : "Speed-up")}</span><OperationLink id={replacement.source_operation_id} /></div> },
    replacement && { key: "sourceHash", label: zh ? "原交易哈希" : "Original transaction hash", wide: true, children: <Mono copyable>{replacement.transaction_hash}</Mono> },
    { key: "expiry", label: zh ? "计划有效期" : "Quote valid until", children: plan.valid_until_ms ? new Date(plan.valid_until_ms).toLocaleString(zh ? "zh-CN" : "en-US") : "—" },
  ];
  return <div className="flex flex-col gap-4">
    <StatusBanner
      tone={operationStateTone(operation.state)}
      title={isRevocation && operation.state === "succeeded" ? (zh ? "回执区块委托已清除" : "Delegation cleared at receipt block") : labels[operation.state] || operation.state}
      meta={`#${operation.id}`}
      actions={<>
        {canAuthorize && <Button danger type="primary" loading={busy} onClick={() => run(() => executeEvmWrite(operation))}>{zh ? "确认并广播" : "Confirm and broadcast"}</Button>}
        {canReconcile && <Button loading={busy} onClick={() => run(() => reconcileEvmWrite(operation.id))}>{zh ? "核对链上回执" : "Check on-chain receipt"}</Button>}
      </>}
    />
    {operation.state === "prepared" && invalidatedId === operation.id && <Hint>{zh ? "页面已切换，请重新准备交易计划。" : "This confirmation expired when the view was hidden. Prepare a new plan."}</Hint>}
    {canAuthorize && <Hint tone="warning">{zh ? "确认后交易会签名并广播到链上，已广播的交易无法撤回。" : "Authorizing signs and broadcasts on-chain. Broadcast transactions cannot be recalled."}</Hint>}
    {operation.state === "prepared" && plan.batch_request_id && <Hint>{zh ? "此子任务由批次统一授权，请查看父批次。" : "This child requires authorization through its parent batch."}</Hint>}
    {(error || operation.error?.message) && <Alert type="error" showIcon title={error || operation.error.message} />}
    {transactionHash && <div className="flex min-w-0 items-center gap-2 rounded-md bg-muted px-3 py-2 text-xs">
      <span className="shrink-0 text-muted-foreground">{zh ? "交易哈希" : "Tx hash"}</span>
      <Mono copyable>{transactionHash}</Mono>
    </div>}
    {isRevocation && <DataList items={[
      { key: "action", label: zh ? "操作" : "Action", children: zh ? "撤销账户委托（账户自付 Gas）" : "Revoke delegation (self-funded)" },
      { key: "delegate", label: zh ? "原委托目标" : "Previous delegate", children: <Mono copyable>{tx.revocation?.previous_delegate}</Mono> },
      { key: "authorizationNonce", label: zh ? "授权 Nonce" : "Authorization nonce", children: tx.revocation?.authorization_nonce },
    ]} />}
    {revocation && <DataList items={[
      { key: "execution", label: zh ? "交易执行" : "Transaction execution", children: revocation.execution_success ? (zh ? "成功" : "Succeeded") : (zh ? "回滚" : "Reverted") },
      { key: "block", label: zh ? "核对区块" : "Receipt block", children: <Mono>{revocation.receipt_block_number}</Mono> },
      { key: "delegation", label: zh ? "区块结束时委托" : "Delegation at block end", children: revocation.verification_error || !revocation.delegation ? (zh ? "待核对" : "Unverified") : revocation.delegation.state.kind === "empty" ? (zh ? "已清除" : "Cleared") : (zh ? "代码仍非空" : "Code remains") },
    ]} />}
    {revocation?.verification_error && <Alert type="error" showIcon title={revocation.verification_error.message} />}
    <DataList items={items} />
    {replacement && <Hint tone="warning">{zh ? "此交易与原交易竞争相同 Nonce。发起取消不代表原交易已取消，请分别核对回执。" : "This transaction competes with the original nonce. A cancellation attempt does not prove cancellation; check both receipts."}</Hint>}
    {replacement?.transaction_hash && <div><Button disabled={!active || busy} onClick={inspectOriginal}>{zh ? "核对原交易状态 / 回执" : "Check original transaction / receipt"}</Button></div>}
    {originalOperation && <div className="rounded-md border border-border p-3"><p className="mt-0 text-xs font-semibold">{zh ? "原交易状态与回执" : "Original transaction and receipt"}</p><TransactionInspectionPanel operation={originalOperation} active={active} /></div>}
    {canReplace && !replacementAction && <div className="flex flex-wrap gap-2">
      <Button disabled={busy} onClick={() => openReplacement("speed_up")}>{zh ? "同 Nonce 加速" : "Speed up with same nonce"}</Button>
      <Button disabled={busy} onClick={() => openReplacement("cancel")}>{zh ? "0 原生币自转取消" : "Cancel with self-transfer"}</Button>
    </div>}
    {replacementAction && canReplace && <TransactionReplacement key={`${operation.id}:${replacementAction}`} operation={operation} action={replacementAction} active={active}
      onPrepared={setReplacementOperation} onClose={() => { setReplacementAction(null); setReplacementOperation(null); }}
      onInvalidate={() => setReplacementOperation((current) => current?.state === "prepared" ? null : current)} />}
    {replacementOperation && <WriteOperationPanel operation={replacementOperation} active={active} onChange={setReplacementOperation} />}

    <TechDetails summary={zh ? "交易详情" : "Transaction details"}>
      {isRevocation && <p className="mb-3 text-xs text-muted-foreground">{zh ? "Gas 仅按协议固有消耗计算，未模拟执行或确认链支持。委托核对反映回执区块结束时的状态。" : "Gas uses protocol intrinsic cost only; execution and chain support are not simulated. Delegation reflects state at the end of the receipt block."}</p>}
      <DataList items={[
        { key: "data", label: "Data", wide: true, children: <Mono copyable>{tx.input}</Mono> },
        { key: "rpc", label: "RPC", wide: true, children: <Mono>{plan.endpoint?.replace("__bk_session_credential__", "{credential}")}</Mono> },
        { key: "chain", label: zh ? "网络 ID" : "Network ID", children: String(tx.chain_id) },
      ]} />
      {!!tx.envelope?.access_list?.length && <TechDetails summary="Access list">{() => <pre className="max-h-64 overflow-auto whitespace-pre-wrap break-all text-xs">{JSON.stringify(tx.envelope.access_list, null, 2)}</pre>}</TechDetails>}
    </TechDetails>
  </div>;
}
