import { useToolHandoff } from "../../../../hooks/useToolHandoff.js";
import { useToolActive } from "../../../../state/ToolLifecycleContext.jsx";
import { useToolNavigation } from "../../../../state/ToolNavigationContext.jsx";
import { useOperationRefresh } from "../../../../hooks/useOperationRefresh.js";
import { useEffect, useRef, useState } from "react";
import { Alert, Button, Input, InputNumber, Select } from "antd";
import { startEvmDiagnostics, startPendingTransactions, startTransactionInspection, waitForOperation } from "../../../../native/client.js";
import { useChainRpc } from "../../../../hooks/useChainRpc.js";
import { useI18n } from "../../../../lib/i18n.jsx";
import ChainRpcSelector from "../../../shared/ChainRpcSelector.jsx";
import ReadBatchOperationPanel from "../../../shared/ReadBatchOperationPanel.jsx";
import PendingTransactionsPanel from "../../../shared/PendingTransactionsPanel.jsx";
import TransactionInspectionPanel from "../../../shared/TransactionInspectionPanel.jsx";
import DelegationInspectionPanel from "../../../shared/DelegationInspectionPanel.jsx";
import ToolTabs from "../../../shared/ToolTabs.jsx";
import AccountStoragePanel from "../../../shared/AccountStoragePanel.jsx";
import { transactionConnection } from "../../../shared/transactionDebugHandoff.js";
import { AdvancedOptions, Field, FormPanel, FormSection, ResultPanel, ToolLayout } from "../../../kit/workspace.jsx";

const TEXT = {
  zh: { network: "网络", transaction: "交易", pending: "交易池", mode: "查询类型", queryNetwork: "创建网络查询", queryTransaction: "查询交易", start: "开始监听", hash: "交易哈希", duration: "监听时长", limit: "最多哈希数", interval: "轮询间隔", options: "监听选项", scope: "仅观察当前 RPC 节点；需要节点支持待处理交易过滤器。", networkResult: "网络数据", transactionResult: "交易与回执", pendingResult: "待处理交易", empty: "暂无结果", seconds: "秒", existing: "已有监听任务，可在结果区停止。" },
  en: { network: "Network", transaction: "Transaction", pending: "Pending pool", mode: "Query type", queryNetwork: "Start network queries", queryTransaction: "Inspect transaction", start: "Start observation", hash: "Transaction hash", duration: "Duration", limit: "Maximum hashes", interval: "Poll interval", options: "Observation options", scope: "Observes the current RPC node; pending transaction filters must be supported.", networkResult: "Network data", transactionResult: "Transaction and receipt", pendingResult: "Pending transactions", empty: "No results yet", seconds: "s", existing: "An observation is active. Stop it in the results panel." },
};
const ACTIVE = new Set(["prepared", "running", "cancel_requested"]);
const HANDOFF_TEXT = {
  zh: { source: "原交易连接", reset: "使用当前默认网络", invalid: "原交易的网络、RPC 或哈希无效，请重新查看来源，或选择当前默认网络后查询。" },
  en: { source: "Original transaction connection", reset: "Use current default network", invalid: "The original network, RPC, or hash is invalid. Reopen the source, or select the current default network before querying." },
};

export default function EthereumBasicData({ active: requestedActive = true }) {
  const active = useToolActive(requestedActive);
  const { request } = useToolNavigation();
  const appliedHandoff = useRef(null);
  const { locale } = useI18n();
  const text = TEXT[locale] || TEXT.en;
  const defaultChain = useChainRpc();
  const [importedConnection, setImportedConnection] = useState(null);
  const [handoffError, setHandoffError] = useState("");
  const handoffText = HANDOFF_TEXT[locale] || HANDOFF_TEXT.en;
  const chain = importedConnection ? {
    ...defaultChain, ...importedConnection,
    chainOptions: [{ value: importedConnection.chainKey, label: `${importedConnection.name} (chainId: ${importedConnection.chainId})` }, ...(defaultChain.chainOptions || []).filter(option => option.value !== importedConnection.chainKey)],
    onChangeChain: key => { setImportedConnection(null); setHandoffError(""); defaultChain.onChangeChain(key); },
    onChangeRpc: rpc => setImportedConnection(previous => ({ ...previous, rpc })),
  } : defaultChain;
  const [mode, setMode] = useState("network");
  useEffect(() => {
    if (!active || request?.payload?.kind !== "account-storage" || appliedHandoff.current === request.token) return;
    appliedHandoff.current = request.token;
    setMode("storage");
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
  }, [chain.chainKey, chain.chainId, chain.rpc, active]);
  useEffect(() => { setBatch(null); setTransaction(null); setObservation(null); setError(""); }, [chain.chainKey, chain.chainId, chain.rpc]);
  useOperationRefresh(transaction, active && mode === "transaction", setTransaction, cause => setError(cause.message));
  const invalidate = () => {
    view.current?.controller.abort();
    view.current = { controller: new AbortController(), pending: false };
    setBusy(false); setError("");
  };
  const activeObservation = observation && ACTIVE.has(observation.operation.state);
  const start = async (nextMode = mode, nextHash = hash) => {
    const current = view.current;
    if (!active || handoffError || !current || current.controller.signal.aborted || current.pending || (nextMode === "pending" && activeObservation)) return;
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
    invalidate(); setMode("transaction"); setHash(typeof payload.hash === "string" ? payload.hash : ""); setTransaction(null);
    const hasConnection = payload.endpoint !== undefined || payload.expectedNetwork !== undefined;
    const connection = hasConnection ? transactionConnection(payload) : null;
    if (!/^0x[\da-f]{64}$/i.test(payload.hash || "") || (hasConnection && !connection)) {
      setHandoffError(handoffText.invalid);
      return;
    }
    if (connection) { setHandoffError(""); setImportedConnection(connection); }
    // A saved transaction transfers a connection draft. Querying remains explicit.
    else if (payload.run) void start("transaction", payload.hash);
  });
  useToolHandoff("account-delegation", active, () => {
    invalidate(); setMode("delegation");
  });
  const inspect = (value) => {
    invalidate(); setMode("transaction"); setHash(value); setTransaction(null);
    void start("transaction", value);
  };
  const empty = mode === "network" ? !batch : mode === "transaction" ? !transaction : !observation;
  const queryPanel = <ToolLayout
    form={<FormPanel footer={<>
      {handoffError && <Alert type="error" showIcon title={handoffError} />}
      {error && !(mode === "transaction" && transaction?.error) && <Alert type="error" showIcon title={error} />}
      <Button type="primary" block loading={busy} disabled={!!handoffError || (mode === "pending" && !!activeObservation)} onClick={() => start()}>
        {mode === "network" ? text.queryNetwork : mode === "transaction" ? text.queryTransaction : text.start}
      </Button>
      {mode === "pending" && activeObservation && <p className="m-0 text-xs text-muted-foreground">{text.existing}</p>}
    </>}>
      <FormSection title={text.network}>
        <ChainRpcSelector {...chain} disabled={busy} />
        {(importedConnection || handoffError) && <div className="flex flex-wrap items-center gap-2 text-xs text-muted-foreground">
          {importedConnection && <span>{handoffText.source}</span>}
          <Button size="small" disabled={busy} onClick={() => { invalidate(); setImportedConnection(null); setHandoffError(""); setTransaction(null); }}>{handoffText.reset}</Button>
        </div>}
      </FormSection>
      {mode !== "network" && <FormSection title={text.mode}>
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
      </FormSection>}
    </FormPanel>}
    result={<ResultPanel title={text[`${mode}Result`]} empty={empty} emptyText={text.empty}>
      {mode === "network" && batch && <ReadBatchOperationPanel active={active} key={batch.operation.id} batch={batch} />}
      {mode === "transaction" && transaction && <TransactionInspectionPanel operation={transaction} symbol={chain.symbol} />}
      {mode === "pending" && observation && <PendingTransactionsPanel active={active} key={observation.operation.id} observation={observation} onChange={setObservation} onInspect={inspect} />}
    </ResultPanel>}
  />;
  return <ToolTabs active={active} activeKey={mode} onChange={value => { invalidate(); setMode(value); }} items={[
    { key: "network", label: text.network, children: mode === "network" ? queryPanel : null },
    { key: "transaction", label: text.transaction, children: mode === "transaction" ? queryPanel : null },
    { key: "pending", label: text.pending, children: mode === "pending" ? queryPanel : null },
    { key: "delegation", label: locale === "zh" ? "账户委托" : "Delegation", children: <DelegationInspectionPanel chain={chain} /> },
    { key: "storage", label: "Code / Storage", children: <AccountStoragePanel chain={chain} /> },
  ]} />;
}
