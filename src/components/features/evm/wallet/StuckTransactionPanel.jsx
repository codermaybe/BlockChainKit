import { useCallback, useEffect, useRef, useState } from "react";
import { Alert, Button, Input, Segmented } from "antd";
import { prepareTransactionRescue, previewTransactionRescue, startTransactionRescue } from "../../../../native/transactionRescue.js";
import { formatNativeUnits, waitForOperation } from "../../../../native/client.js";
import { useChainRpc } from "../../../../hooks/useChainRpc.js";
import { useOperationRefresh } from "../../../../hooks/useOperationRefresh.js";
import { useSensitiveInput } from "../../../../hooks/useSensitiveInput.js";
import { useSessionIdentity } from "../../../../hooks/useSessionIdentity.js";
import { useToolActive } from "../../../../state/ToolLifecycleContext.jsx";
import { OperationLink } from "../../../../state/TaskCenterContext.jsx";
import { useI18n } from "../../../../lib/i18n.jsx";
import ChainRpcSelector from "../../../shared/ChainRpcSelector.jsx";
import ConnectionCredentialControl from "../../../shared/ConnectionCredentialControl.jsx";
import SessionIdentityControl from "../../../shared/SessionIdentityControl.jsx";
import TransactionRescueResult from "../../../shared/TransactionRescueResult.jsx";
import WriteOperationPanel from "../../../shared/WriteOperationPanel.jsx";
import { transactionRescueHandoff } from "../../../shared/transactionRescueHandoff.js";
import { Field, FormPanel, FormSection, Hint, Mono, ResultPanel, TechDetails, ToolLayout } from "../../../kit/workspace.jsx";

export default function StuckTransactionPanel({ active: requestedActive = true, draft = null }) {
  const active = useToolActive(requestedActive);
  const { locale } = useI18n(); const zh = locale === "zh";
  const chain = useChainRpc();
  const [importedConnection, setImportedConnection] = useState(null);
  const [pendingConnection, setPendingConnection] = useState(null);
  const connection = importedConnection || chain;
  const connectionKey = JSON.stringify([connection.chainId, connection.rpc]);
  const [mode, setMode] = useState("source");
  const [hash, setHash] = useState(""); const [address, setAddress] = useState("");
  const [action, setAction] = useState("speed_up"); const [block, setBlock] = useState("latest");
  const [fees, setFees] = useState({}); const [gasLimit, setGasLimit] = useState("");
  const [sourceOperation, setSourceOperation] = useState(null); const [poolOperation, setPoolOperation] = useState(null);
  const [readOperation, setReadOperation] = useState(null); const [previewOperation, setPreviewOperation] = useState(null);
  const [previewFresh, setPreviewFresh] = useState(false); const [writeOperation, setWriteOperation] = useState(null);
  const [preparationOperation, setPreparationOperation] = useState(null);
  const [busy, setBusy] = useState(false); const [error, setError] = useState("");
  const secret = useSensitiveInput("", active); const session = useSessionIdentity(active);
  const clearSecret = secret.clear;
  const view = useRef(null); const pending = useRef(false); const appliedHandoff = useRef(null);
  const readClaim = useRef(null); const prepareClaim = useRef(null); const previousConnection = useRef(connectionKey);
  const source = sourceOperation?.result?.transaction_rescue?.source;
  const preview = previewOperation?.result?.transaction_rescue?.preview;

  const invalidate = useCallback((clearSource = false) => {
    view.current?.abort(); view.current = new AbortController(); if (!active) view.current.abort();
    pending.current = false; readClaim.current = null; prepareClaim.current = null;
    setBusy(false); setError(""); setPreparationOperation(null); setPreviewFresh(false); setPreviewOperation(null); setReadOperation(null);
    // Native continues authorized Operations; only an unexecuted review is discarded.
    setWriteOperation(current => current?.state === "prepared" ? null : current);
    clearSecret();
    if (clearSource) { setSourceOperation(null); setPoolOperation(null); setFees({}); setGasLimit(""); }
  }, [active, clearSecret]);

  useEffect(() => {
    const controller = new AbortController(); view.current = controller; pending.current = false; setBusy(false);
    if (!active) { controller.abort(); setPreviewFresh(false); }
    if (previousConnection.current !== connectionKey) {
      previousConnection.current = connectionKey;
      readClaim.current = null; prepareClaim.current = null;
      setSourceOperation(null); setPoolOperation(null); setPreviewOperation(null); setReadOperation(null); setPreviewFresh(false);
      setWriteOperation(current => current?.state === "prepared" ? null : current); setPreparationOperation(null); setError(""); clearSecret();
    }
    return () => { controller.abort(); view.current?.abort(); };
  }, [active, connectionKey, clearSecret]);

  useEffect(() => {
    if (!active || !draft || appliedHandoff.current === draft.token) return;
    appliedHandoff.current = draft.token;
    const next = transactionRescueHandoff({ kind: "transaction-rescue", ...draft });
    invalidate(true); setPendingConnection(null);
    if (!next) { setError(zh ? "交易跳转缺少有效的哈希、账户或网络连接。" : "The transaction draft contains an invalid hash, account or connection."); return; }
    setHash(next.hash || ""); setAddress(next.address || ""); setMode(next.hash ? "source" : "pool"); setAction(next.action);
    if (String(next.connection.chainId) !== String(connection.chainId) || next.connection.rpc !== connection.rpc) setPendingConnection(next.connection);
  }, [active, draft, invalidate, zh, connection.chainId, connection.rpc]);

  const receiveRead = (next, fromRefresh = false) => {
    setReadOperation(next);
    if (next.state !== "succeeded") return;
    const value = next.result?.transaction_rescue;
    if (value?.kind === "source") {
      setSourceOperation(next); setPoolOperation(null); setPreviewOperation(null); setPreviewFresh(false);
      const suggested = value.source.suggested_fees || value.source.transaction.fees;
      setFees(Object.fromEntries(Object.entries(suggested).filter(([key]) => key !== "kind").map(([key, value]) => [key, formatNativeUnits(value, 9)])));
      setGasLimit("");
    } else if (value?.kind === "pool") setPoolOperation(next);
    else if (value?.kind === "preview") { setPreviewOperation(next); setPreviewFresh(!fromRefresh && value.preview.ready); }
  };
  useOperationRefresh(readOperation, active, record => receiveRead(record, true), cause => setError(cause.message));
  const run = async (work, preparing = false) => {
    const signal = view.current?.signal;
    if (!active || !signal || signal.aborted || pending.current || session.forgetting || pendingConnection) return;
    pending.current = true; setBusy(true); setError("");
    try { await work(signal); }
    catch (cause) {
      if (!signal.aborted) {
        setError(cause.message);
        if (cause.operation && preparing) {
          setPreparationOperation(cause.operation);
          if (["failed", "cancelled", "interrupted"].includes(cause.operation.state)) prepareClaim.current = null;
        } else if (cause.operation) setReadOperation(cause.operation);
      }
    }
    finally { if (!signal.aborted) { pending.current = false; setBusy(false); } }
  };
  const observe = async (start, signal) => {
    const next = await start();
    if (signal.aborted) return;
    readClaim.current = null; setReadOperation(next);
    const done = await waitForOperation(next, { signal });
    if (!signal.aborted) receiveRead(done);
  };
  const claimRead = key => {
    if (readClaim.current?.key !== key) readClaim.current = { key, id: globalThis.crypto.randomUUID() };
    return readClaim.current.id;
  };
  const load = () => run(async signal => {
    setPreviewFresh(false); setPreviewOperation(null); setSourceOperation(null); setPoolOperation(null);
    setWriteOperation(current => current?.state === "prepared" ? null : current); clearSecret();
    const query = mode === "source" ? { kind: "source", hash: hash.trim() } : { kind: "pool", address: address.trim() };
    const requestId = claimRead(JSON.stringify([connectionKey, query]));
    await observe(() => startTransactionRescue({ endpoint: connection.rpc, expectedNetwork: connection.chainId,
      query, requestId }, { signal }), signal);
  });
  const simulate = () => run(async signal => {
    if (!sourceOperation) return;
    setPreviewFresh(false); setPreviewOperation(null); setWriteOperation(current => current?.state === "prepared" ? null : current); clearSecret();
    const requestId = claimRead(JSON.stringify([sourceOperation.id, source.digest, action, fees, gasLimit, block]));
    await observe(() => previewTransactionRescue({ sourceOperation, action, feesGwei: fees, gasLimit, block, requestId }, { signal }), signal);
  });
  const prepare = () => run(async signal => {
    if (!previewFresh || !preview?.ready) return;
    setWriteOperation(current => current?.state === "prepared" ? null : current); setPreparationOperation(null);
    const identity = await session.getIdentity(secret.getOnce(), { signal });
    if (signal.aborted) return;
    if (!identity) throw new Error(zh ? "请导入原发送账户的会话签名身份。" : "Import the original sender's session signing identity.");
    const key = JSON.stringify([previewOperation.id, preview.digest, identity.reference]);
    if (prepareClaim.current?.key !== key) prepareClaim.current = { key, id: globalThis.crypto.randomUUID() };
    const next = await prepareTransactionRescue({ previewOperation, identityRef: identity.reference, requestId: prepareClaim.current.id }, { signal });
    if (!signal.aborted) { prepareClaim.current = null; setWriteOperation(next); }
  }, true);
  const chooseHash = next => { invalidate(true); setMode("source"); setHash(next); };
  const editPreview = (setter, value) => { invalidate(); setter(value); };
  const lock = busy || session.forgetting || !active;
  const readEvidence = readOperation && ![sourceOperation?.id, previewOperation?.id, poolOperation?.id].includes(readOperation.id);

  return <ToolLayout form={<FormPanel footer={(error || preparationOperation) && <>
    {error && <Alert type="error" showIcon title={error} />}
    {preparationOperation && <div className="flex items-center gap-2 text-xs"><span>{zh ? "准备任务" : "Preparation operation"}</span><OperationLink id={preparationOperation.id} /></div>}
  </>}>
    <FormSection title={zh ? "网络" : "Network"}>
      {importedConnection ? <>
        <div className="text-xs">{importedConnection.name} · Chain ID {importedConnection.chainId}</div><Mono>{importedConnection.rpc}</Mono>
        {importedConnection.rpc.includes("{credential}") && <ConnectionCredentialControl family="evm_rpc" endpoint={importedConnection.rpc} active={active} />}
        <Button disabled={lock} onClick={() => { invalidate(true); setImportedConnection(null); }}>{zh ? "使用当前全局网络" : "Use global network"}</Button>
      </> : <ChainRpcSelector {...chain} disabled={lock} />}
      {pendingConnection && <div className="flex min-w-0 flex-col gap-2">
        <Hint>{zh ? "导入交易来自另一连接，请先采用其网络与 RPC。" : "This draft comes from another connection. Adopt its network and RPC first."}</Hint>
        <div className="text-xs">Chain ID {pendingConnection.chainId}</div><Mono>{pendingConnection.rpc}</Mono>
        <Button disabled={lock} onClick={() => { invalidate(true); setImportedConnection(pendingConnection); setPendingConnection(null); }}>{zh ? "采用交易来源连接" : "Use transaction source connection"}</Button>
      </div>}
    </FormSection>
    <FormSection title={zh ? "1 · 定位卡单" : "1 · Find transaction"}>
      <Segmented aria-label="Rescue source" value={mode} disabled={lock} options={[{ value: "source", label: zh ? "交易哈希" : "Transaction hash" }, { value: "pool", label: zh ? "账户交易池" : "Account pool" }]} onChange={value => { invalidate(true); setMode(value); }} />
      {mode === "source" ? <Field label={zh ? "交易哈希" : "Transaction hash"}><Input aria-label={zh ? "交易哈希" : "Transaction hash"} value={hash} disabled={lock} placeholder="0x…" onChange={event => { invalidate(true); setHash(event.target.value); }} /></Field>
        : <><Field label={zh ? "账户地址" : "Account address"}><Input aria-label={zh ? "账户地址" : "Account address"} value={address} disabled={lock} placeholder="0x…" onChange={event => { invalidate(true); setAddress(event.target.value); }} /></Field><Hint>{zh ? "需要节点开放 txpool_contentFrom；不支持时可直接查询已知交易哈希。" : "Requires txpool_contentFrom. If unavailable, inspect a known transaction hash."}</Hint></>}
      <Button type="primary" loading={busy} disabled={lock || !!pendingConnection} onClick={load}>{mode === "source" ? (zh ? "查询原交易" : "Inspect source transaction") : (zh ? "查询账户交易池" : "Inspect account pool")}</Button>
    </FormSection>
    {source && <FormSection title={zh ? "2 · 替换参数与无钥预览" : "2 · Replacement and unsigned preview"}>
      <Segmented aria-label="Replacement action" value={action} disabled={lock} options={[{ value: "speed_up", label: zh ? "同 Nonce 加速" : "Speed up" }, { value: "cancel", label: zh ? "0 原生币自转取消" : "Zero-value self-transfer" }]} onChange={value => editPreview(setAction, value)} />
      <Hint>{zh ? "建议费率由原费率提高 20%；可精确修改，最终接受策略由节点决定。取消与原交易竞争相同 Nonce，原交易仍可能先入块。" : "Suggested fees increase the original fees by 20%. Edit them precisely; acceptance depends on the node. Cancellation competes for the same nonce and the original may confirm first."}</Hint>
      {(source.transaction.fees.kind === "legacy" ? [["gas_price", "Gas price (Gwei)"]] : [["max_fee_per_gas", "Max fee (Gwei)"], ["max_priority_fee_per_gas", "Priority fee (Gwei)"]]).map(([key, label]) => <Field key={key} label={label}><Input aria-label={label} inputMode="decimal" value={fees[key] || ""} disabled={lock} onChange={event => editPreview(setFees, { ...fees, [key]: event.target.value })} /></Field>)}
      <Field label="Gas limit" hint={zh ? "留空由节点估算后增加 20%；填写则保留精确值。" : "Leave blank for the estimate plus 20%; an explicit value is preserved."}><Input aria-label="Gas limit" inputMode="numeric" value={gasLimit} disabled={lock} onChange={event => editPreview(setGasLimit, event.target.value)} /></Field>
      <Segmented aria-label="Simulation block" value={block} disabled={lock} options={[{ value: "latest", label: zh ? "Latest 区块锚点" : "Latest block anchor" }, { value: "pending", label: "Pending" }]} onChange={value => editPreview(setBlock, value)} />
      {block === "pending" && <Hint>{zh ? "Pending 是当前节点的临时状态，无法固定区块哈希，可能包含原交易或其他待处理交易。" : "Pending is this node's provisional state without a fixed block hash; it may include the original or other pending transactions."}</Hint>}
      <Button loading={busy} disabled={lock || !!pendingConnection} onClick={simulate}>{zh ? "无钥预览 eth_call / estimateGas" : "Unsigned preview: eth_call / estimateGas"}</Button>
    </FormSection>}
    {preview && <FormSection title={zh ? "3 · 准备签名计划" : "3 · Prepare signing plan"}>
      {!previewFresh && <Hint>{zh ? "预览不可用于当前确认；请重新执行无钥预览。" : "This preview cannot authorize the current draft. Run an unsigned preview again."}</Hint>}
      {previewFresh && preview.ready && <>
        <div className="text-xs">{zh ? "需使用原发送身份" : "Original sender required"}: <Mono copyable>{preview.transaction.from}</Mono></div>
        <SessionIdentityControl active={active} session={session} secret={secret} disabled={lock}
          onChangeIdentity={() => { prepareClaim.current = null; setWriteOperation(current => current?.state === "prepared" ? null : current); }}
          onForget={async () => { invalidate(); await session.forgetIdentity(); }} />
        <Button type="primary" loading={busy} disabled={lock} onClick={prepare}>{zh ? "准备替换交易计划" : "Prepare replacement plan"}</Button>
      </>}
    </FormSection>}
  </FormPanel>}
  result={<ResultPanel title={zh ? "交易证据与替换计划" : "Transaction evidence and replacement plan"} empty={!readOperation && !sourceOperation && !poolOperation && !previewOperation && !writeOperation} emptyText={zh ? "先查询交易，再核对完整输入和费用。" : "Inspect a transaction, then review its full input and fees."}>
    <div className="flex min-w-0 flex-col gap-4">
      {writeOperation && <WriteOperationPanel operation={writeOperation} active={active} onChange={setWriteOperation} />}
      {readEvidence && <TransactionRescueResult operation={readOperation} active={active} />}
      {previewOperation && <TransactionRescueResult operation={previewOperation} active={active} />}
      {sourceOperation && (previewOperation ? <TechDetails summary={zh ? "原交易完整证据" : "Complete source evidence"}>{() => <TransactionRescueResult operation={sourceOperation} active={active} />}</TechDetails> : <TransactionRescueResult operation={sourceOperation} active={active} />)}
      {poolOperation && <TransactionRescueResult operation={poolOperation} active={active && !busy} onSelectHash={chooseHash} />}
    </div>
  </ResultPanel>} />;
}
