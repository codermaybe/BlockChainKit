import { useToolHandoff } from "../../../../hooks/useToolHandoff.js";
import { useToolActive } from "../../../../state/ToolLifecycleContext.jsx";
import { useToolNavigation } from "../../../../state/ToolNavigationContext.jsx";
import { useOperationRefresh } from "../../../../hooks/useOperationRefresh.js";
import { useEffect, useRef, useState } from "react";
import { Alert, Button, Input, InputNumber, Segmented, Select } from "antd";
import { startEvmDiagnostics, startPendingTransactions, startTransactionInspection, waitForOperation } from "../../../../native/client.js";
import { useChainRpc } from "../../../../hooks/useChainRpc.js";
import { useI18n } from "../../../../lib/i18n.jsx";
import ChainRpcSelector from "../../../shared/ChainRpcSelector.jsx";
import ReadBatchOperationPanel from "../../../shared/ReadBatchOperationPanel.jsx";
import PendingTransactionsPanel from "../../../shared/PendingTransactionsPanel.jsx";
import TransactionInspectionPanel from "../../../shared/TransactionInspectionPanel.jsx";
import DelegationInspectionPanel from "../../../shared/DelegationInspectionPanel.jsx";
import AccountStoragePanel from "../../../shared/AccountStoragePanel.jsx";
import { ToolActivityProvider } from "../../../../state/ToolLifecycleContext.jsx";
import { AdvancedOptions, Field, FormPanel, FormSection, ResultPanel, ToolLayout } from "../../../kit/workspace.jsx";

const TEXT = {
  zh: { network: "网络", transaction: "交易", pending: "交易池", mode: "查询类型", queryNetwork: "创建网络查询", queryTransaction: "查询交易", start: "开始监听", hash: "交易哈希", duration: "监听时长", limit: "最多哈希数", interval: "轮询间隔", options: "监听选项", scope: "仅观察当前 RPC 节点；需要节点支持待处理交易过滤器。", networkResult: "网络数据", transactionResult: "交易与回执", pendingResult: "待处理交易", empty: "暂无结果", seconds: "秒", existing: "已有监听任务，可在结果区停止。" },
  en: { network: "Network", transaction: "Transaction", pending: "Pending pool", mode: "Query type", queryNetwork: "Start network queries", queryTransaction: "Inspect transaction", start: "Start observation", hash: "Transaction hash", duration: "Duration", limit: "Maximum hashes", interval: "Poll interval", options: "Observation options", scope: "Observes the current RPC node; pending transaction filters must be supported.", networkResult: "Network data", transactionResult: "Transaction and receipt", pendingResult: "Pending transactions", empty: "No results yet", seconds: "s", existing: "An observation is active. Stop it in the results panel." },
};
const ACTIVE = new Set(["prepared", "running", "cancel_requested"]);

export default function EthereumBasicData({ active: requestedActive = true }) {
  const active = useToolActive(requestedActive);
  const { request } = useToolNavigation();
  const appliedHandoff = useRef(null);
  const { locale } = useI18n();
  const text = TEXT[locale] || TEXT.en;
  const chain = useChainRpc();
  const [mode, setMode] = useState("network");
  const [visited, setVisited] = useState([]);
  useEffect(() => {
    if (!active || request?.payload?.kind !== "account-storage" || appliedHandoff.current === request.token) return;
    appliedHandoff.current = request.token;
    setMode("storage"); setVisited(current => current.includes("storage") ? current : [...current, "storage"]);
  }, [active, request]);
  const [hash, setHash] = useState("");
  const [duration, setDuration] = useState(60000);
  const [maxHashes, setMaxHashes] = useState(200);
  const [interval, setIntervalMs] = useState(3000);
  const [batch, setBatch] = useState(null);
  const [transaction, setTransaction] = useState(null);
  const [observation, setObservation] = useState(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const view = useRef(null);
  useEffect(() => {
    const controller = new AbortController();
    view.current = { controller, pending: false };
    setBusy(false);
    if (!active) controller.abort();
    return () => { controller.abort(); view.current?.controller.abort(); };
  }, [chain.chainKey, chain.rpc, active]);
  useEffect(() => { setBatch(null); setTransaction(null); setObservation(null); setError(""); }, [chain.chainKey, chain.rpc]);
  useOperationRefresh(transaction, active && mode === "transaction", setTransaction, cause => setError(cause.message));
  const invalidate = () => {
    view.current?.controller.abort();
    view.current = { controller: new AbortController(), pending: false };
    setBusy(false); setError("");
  };
  const activeObservation = observation && ACTIVE.has(observation.operation.state);
  const start = async (nextMode = mode, nextHash = hash) => {
    const current = view.current;
    if (!active || !current || current.controller.signal.aborted || current.pending || (nextMode === "pending" && activeObservation)) return;
    current.pending = true;
    const { signal } = current.controller;
    setBusy(true); setError("");
    if (nextMode === "network") setBatch(null);
    if (nextMode === "transaction") setTransaction(null);
    try {
      const connection = { endpoint: chain.rpc, expectedNetwork: chain.chainId };
      if (nextMode === "network") {
        const next = await startEvmDiagnostics(connection);
        if (!signal.aborted) setBatch(next);
      } else if (nextMode === "transaction") {
        const operation = await startTransactionInspection({ ...connection, hash: nextHash.trim() });
        if (signal.aborted) return;
        setTransaction(operation);
        const next = await waitForOperation(operation, { signal });
        if (!signal.aborted) setTransaction(next);
      } else {
        const next = await startPendingTransactions({ ...connection, pollIntervalMs: interval, maxDurationMs: duration, maxHashes });
        if (!signal.aborted) setObservation(next);
      }
    } catch (cause) {
      if (!signal.aborted) {
        setError(cause.message);
        if (nextMode === "transaction" && cause.operation) setTransaction(cause.operation);
      }
    } finally { current.pending = false; if (!signal.aborted) setBusy(false); }
  };
  useToolHandoff("transaction-inspection", active, payload => {
    invalidate(); setMode("transaction"); setHash(payload.hash); setTransaction(null);
    if (payload.run) void start("transaction", payload.hash);
  });
  useToolHandoff("account-delegation", active, () => {
    invalidate(); setMode("delegation"); setVisited(current => current.includes("delegation") ? current : [...current, "delegation"]);
  });
  const inspect = (value) => {
    invalidate(); setMode("transaction"); setHash(value); setTransaction(null);
    void start("transaction", value);
  };
  const extraMode = mode === "delegation" || mode === "storage";
  const empty = mode === "network" ? !batch : mode === "transaction" ? !transaction : !observation;
  const options = ["network", "transaction", "pending", "delegation", "storage"].map(value => ({ value, label: text[value] || (value === "delegation" ? (locale === "zh" ? "账户委托 / 7702" : "Delegation / 7702") : "Code / Storage") }));
  return <div className="tool-workspace">
    <div className="shrink-0 overflow-x-auto"><Segmented aria-label={text.mode} value={mode} options={options} onChange={value => { invalidate(); setMode(value); setVisited(current => current.includes(value) ? current : [...current, value]); }} /></div>
    <div hidden={extraMode} className="min-h-0 flex-1"><ToolActivityProvider active={active && !extraMode}><ToolLayout
    form={<FormPanel footer={<>
      {error && !(mode === "transaction" && transaction?.error) && <Alert type="error" showIcon title={error} />}
      <Button type="primary" block loading={busy} disabled={mode === "pending" && !!activeObservation} onClick={() => start()}>
        {mode === "network" ? text.queryNetwork : mode === "transaction" ? text.queryTransaction : text.start}
      </Button>
      {mode === "pending" && activeObservation && <p className="m-0 text-xs text-muted-foreground">{text.existing}</p>}
    </>}>
      <FormSection title={text.network}><ChainRpcSelector {...chain} disabled={busy} /></FormSection>
      <FormSection title={text.mode}>
        {mode === "transaction" && <Field label={text.hash} htmlFor="transaction-hash">
          <Input id="transaction-hash" className="font-mono" value={hash} placeholder="0x…" maxLength={66} onChange={(event) => { invalidate(); setHash(event.target.value); setTransaction(null); }} onPressEnter={(event) => { if (!event.nativeEvent?.isComposing) void start(); }} />
        </Field>}
        {mode === "pending" && <>
          <p className="m-0 text-xs text-muted-foreground">{text.scope}</p>
          <AdvancedOptions title={text.options} summary={`${duration / 1000} ${text.seconds} · ${maxHashes}`}>
            <div className="flex flex-col gap-3">
              <Field label={text.duration}><Select aria-label={text.duration} className="w-full" value={duration} disabled={busy || !!activeObservation} options={[30000, 60000, 300000].map(value => ({ value, label: `${value / 1000} ${text.seconds}` }))} onChange={setDuration} /></Field>
              <Field label={text.limit}><InputNumber aria-label={text.limit} className="!w-full" min={1} max={1000} precision={0} value={maxHashes} disabled={busy || !!activeObservation} onChange={(value) => setMaxHashes(value ?? 200)} /></Field>
              <Field label={text.interval}><Select aria-label={text.interval} className="w-full" value={interval} disabled={busy || !!activeObservation} options={[1000, 3000, 5000, 10000].map(value => ({ value, label: `${value / 1000} ${text.seconds}` }))} onChange={setIntervalMs} /></Field>
            </div>
          </AdvancedOptions>
        </>}
      </FormSection>
    </FormPanel>}
    result={<ResultPanel title={text[`${mode}Result`]} empty={empty} emptyText={text.empty}>
      {mode === "network" && batch && <ReadBatchOperationPanel active={active} key={batch.operation.id} batch={batch} />}
      {mode === "transaction" && transaction && <TransactionInspectionPanel operation={transaction} symbol={chain.symbol} />}
      {mode === "pending" && observation && <PendingTransactionsPanel active={active} key={observation.operation.id} observation={observation} onChange={setObservation} onInspect={inspect} />}
    </ResultPanel>}
  /></ToolActivityProvider></div>
    {(mode === "delegation" || visited.includes("delegation")) && <div hidden={mode !== "delegation"} className="min-h-0 flex-1"><ToolActivityProvider active={active && mode === "delegation"}><DelegationInspectionPanel chain={chain} /></ToolActivityProvider></div>}
    {(mode === "storage" || visited.includes("storage")) && <div hidden={mode !== "storage"} className="min-h-0 flex-1"><ToolActivityProvider active={active && mode === "storage"}><AccountStoragePanel chain={chain} /></ToolActivityProvider></div>}
  </div>;
}
