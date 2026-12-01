import { lazy, Suspense, useEffect, useRef, useState } from "react";
import { Alert, Button, Input, Segmented } from "antd";
import { startRpcInspection, waitForOperation } from "../../native/client.js";
import { inspectAccountCode, normalizeAccountQuery } from "../../native/chainInspector.js";
import { useOperationRefresh } from "../../hooks/useOperationRefresh.js";
import { useI18n } from "../../lib/i18n.jsx";
import { useToolActive } from "../../state/ToolLifecycleContext.jsx";
import { useToolNavigation } from "../../state/ToolNavigationContext.jsx";
import { OperationLink } from "../../state/TaskCenterContext.jsx";
import ChainRpcSelector from "./ChainRpcSelector.jsx";
import StorageSlotCalculator from "./StorageSlotCalculator.jsx";
import AddressInput from "./AddressInput.jsx";
import { DataList, Field, FormPanel, FormSection, Mono, ResultPanel, StateTag, StatusBanner, TechDetails, ToolLayout } from "../kit/workspace.jsx";

// EIP-1967 slots: keccak256("eip1967.proxy.<name>") - 1.
export const PROXY_SLOTS = [
  { name: "Implementation", slot: "0x360894a13ba1a3210667c828492db98dca3e2076cc3735a920a3ca505d382bbc" },
  { name: "Admin", slot: "0xb53127684a568b3173ae13b9f8a6016e243e63b6e8ee1178d6a717850b5d6103" },
  { name: "Beacon", slot: "0xa3f0ad74e5423aebfd80d3ef4346578335a9a72aeaee59ff6cb3582b35133d50" },
];
const StorageLayoutPanel = lazy(() => import("./StorageLayoutPanel.jsx"));

export default function AccountStoragePanel({ chain, active: requestedActive = true }) {
  const active = useToolActive(requestedActive);
  const { request: handoff } = useToolNavigation();
  const appliedHandoff = useRef(null);
  const { locale } = useI18n();
  const zh = locale === "zh";
  const [mode, setMode] = useState("code");
  const [address, setAddress] = useState("");
  const [block, setBlock] = useState("latest");
  const [slot, setSlot] = useState("0");
  const [operation, setOperation] = useState(null);
  const [classification, setClassification] = useState(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const view = useRef(null);
  useEffect(() => {
    const controller = new AbortController(); view.current = { controller, pending: false };
    setBusy(false); if (!active) controller.abort();
    return () => { controller.abort(); view.current?.controller.abort(); };
  }, [chain.chainKey, chain.rpc, active]);
  useEffect(() => { setOperation(null); setClassification(null); setError(""); }, [chain.chainKey, chain.rpc]);
  useEffect(() => {
    if (!active || handoff?.payload?.kind !== "account-storage" || appliedHandoff.current === handoff.token) return;
    appliedHandoff.current = handoff.token;
    view.current?.controller.abort(); view.current = { controller: new AbortController(), pending: false };
    setBusy(false); setOperation(null); setClassification(null); setError("");
    setAddress(handoff.payload.address); setMode(handoff.payload.mode || "storage");
    if (handoff.payload.mode !== "code") setSlot(handoff.payload.slot || PROXY_SLOTS[0].slot);
  }, [active, handoff]);
  useOperationRefresh(operation, active, setOperation, cause => setError(cause.message));
  const rawValue = operation?.result?.kind === "rpc_read" ? operation.result.value : null;
  let value = null;
  if (rawValue != null) {
    try { value = JSON.parse(rawValue); } catch { /* Show the original response below. */ }
  }
  useEffect(() => {
    let current = true;
    if (active && mode === "code" && typeof value === "string") {
      inspectAccountCode(value).then(next => { if (current) setClassification(next); }, cause => { if (current) setError(cause.message); });
    }
    return () => { current = false; };
  }, [active, mode, value]);
  const invalidate = () => {
    view.current?.controller.abort(); view.current = { controller: new AbortController(), pending: false };
    setBusy(false); setOperation(null); setClassification(null); setError("");
  };
  const query = async (nextSlot = slot) => {
    const current = view.current;
    if (!active || !current || current.controller.signal.aborted || current.pending) return;
    current.pending = true; setBusy(true); setError(""); setOperation(null); setClassification(null);
    const signal = current.controller.signal;
    try {
      const request = await normalizeAccountQuery({ address, block, slot: mode === "storage" ? nextSlot : null });
      if (signal.aborted) return;
      const started = await startRpcInspection({ endpoint: chain.rpc, expectedNetwork: chain.chainId, ...request });
      if (signal.aborted) return;
      setOperation(started);
      const result = await waitForOperation(started, { signal });
      if (!signal.aborted) setOperation(result);
    } catch (cause) { if (!signal.aborted) { setError(cause.message); if (cause.operation) setOperation(cause.operation); } }
    finally { current.pending = false; if (!signal.aborted) setBusy(false); }
  };
  const storageWord = mode === "storage" && typeof value === "string" && /^0x[\da-f]{64}$/i.test(value);
  const addressWord = storageWord && /^0x0{24}/i.test(value) ? `0x${value.slice(-40)}` : null;
  const proxyName = PROXY_SLOTS.find(preset => preset.slot.toLowerCase() === slot.trim().toLowerCase())?.name;
  const codeLabel = { empty: zh ? "空代码（EOA / 未部署地址）" : "Empty code (EOA / undeployed address)", delegated: "EIP-7702", other_code: zh ? "合约代码" : "Contract code" };
  return <ToolLayout form={<FormPanel footer={<>
    {error && <Alert type="error" showIcon title={error} />}
    <Button type="primary" block loading={busy} disabled={!address.trim()} onClick={() => query()}>{zh ? "查询 Code / Storage" : "Read Code / Storage"}</Button>
  </>}>
    <FormSection title={zh ? "网络" : "Network"}><ChainRpcSelector {...chain} disabled={busy} /></FormSection>
    <FormSection title="Code / Storage">
      <Segmented block value={mode} options={[{ value: "code", label: "Code" }, { value: "storage", label: "Storage" }]} onChange={next => { invalidate(); setMode(next); }} />
      <Field label={zh ? "目标地址" : "Target address"} htmlFor="storage-account"><AddressInput chainId={chain.chainId} id="storage-account" className="font-mono" value={address} placeholder="0x… / @label" onChange={event => { invalidate(); setAddress(event.target.value); }} /></Field>
      <Field label={zh ? "区块号 / Block Tag" : "Block number / tag"} htmlFor="storage-block" hint="latest · safe · finalized · pending · earliest · 12345678 · 0xbc614e"><Input id="storage-block" className="font-mono" value={block} onChange={event => { invalidate(); setBlock(event.target.value); }} /></Field>
      {mode === "storage" && <>
        <Field label="Storage Slot" htmlFor="storage-slot" hint={zh ? "十进制或 0x 十六进制；支持完整 uint256。" : "Decimal or 0x hexadecimal; full uint256 supported."}><Input id="storage-slot" className="font-mono" value={slot} onChange={event => { invalidate(); setSlot(event.target.value); }} /></Field>
        <div className="flex flex-wrap gap-2">{PROXY_SLOTS.map(preset => <Button key={preset.name} size="small" disabled={busy || !address.trim()} onClick={() => { invalidate(); setSlot(preset.slot); void query(preset.slot); }}>{preset.name}</Button>)}</div>
        <TechDetails summary={zh ? "槽位解释" : "Slot interpretation"}>{() => <p className="m-0 text-xs text-muted-foreground">{zh ? "EIP-1967 快捷槽位点击即读取。槽位值本身不证明目标遵循该代理标准；Beacon 实现地址仍需调用 beacon.implementation() 查询。" : "EIP-1967 shortcuts read immediately. A slot value alone does not prove proxy compliance; a beacon's implementation requires calling beacon.implementation()."}</p>}</TechDetails>
        <StorageSlotCalculator active={active} disabled={busy} canQuery={!!address.trim()} contextKey={JSON.stringify([chain.rpc, chain.chainId, address, block])}
          onApply={(next, read) => { invalidate(); setSlot(next); if (read) void query(next); }} />
        <TechDetails summary="Compiler storageLayout / typed variables">{() => <Suspense fallback={<span role="status">…</span>}><StorageLayoutPanel active={active} chain={chain} address={address} block={block} onApply={(next, read) => { invalidate(); setSlot(next); if (read) void query(next); }} /></Suspense>}</TechDetails>
      </>}
    </FormSection>
  </FormPanel>} result={<ResultPanel title={zh ? "账户代码与存储" : "Account code and storage"} empty={!operation} emptyText={zh ? "查询后在此查看字节码或槽位原值" : "Read account bytecode or the raw storage word"}>
    {operation && <div className="flex flex-col gap-4">
      <div className="flex justify-end"><OperationLink id={operation.id} /></div>
      {!operation.result && !operation.error && <StatusBanner title={zh ? "正在读取" : "Reading"} />}
      {operation.error && <Alert type="error" showIcon title={operation.error.message} />}
      {classification && <><StateTag tone="info">{codeLabel[classification.state.kind]}</StateTag><DataList items={[
        { key: "size", label: zh ? "字节码长度" : "Bytecode length", children: `${classification.code_size} bytes` },
        classification.state.kind === "delegated" && { key: "delegate", label: zh ? "委托目标" : "Delegate", children: <Mono copyable>{classification.state.delegate}</Mono> },
      ]} /></>}
      {value != null && <DataList items={[
        { key: "block", label: zh ? "查询区块" : "Requested block", children: block },
        mode === "storage" && { key: "slot", label: `Slot${proxyName ? ` · ${proxyName}` : ""}`, wide: true, children: <Mono copyable>{slot}</Mono> },
        mode === "storage" && { key: "value", label: zh ? "槽位原值（32 bytes）" : "Raw storage word (32 bytes)", wide: true, children: <Mono copyable>{typeof value === "string" ? value : JSON.stringify(value)}</Mono> },
        addressWord && { key: "address", label: zh ? "低 20 字节地址" : "Low 20-byte address", wide: true, children: <Mono copyable>{addressWord}</Mono> },
      ]} />}
      {mode === "storage" && value != null && !storageWord && <Alert type="warning" showIcon title={zh ? "节点返回值不是 32 字节槽位，无法解释为标准存储字。" : "The node did not return a 32-byte storage word."} />}
      {rawValue != null && <TechDetails summary={mode === "code" ? (zh ? "完整字节码" : "Full bytecode") : (zh ? "原始响应" : "Raw response")}>{() => <div className="max-h-80 overflow-auto"><Mono copyable>{typeof value === "string" ? value : rawValue}</Mono></div>}</TechDetails>}
    </div>}
  </ResultPanel>} />;
}
