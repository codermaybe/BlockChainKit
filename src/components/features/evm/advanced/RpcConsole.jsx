import { useContext, useEffect, useRef, useState } from "react";
import { Alert, Button, Checkbox, Input, Select } from "antd";
import { useChainRpc } from "../../../../hooks/useChainRpc.js";
import { useOperationRefresh } from "../../../../hooks/useOperationRefresh.js";
import { useI18n } from "../../../../lib/i18n.jsx";
import { useToolActive } from "../../../../state/ToolLifecycleContext.jsx";
import { TaskCenterContext } from "../../../../state/TaskCenterContext.jsx";
import { waitForOperation } from "../../../../native/client.js";
import { describeRpcConsole, rpcConsoleCurl, startRpcConsole } from "../../../../native/rpcConsole.js";
import { operationStateLabel, operationStateTone } from "../../../../utils/presentation.js";
import ChainRpcSelector from "../../../shared/ChainRpcSelector.jsx";
import ArtifactViewer from "../../../shared/ArtifactViewer.jsx";
import { AdvancedOptions, CopyButton, DataList, Field, FormPanel, FormSection, Hint, ResultPanel, StateTag, TechDetails, ToolLayout } from "../../../kit/workspace.jsx";

const ADDRESS = "0x0000000000000000000000000000000000000000";
export const RPC_TEMPLATES = [
  { method: "eth_blockNumber", params: "[]" },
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

function ConsoleResult({ operation, active, zh, locale, openTask }) {
  let result;
  try { result = operation.result && JSON.parse(operation.result.value); } catch { /* The original stored value stays available in task details. */ }
  return <div className="flex flex-col gap-3">
    <div className="flex flex-wrap items-center justify-between gap-2">
      <StateTag tone={operationStateTone(operation.state)}>{operationStateLabel(operation.state, locale)}</StateTag>
      <Button size="small" disabled={!openTask} onClick={() => openTask?.(operation.id)}>{zh ? "查看任务" : "View task"} #{operation.id}</Button>
    </div>
    {operation.state === "indeterminate" && <Hint tone="warning">{zh ? "请求可能已经改变节点状态，当前无法确认结果。先检查节点实际状态；此请求不会自动重试。" : "The request may have changed node state. Inspect the node before making another request; this request will not be retried automatically."}</Hint>}
    {operation.error && <Alert type="error" showIcon title={operation.error.message} />}
    <DataList items={[
      { key: "method", label: "RPC", children: operation.plan_snapshot?.request?.method },
      { key: "effect", label: zh ? "影响" : "Effect", children: operation.effect_class },
      { key: "chain", label: "Chain ID", children: operation.observed_chain_id || "—" },
      { key: "endpoint", label: zh ? "来源" : "Source", children: operation.plan_snapshot?.endpoint, wide: true },
      result && { key: "time", label: zh ? "请求耗时" : "Request time", children: `${result.elapsed_ms} ms` },
      result && { key: "size", label: zh ? "响应大小" : "Response size", children: `${result.response_bytes} bytes` },
    ]} />
    {result?.decoded_form && <p className="m-0 text-xs text-muted-foreground">{zh ? "显示的是经过连接凭据保护处理的响应证据。" : "The displayed evidence has been processed to protect connection credentials."}</p>}
    {result?.response_json && <div>
      <div className="mb-1 flex items-center justify-between text-xs"><span>{zh ? "响应" : "Response"}</span><CopyButton value={result.response_json} /></div>
      <pre className="m-0 max-h-96 overflow-auto whitespace-pre-wrap break-all rounded-md bg-muted p-3 text-xs" tabIndex={0}>{result.response_json}</pre>
    </div>}
    {operation.result?.artifact && <TechDetails active={active} summary={zh ? "完整响应证据" : "Complete response evidence"}>
      {() => <ArtifactViewer active={active} operationId={operation.id} artifact={operation.result.artifact} />}
    </TechDetails>}
    {operation.error?.detail && <TechDetails active={active} summary={zh ? "错误详情" : "Error details"}>{() => <pre className="m-0 overflow-auto whitespace-pre-wrap break-all text-xs">{JSON.stringify(operation.error.detail, null, 2)}</pre>}</TechDetails>}
    {operation.plan_snapshot?.request?.request_json && <TechDetails active={active} summary={zh ? "执行的请求" : "Executed request"}>{() => <pre className="m-0 overflow-auto whitespace-pre-wrap break-all text-xs">{operation.plan_snapshot.request.request_json}</pre>}</TechDetails>}
  </div>;
}

export default function RpcConsole({ active: requestedActive = true }) {
  const active = useToolActive(requestedActive);
  const { locale } = useI18n();
  const zh = locale === "zh";
  const chain = useChainRpc();
  const openTask = useContext(TaskCenterContext);
  const [method, setMethod] = useState("eth_blockNumber");
  const [params, setParams] = useState("[]");
  const [network, setNetwork] = useState("");
  const [review, setReview] = useState(null);
  const [confirmed, setConfirmed] = useState(false);
  const [operation, setOperation] = useState(null);
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  const view = useRef({ controller: new AbortController(), busy: false });
  const pendingRequest = useRef(null);
  useEffect(() => {
    const current = { controller: new AbortController(), busy: false };
    view.current = current;
    setReview(null); setConfirmed(false); setBusy(false); setError("");
    if (!active) current.controller.abort();
    return () => {
      current.controller.abort();
      // Editing replaces the view controller; leaving must abort that draft too.
      view.current.controller.abort();
    };
  }, [active, chain.chainKey, chain.rpc]);
  useEffect(() => { pendingRequest.current = null; setOperation(null); setNetwork(""); }, [chain.chainKey, chain.rpc]);
  useOperationRefresh(operation, active, setOperation, cause => setError(cause.message));
  const invalidate = () => {
    view.current.controller.abort(); view.current = { controller: new AbortController(), busy: false };
    pendingRequest.current = null;
    setReview(null); setConfirmed(false); setOperation(null); setBusy(false); setError("");
  };
  const execute = async (confirmation = false) => {
    const current = view.current;
    if (!active || current.busy || current.controller.signal.aborted) return;
    current.busy = true; setBusy(true); setError("");
    const signal = current.controller.signal;
    try {
      const described = confirmation ? review : await describeRpcConsole({ method, paramsJson: params });
      if (signal.aborted || !described) return;
      setReview(described);
      if (described.requires_confirmation && !(confirmation && confirmed)) return;
      setOperation(null); setConfirmed(false);
      // A lost IPC reply may still have dispatched the request. Retrying this
      // unchanged draft reuses its Native claim until a record is returned.
      pendingRequest.current ||= globalThis.crypto.randomUUID();
      const started = await startRpcConsole({ endpoint: chain.rpc, expectedNetwork: network.trim() || chain.chainId, method: described.method, paramsJson: described.params_json, confirmed: confirmation, requestId: pendingRequest.current });
      if (signal.aborted) return;
      pendingRequest.current = null;
      setOperation(started);
      const done = await waitForOperation(started, { signal });
      if (!signal.aborted) setOperation(done);
    } catch (cause) {
      if (!signal.aborted) { setError(cause.message); if (cause.operation) setOperation(cause.operation); }
    } finally { current.busy = false; if (!signal.aborted) setBusy(false); }
  };
  const curl = review && rpcConsoleCurl(chain.rpc, review.request_json);
  return <ToolLayout
    form={<FormPanel footer={<>
      {error && !operation?.error && <Alert type="error" showIcon title={error} />}
      {review?.requires_confirmation ? <>
        <Hint tone="warning">{zh ? "此方法可能改变节点状态。请核对网络、方法和参数，再明确执行一次。" : "This method may change node state. Review the network, method and parameters before executing once."}</Hint>
        <Checkbox checked={confirmed} disabled={busy} onChange={event => setConfirmed(event.target.checked)}>{zh ? "已核对请求并确认其影响" : "I reviewed the request and its effects"}</Checkbox>
        <Button type="primary" danger block loading={busy} disabled={!confirmed || !active} onClick={() => execute(true)}>{zh ? "确认执行一次" : "Confirm and execute once"}</Button>
      </> : <Button type="primary" block loading={busy} disabled={!active} onClick={() => execute()}>{zh ? "执行 RPC 请求" : "Execute RPC request"}</Button>}
    </>}>
      <FormSection title={zh ? "网络" : "Network"}><ChainRpcSelector {...chain} disabled={busy} />
        <AdvancedOptions title={zh ? "本地或自定义网络" : "Local or custom network"} summary={`Chain ID: ${network || chain.chainId}`}>
          <Field label={zh ? "预期 Chain ID" : "Expected Chain ID"} htmlFor="console-network" hint={zh ? "Anvil / Hardhat 通常为 31337；也可填 0x 十六进制。执行前会核验节点身份。" : "Anvil / Hardhat commonly uses 31337. Hex is accepted; the node identity is checked before execution."}>
            <Input id="console-network" value={network} placeholder={String(chain.chainId)} maxLength={24} disabled={busy} onChange={e => { invalidate(); setNetwork(e.target.value); }} />
          </Field>
        </AdvancedOptions>
      </FormSection>
      <FormSection title={zh ? "请求" : "Request"}>
        <Field label={zh ? "常用模板" : "Template"}><Select aria-label={zh ? "常用模板" : "Template"} className="w-full" placeholder={zh ? "选择模板" : "Choose template"} value={undefined} disabled={busy} options={RPC_TEMPLATES.map(item => ({ value: item.method, label: item.method }))} onChange={value => { const item = RPC_TEMPLATES.find(entry => entry.method === value); invalidate(); setMethod(item.method); setParams(item.params); }} /></Field>
        <Field label={zh ? "方法名" : "Method"} htmlFor="console-method"><Input id="console-method" className="font-mono" value={method} maxLength={128} disabled={busy} onChange={e => { invalidate(); setMethod(e.target.value); }} /></Field>
        <Field label={zh ? "参数（JSON 数组）" : "Parameters (JSON array)"} htmlFor="console-params"><Input.TextArea id="console-params" className="font-mono" value={params} rows={10} maxLength={65536} disabled={busy} onChange={e => { invalidate(); setParams(e.target.value); }} /></Field>
        {review && <>
          <StateTag tone={review.requires_confirmation ? "warning" : "info"}>{review.effect_class}</StateTag>
          <TechDetails active={active} summary={zh ? "请求 JSON 与 curl" : "Request JSON and curl"}>{() => <div className="flex flex-col gap-2">
            <pre className="m-0 overflow-auto whitespace-pre-wrap break-all text-xs">{review.request_json}</pre>
            <div className="flex items-center gap-2 text-xs">curl <CopyButton label={zh ? "复制 curl" : "Copy curl"} value={curl} /></div>
            {chain.rpc.includes("{credential}") && <p className="m-0 text-xs text-muted-foreground">{zh ? "在终端会话中设置 RPC_URL 为完整认证地址；复制命令不包含连接凭据。" : "Set RPC_URL to the authenticated URL in your terminal session. The copied command contains no connection credential."}</p>}
            <pre className="m-0 overflow-auto whitespace-pre-wrap break-all text-xs">{curl}</pre>
          </div>}</TechDetails>
        </>}
      </FormSection>
    </FormPanel>}
    result={<ResultPanel title={zh ? "RPC 响应" : "RPC response"} empty={!operation} emptyText={zh ? "显式执行后显示响应、耗时与来源" : "Execute a request to inspect its response, timing and source"}>
      {operation && <ConsoleResult operation={operation} active={active} zh={zh} locale={locale} openTask={openTask} />}
    </ResultPanel>}
  />;
}
