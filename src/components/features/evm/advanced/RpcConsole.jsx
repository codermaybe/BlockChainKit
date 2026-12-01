import { useContext, useEffect, useRef, useState } from "react";
import { Alert, Button, Checkbox, Input, Select } from "antd";
import { useChainRpc } from "../../../../hooks/useChainRpc.js";
import { useOperationRefresh } from "../../../../hooks/useOperationRefresh.js";
import { useI18n } from "../../../../lib/i18n.jsx";
import { useToolActive } from "../../../../state/ToolLifecycleContext.jsx";
import { TaskCenterContext } from "../../../../state/TaskCenterContext.jsx";
import { waitForOperation } from "../../../../native/client.js";
import { describeDevNodeAction, describeRpcConsole, recentRpcConsole, rpcConsoleCurl, rpcConsoleScope, startDevNodeAction, startRpcConsole } from "../../../../native/rpcConsole.js";
import { operationStateLabel } from "../../../../utils/presentation.js";
import ChainRpcSelector from "../../../shared/ChainRpcSelector.jsx";
import ConsoleResult from "./ConsoleResult.jsx";
import DevNodeToolbar from "./DevNodeToolbar.jsx";
import { useToolNavigation } from "../../../../state/ToolNavigationContext.jsx";
import { AdvancedOptions, CopyButton, Field, FormPanel, FormSection, Hint, ResultPanel, StateTag, TechDetails, ToolLayout } from "../../../kit/workspace.jsx";

const ADDRESS = "0x0000000000000000000000000000000000000000";
export const RPC_TEMPLATES = [
  { method: "eth_blockNumber", params: "[]" },
  { method: "web3_clientVersion", params: "[]" },
  { method: "eth_getTransactionByHash", params: JSON.stringify([`0x${"0".repeat(64)}`]) },
  { method: "eth_getTransactionReceipt", params: JSON.stringify([`0x${"0".repeat(64)}`]) },
  { method: "eth_getTransactionCount", params: JSON.stringify([ADDRESS, "pending"]) },
  { method: "eth_getBalance", params: JSON.stringify([ADDRESS, "latest"]) },
  { method: "eth_estimateGas", params: JSON.stringify([{ to: ADDRESS, data: "0x" }, "latest"], null, 2) },
  { method: "txpool_contentFrom", params: JSON.stringify([ADDRESS]) },
  { method: "txpool_content", params: "[]" },
  { method: "txpool_status", params: "[]" },
  { method: "eth_feeHistory", params: '["0x5", "latest", [10, 50, 90]]' },
  { method: "eth_getProof", params: JSON.stringify([ADDRESS, ["0x0"], "latest"], null, 2) },
  { method: "eth_call", params: JSON.stringify([{ to: ADDRESS, data: "0x" }, "latest"], null, 2) },
  { method: "debug_traceTransaction", params: JSON.stringify([`0x${"0".repeat(64)}`, { tracer: "callTracer", timeout: "5s" }], null, 2) },
  { method: "debug_traceCall", params: JSON.stringify([{ to: ADDRESS, data: "0x" }, "latest", { tracer: "callTracer", timeout: "5s" }], null, 2) },
  { method: "anvil_setBalance", params: JSON.stringify([ADDRESS, "0xde0b6b3a7640000"], null, 2) },
  { method: "anvil_impersonateAccount", params: JSON.stringify([ADDRESS], null, 2) },
  { method: "anvil_stopImpersonatingAccount", params: JSON.stringify([ADDRESS], null, 2) },
  { method: "evm_increaseTime", params: "[3600]" },
  { method: "evm_mine", params: "[]" },
  { method: "evm_snapshot", params: "[]" },
  { method: "evm_revert", params: '["0x1"]' },
];

export default function RpcConsole({ active: requestedActive = true }) {
  const active = useToolActive(requestedActive);
  const { locale } = useI18n();
  const zh = locale === "zh";
  const chain = useChainRpc();
  const { request } = useToolNavigation();
  const applied = useRef(null);
  const openTask = useContext(TaskCenterContext);
  const [method, setMethod] = useState("eth_blockNumber");
  const [params, setParams] = useState("[]");
  const [network, setNetwork] = useState("");
  const [connection, setConnection] = useState(null);
  const endpoint = connection?.rpcUrl ?? chain.rpc;
  const expectedNetwork = network.trim() || connection?.chainId || chain.chainId;
  const [review, setReview] = useState(null);
  const [confirmed, setConfirmed] = useState(false);
  const [operation, setOperation] = useState(null);
  const [comparison, setComparison] = useState(null);
  const [history, setHistory] = useState([]);
  const [snapshots, setSnapshots] = useState({});
  const observedSnapshot = useRef(null);
  const [dirty, setDirty] = useState(false);
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  const view = useRef({ controller: new AbortController(), busy: false });
  const pendingRequests = useRef(new Map());
  const snapshotKey = rpcConsoleScope(endpoint, expectedNetwork);
  const invalidate = () => {
    view.current.controller.abort(); view.current = { controller: new AbortController(), busy: false };
    setReview(null); setConfirmed(false); setDirty(true); setBusy(false); setError("");
  };
  useEffect(() => {
    const current = { controller: new AbortController(), busy: false };
    view.current = current;
    setReview(null); setConfirmed(false); setBusy(false); setError("");
    if (!active) current.controller.abort();
    return () => { current.controller.abort(); view.current.controller.abort(); };
  }, [active, endpoint, expectedNetwork]);
  useEffect(() => { setDirty(true); }, [endpoint, expectedNetwork]);
  useEffect(() => {
    if (!active) return;
    const controller = new AbortController();
    recentRpcConsole({ signal: controller.signal }).then(records => {
      if (!controller.signal.aborted) setHistory(records);
    }).catch(cause => { if (!controller.signal.aborted) setError(cause.message); });
    return () => controller.abort();
  }, [active, operation?.id, operation?.state]);
  useEffect(() => {
    if (!active || request?.id !== "rpc-console" || request.payload?.kind !== "rpc-console" || applied.current === request.token) return;
    applied.current = request.token;
    view.current.controller.abort(); view.current = { controller: new AbortController(), busy: false };
    setReview(null); setConfirmed(false); setBusy(false); setError(""); setDirty(true);
    setMethod(request.payload.method); setParams(request.payload.params_json);
    if (request.payload.connection) { setConnection(request.payload.connection); setNetwork(""); }
  }, [active, request]);
  useEffect(() => {
    if (!operation || operation.state !== "succeeded" || observedSnapshot.current === operation.id) return;
    observedSnapshot.current = operation.id;
    const plan = operation.plan_snapshot;
    if (!["evm_snapshot", "evm_revert", "anvil_reset", "hardhat_reset"].includes(plan?.request?.method)) return;
    let result;
    try { result = JSON.parse(JSON.parse(operation.result.value).response_json)?.result; } catch { return; }
    // IDs are opaque drafts; the Native shortcut validates them before use.
    const key = rpcConsoleScope(plan.endpoint, plan.expected_network);
    if (plan.request.method === "evm_snapshot" && typeof result === "string") setSnapshots(current => ({ ...Object.fromEntries(Object.entries(current).slice(-31)), [key]: result }));
    if (["anvil_reset", "hardhat_reset"].includes(plan.request.method)) setSnapshots(current => { const next = { ...current }; delete next[key]; return next; });
    if (plan.request.method === "evm_revert" && typeof result === "boolean") {
      let snapshotId;
      try { [snapshotId] = JSON.parse(plan.request.params_json); } catch { return; }
      setSnapshots(current => {
        if (result === false && current[key] !== snapshotId) return current;
        const next = { ...current }; delete next[key]; return next;
      });
    }
  }, [operation, expectedNetwork]);
  useOperationRefresh(operation, active, setOperation, cause => setError(cause.message));

  const execute = async ({ confirmation = false, draft = null, action = null, formatOnly = false } = {}) => {
    const current = view.current;
    if (!active || current.busy || current.controller.signal.aborted) return;
    current.busy = true; setBusy(true); setError("");
    const signal = current.controller.signal;
    let fingerprint;
    try {
      const described = action ? await describeDevNodeAction(action, { signal }) : confirmation ? review : await describeRpcConsole({ method: draft?.method ?? method, paramsJson: draft?.params_json ?? params }, { signal });
      if (signal.aborted || !described) return;
      setReview(described);
      if (action || draft || formatOnly) { setMethod(described.method); setParams(described.params_json); }
      if (formatOnly || (!action && described.requires_confirmation && !(confirmation && confirmed))) return;
      setConfirmed(false);
      fingerprint = JSON.stringify([rpcConsoleScope(endpoint, expectedNetwork), described.method, described.params_json]);
      if (!pendingRequests.current.has(fingerprint)) {
        if (pendingRequests.current.size >= 32) throw new Error(zh ? "有 32 个未收到执行回复的请求。先从历史或原草稿核对这些请求。" : "32 requests still lack an execution reply. Recover those requests from their original drafts first.");
        pendingRequests.current.set(fingerprint, globalThis.crypto.randomUUID());
      }
      const requestId = pendingRequests.current.get(fingerprint);
      const started = action
        ? await startDevNodeAction({ endpoint, expectedNetwork, action, confirmed: true, requestId }, { signal })
        : await startRpcConsole({ endpoint, expectedNetwork, credentialRef: connection?.credentialRef, method: described.method, paramsJson: described.params_json, confirmed: confirmation, requestId }, { signal });
      if (signal.aborted) return;
      pendingRequests.current.delete(fingerprint);
      setOperation(started); setDirty(false); setReview(null);
      const done = await waitForOperation(started, { signal });
      if (!signal.aborted) setOperation(done);
    } catch (cause) {
      if (["invalid_request", "unsupported"].includes(cause.code)) pendingRequests.current.delete(fingerprint);
      if (!signal.aborted) { setError(cause.message); if (cause.operation) { setOperation(cause.operation); setDirty(false); } }
    } finally { current.busy = false; if (!signal.aborted) setBusy(false); }
  };
  const loadHistory = (record, originalConnection, rerun = false) => {
    invalidate();
    const previous = record.plan_snapshot;
    setMethod(previous.request.method); setParams(previous.request.params_json);
    if (originalConnection) { setConnection({ rpcUrl: previous.endpoint, chainId: previous.expected_network }); setNetwork(""); }
    if (rerun) void execute({ draft: previous.request });
  };
  const curl = review && rpcConsoleCurl(endpoint, review.request_json);
  return <ToolLayout
    form={<FormPanel footer={<>
      {error && <Alert type="error" showIcon title={error} />}
      {review?.requires_confirmation ? <>
        <Hint tone="warning">{zh ? "此方法可能改变节点状态。请核对网络、方法和参数，再明确执行一次。" : "This method may change node state. Review the network, method and parameters before executing once."}</Hint>
        <Checkbox checked={confirmed} disabled={busy} onChange={event => setConfirmed(event.target.checked)}>{zh ? "已核对请求并确认其影响" : "I reviewed the request and its effects"}</Checkbox>
        <Button type="primary" danger block loading={busy} disabled={!confirmed || !active} onClick={() => execute({ confirmation: true })}>{zh ? "确认执行一次" : "Confirm and execute once"}</Button>
      </> : <Button type="primary" block loading={busy} disabled={!active} onClick={() => execute()}>{zh ? "执行 RPC 请求" : "Execute RPC request"}</Button>}
    </>}>
      <FormSection title={zh ? "网络" : "Network"}><ChainRpcSelector {...chain} rpc={endpoint} disabled={busy} onChangeChain={value => { invalidate(); setConnection(null); setNetwork(""); chain.onChangeChain(value); }} onChangeRpc={rpcUrl => { invalidate(); setConnection({ rpcUrl, chainId: expectedNetwork }); }} />
        {connection && <div className="text-xs break-all"><p>{zh ? "本次请求连接" : "Request connection"}: {connection.rpcUrl} · {connection.chainId}</p><Button size="small" disabled={busy} onClick={() => { invalidate(); setConnection(null); setNetwork(""); }}>{zh ? "使用当前所选网络" : "Use selected network"}</Button></div>}
        <AdvancedOptions title={zh ? "本地或自定义网络" : "Local or custom network"} summary={`Chain ID: ${expectedNetwork}`}>
          <Field label={zh ? "预期 Chain ID" : "Expected Chain ID"} htmlFor="console-network" hint="Anvil / Hardhat: 31337">
            <Input id="console-network" value={network} placeholder={String(connection?.chainId || chain.chainId)} maxLength={78} disabled={busy} onChange={e => { invalidate(); setNetwork(e.target.value); }} />
          </Field>
        </AdvancedOptions>
      </FormSection>
      <FormSection title={zh ? "本地节点操作" : "Local node actions"}>
        <DevNodeToolbar zh={zh} disabled={busy || !active} snapshot={snapshots[snapshotKey]} onAction={action => { void execute({ action }); }} />
      </FormSection>
      <FormSection title={zh ? "请求" : "Request"}>
        <Field label={zh ? "常用模板" : "Template"}><Select showSearch optionFilterProp="label" aria-label={zh ? "常用模板" : "Template"} className="w-full" placeholder={zh ? "选择模板" : "Choose template"} value={undefined} disabled={busy} options={RPC_TEMPLATES.map(item => ({ value: item.method, label: item.method }))} onChange={value => { const item = RPC_TEMPLATES.find(entry => entry.method === value); invalidate(); setMethod(item.method); setParams(item.params); }} /></Field>
        <Field label={zh ? "方法名" : "Method"} htmlFor="console-method"><Input id="console-method" className="font-mono" value={method} maxLength={128} disabled={busy} onChange={e => { invalidate(); setMethod(e.target.value); }} /></Field>
        <Field label={zh ? "参数（JSON 数组）" : "Parameters (JSON array)"} htmlFor="console-params"><Input.TextArea id="console-params" className="font-mono" value={params} autoSize={{ minRows: 3, maxRows: 10 }} maxLength={65536} disabled={busy} onChange={e => { invalidate(); setParams(e.target.value); }} /></Field>
        <div className="flex flex-wrap items-center gap-2"><Button size="small" disabled={busy || !active} onClick={() => execute({ formatOnly: true })}>{zh ? "检查 / 格式化" : "Check / format"}</Button>{review && <CopyButton label={zh ? "复制 curl" : "Copy curl"} value={curl} />}</div>
        {review && <>
          <StateTag tone={review.requires_confirmation ? "warning" : "info"}>{review.effect_class}</StateTag>
          <TechDetails summary={zh ? "请求 JSON 与 curl" : "Request JSON and curl"}>{() => <div className="flex flex-col gap-2">
            <pre className="m-0 overflow-auto whitespace-pre-wrap break-all text-xs">{review.request_json}</pre>
            {endpoint.includes("{credential}") && <p className="m-0 text-xs text-muted-foreground">{zh ? "在终端会话中设置 RPC_URL 为完整认证地址。" : "Set RPC_URL to the authenticated URL in your terminal session."}</p>}
            <pre className="m-0 overflow-auto whitespace-pre-wrap break-all text-xs">{curl}</pre>
          </div>}</TechDetails>
        </>}
      </FormSection>
      <FormSection><AdvancedOptions title={zh ? "最近请求" : "Recent requests"} summary={`${history.length} / 15`}>
        {!history.length && <p className="m-0 text-xs text-muted-foreground">{zh ? "执行后可在此载入或换节点重跑。" : "Load an executed request here or rerun it on another node."}</p>}
        {history.map(record => <div key={record.id} className="flex flex-col gap-1 border-b border-border pb-2 text-xs">
          <span className="break-all">#{record.id} · {record.plan_snapshot?.request?.method} · {operationStateLabel(record.state, locale)}</span>
          <span className="break-all text-muted-foreground">{record.plan_snapshot?.endpoint} · {record.plan_snapshot?.expected_network}</span>
          <div className="flex flex-wrap gap-2"><Button size="small" disabled={busy} onClick={() => loadHistory(record, true)}>{zh ? "载入原请求" : "Load original"}</Button><Button size="small" disabled={busy} onClick={() => loadHistory(record, false, record.effect_class === "read")}>{record.effect_class === "read" ? (zh ? "当前节点重跑" : "Rerun on current node") : (zh ? "载入当前节点" : "Load on current node")}</Button></div>
        </div>)}
      </AdvancedOptions></FormSection>
    </FormPanel>}
    result={<div className="flex flex-col gap-3"><ResultPanel title={zh ? "RPC 响应" : "RPC response"} empty={!operation} emptyText={zh ? "执行请求后显示响应、耗时与来源" : "Execute a request to inspect its response, timing and source"} extra={operation && <Button size="small" onClick={() => setComparison(operation)}>{zh ? "保留作对照" : "Keep for comparison"}</Button>}>
      {operation && <>{dirty && <p className="text-xs text-muted-foreground">{zh ? "当前草稿已修改；以下为上次执行结果。" : "Draft changed; the previous execution is shown below."}</p>}<ConsoleResult operation={operation} active={active} zh={zh} locale={locale} openTask={openTask} /></>}
    </ResultPanel>{comparison && <ResultPanel title={zh ? "对照响应" : "Comparison response"} extra={<Button size="small" onClick={() => setComparison(null)}>{zh ? "移除" : "Remove"}</Button>}><ConsoleResult operation={comparison} active={active} zh={zh} locale={locale} openTask={openTask} /></ResultPanel>}</div>}
  />;
}
