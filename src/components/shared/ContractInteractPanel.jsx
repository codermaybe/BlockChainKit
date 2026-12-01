import { useToolActive } from "../../state/ToolLifecycleContext.jsx";
import { useToolNavigation } from "../../state/ToolNavigationContext.jsx";
import { useOperationRefresh } from "../../hooks/useOperationRefresh.js";
import React, { lazy, Suspense, useEffect, useRef, useState } from "react";
import { Alert, Button, Input, Segmented, Select } from "antd";
import { CONTRACT_PRESETS } from "../../config/abis.js";
import { useAbiDescription } from "../../hooks/useAbiDescription.js";
import { useChainRpc } from "../../hooks/useChainRpc.js";
import { useSensitiveInput } from "../../hooks/useSensitiveInput.js";
import { useSessionIdentity } from "../../hooks/useSessionIdentity.js";
import { useI18n } from "../../lib/i18n.jsx";
import AddressInput from "./AddressInput.jsx";
import ChainRpcSelector from "./ChainRpcSelector.jsx";
import SessionIdentityControl from "./SessionIdentityControl.jsx";
import ContractTargetsControl from "./ContractTargetsControl.jsx";
import ContractSourceControl from "./ContractSourceControl.jsx";
import ContractDebugResult from "./ContractDebugResult.jsx";
import { useContractDebug } from "./useContractDebug.js";
import { transactionDebugHandoff } from "./transactionDebugHandoff.js";
import { useContractWorkbench } from "./useContractWorkbench.js";
import TraceAbiBindings from "./TraceAbiBindings.jsx";
import StateOverridesControl from "./StateOverridesControl.jsx";
import ContractSimulationResult from "./ContractSimulationResult.jsx";
import { prepareEvmWrite, startAccountInspection, waitForOperation } from "../../native/client.js";

import WriteOperationPanel from "./WriteOperationPanel.jsx";
import { AdvancedOptions, CopyButton, Field, FormPanel, FormSection, Hint, Mono, ResultPanel, StateTag, TechDetails, ToolLayout } from "../kit/workspace.jsx";

const ContractResolverPanel = lazy(() => import("./ContractResolverPanel.jsx"));
const StorageLayoutPanel = lazy(() => import("./StorageLayoutPanel.jsx"));
const DebugSimulationPanel = lazy(() => import("./DebugSimulationPanel.jsx"));

const TEXT = {
  zh: {
    title: "合约交互",
    contractType: "合约类型",
    contractAddress: "合约地址",
    abi: "ABI",
    abiPlaceholder: "粘贴 ABI JSON 数组",
    functionLabel: "函数",
    selectFunction: "请选择函数",
    readFunction: "读",
    writeFunction: "写",
    paramPrefix: "参数",
    writeWarning: "写合约会发起链上交易，请确认参数与私钥来源。",
    privateKeyLabel: "签名私钥",
    callButton: "调用",
    resultLabel: "结果",
    addressRequired: "请输入合约地址",
    functionRequired: "请选择合约函数",
    callStarted: "开始调用合约函数",
    callSucceeded: "合约函数调用成功",
    callFailed: "合约函数调用失败",
    successResult: "调用成功",
    unknownError: "unknown",
    readResultMissing: "合约读取结果缺失",
    identityRequired: "请导入会话签名身份",
    mode: "合约模式",
    callMode: "合约调用",
    debugMode: "交易调试",
    directoryRequired: "请从目录中选择 ABI 后分析交易。",
    analyze: "分析交易",
    prepareWrite: "准备写入计划",
    network: "网络",
    contract: "合约",
    transaction: "交易",
    transactionHash: "交易哈希",
    copySignature: "复制签名",
    copySelector: "复制 selector",
    noParameters: "该函数无需参数。",
    signer: "签名身份",
    debugEmpty: "分析交易后查看解码结果。",
    previousAnalysis: "当前显示上次分析，重新分析可使用当前输入。",
    transactionPlan: "交易计划",
    noResults: "暂无调用结果",
    staleCandidate: "候选来自旧目录快照，请重新扫描后手动绑定。",
    bindingLimit: "已达到 16 个 ABI 地址绑定上限，请先移除一个绑定。",
    candidateBound: "已把候选 ABI 加入地址绑定草稿。点击分析交易 / 调用树重新查询。",
    invalidHandoff: "交易跳转缺少有效的网络、RPC、目标地址或哈希，请重新查询交易。",
    simulateCall: "模拟调用 (eth_call)",
    callTree: "调用树 (debug_traceCall)",
    generateCalldata: "生成 Calldata",
    inspectProxy: "查询代理槽位 / Code",
    simulationOptions: "读取 / 模拟参数",
    simulationFrom: "模拟 From（可选）",
    simulationValue: "模拟 Value",
    parameterDetails: "参数说明",
    simulationDetails: "From 为模拟调用者；历史区块需要节点保留相应状态。",
    copyCalldata: "复制 Calldata",
    selectCandidate: path => `请在合约 ABI 下拉中选择 ${path}，然后重新分析。`,
  },
  en: {
    title: "Contract Interaction",
    contractType: "Contract Type",
    contractAddress: "Contract Address",
    abi: "ABI",
    abiPlaceholder: "Paste ABI JSON array",
    functionLabel: "Function",
    selectFunction: "Select a function",
    readFunction: "Read",
    writeFunction: "Write",
    paramPrefix: "Param",
    writeWarning: "Write calls submit on-chain transactions. Confirm the parameters and private key source.",
    privateKeyLabel: "Signing Private Key",
    callButton: "Call",
    resultLabel: "Result",
    addressRequired: "Enter a contract address",
    functionRequired: "Select a contract function",
    callStarted: "Starting contract function call",
    callSucceeded: "Contract function call succeeded",
    callFailed: "Contract function call failed",
    successResult: "Call succeeded",
    unknownError: "unknown",
    readResultMissing: "Contract read result missing",
    identityRequired: "Import a session signing identity",
    mode: "Contract mode",
    callMode: "Contract call",
    debugMode: "Transaction debug",
    directoryRequired: "Select an ABI from the directory to analyze this transaction.",
    analyze: "Analyze transaction",
    prepareWrite: "Prepare write plan",
    network: "Network",
    contract: "Contract",
    transaction: "Transaction",
    transactionHash: "Transaction hash",
    copySignature: "Copy signature",
    copySelector: "Copy selector",
    noParameters: "This function takes no parameters.",
    signer: "Signer",
    debugEmpty: "Analyze a transaction to view decoded data.",
    previousAnalysis: "Showing the previous analysis; analyze again to use the current inputs.",
    transactionPlan: "Transaction plan",
    noResults: "No results yet",
    staleCandidate: "This candidate belongs to an old directory snapshot. Scan again and bind the current ABI.",
    bindingLimit: "The 16-address ABI binding limit is reached. Remove a binding first.",
    candidateBound: "The candidate ABI is now bound in the draft. Click Analyze transaction / Call tree to rerun.",
    invalidHandoff: "The transaction handoff has an invalid network, RPC, recipient, or hash. Inspect the transaction again.",
    simulateCall: "Dry-run (eth_call)",
    callTree: "Call tree (debug_traceCall)",
    generateCalldata: "Generate calldata",
    inspectProxy: "Inspect proxy slots / Code",
    simulationOptions: "Read / simulation options",
    simulationFrom: "Simulation from (optional)",
    simulationValue: "Simulation value",
    parameterDetails: "Parameter details",
    simulationDetails: "From is the simulated caller. Historical blocks require retained node state.",
    copyCalldata: "Copy calldata",
    selectCandidate: path => `Select ${path} in Contract ABI, then analyze again.`,
  },
};

function stringifyResult(value) {
  if (value === "") return '""';
  if (typeof value === "bigint") return value.toString();
  if (Array.isArray(value)) return value.map((item) => stringifyResult(item)).join(", ");
  if (value && typeof value === "object") {
    return JSON.stringify(value, (_, item) => (typeof item === "bigint" ? item.toString() : item), 2);
  }
  return value === undefined ? "" : `${value}`;
}

export default function ContractInteractPanel({ presets = CONTRACT_PRESETS, active: requestedActive = true }) {
  const active = useToolActive(requestedActive);
  const { locale } = useI18n();
  const { navigate, request } = useToolNavigation();
  const text = TEXT[locale] || TEXT.zh;
  const defaultChain = useChainRpc();
  const [importedConnection, setImportedConnection] = useState(null);
  const [handoffError, setHandoffError] = useState("");
  const [abiResetToken, setAbiResetToken] = useState(null);
  const appliedHandoff = useRef(null);
  const chain = importedConnection ? {
    ...defaultChain, ...importedConnection,
    chainOptions: [{ value: importedConnection.chainKey, label: `${importedConnection.name} (chainId: ${importedConnection.chainId})` }, ...(defaultChain.chainOptions || []).filter(option => option.value !== importedConnection.chainKey)],
    onChangeChain: key => { setImportedConnection(null); defaultChain.onChangeChain(key); },
    onChangeRpc: rpc => setImportedConnection(previous => ({ ...previous, rpc })),
  } : defaultChain;
  const [mode, setMode] = useState("call");
  const privateKey = useSensitiveInput("", active && mode === "call");
  const clearPrivateKey = privateKey.clear;
  const [contractAddress, setContractAddress] = useState("");
  const [abiDocument, setAbiDocument] = useState(() => ({ abi: presets[0]?.abi || "", source: null, label: presets[0]?.name }));
  const [abiDirectory, setAbiDirectory] = useState(null);
  const [traceBindings, setTraceBindings] = useState([]);
  const [candidateNotice, setCandidateNotice] = useState("");
  const [typedWatches, setTypedWatches] = useState([]);
  const [stateOverrides, setStateOverrides] = useState("");
  const debug = useContractDebug({ active: active && mode === "debug", chain, address: contractAddress, document: abiDocument, bindings: traceBindings });
  const [selectedSignature, setSelectedSignature] = useState("");
  const [params, setParams] = useState([]);
  const [callFrom, setCallFrom] = useState("");
  const [callBlock, setCallBlock] = useState("latest");
  const [callValue, setCallValue] = useState("0");
  const [result, setResult] = useState(null);
  const [readOperation, setReadOperation] = useState(null);
  const readContext = useRef(null);
  const [loading, setLoading] = useState(false);
  const view=useRef(null);
  const pending = useRef(false);
  const abiInput = abiDocument.abi;
  const draftContext = JSON.stringify([chain.chainKey, chain.rpc, chain.chainId, contractAddress, abiInput, selectedSignature, params, callFrom, callBlock, callValue, stateOverrides, traceBindings]);
  const workbench = useContractWorkbench({ active: active && mode === "call", context: draftContext, chain, abi: abiInput, signature: selectedSignature, args: params, address: contractAddress, from: callFrom, block: callBlock, value: callValue, stateOverrides, abiSelection: abiDocument.directorySelection, bindings: traceBindings });
  useEffect(() => {
    const controller = new AbortController(); view.current = controller; pending.current = false; setLoading(false);
    if (!active) controller.abort();
    return () => { controller.abort(); view.current?.abort(); };
  }, [draftContext, active, mode]);
  const session = useSessionIdentity(active);
  const { forgetting } = session;
  const formBusy = loading || forgetting || !!workbench.busy;
  const [writeOperation, setWriteOperation] = useState(null);
  const [writeContext, setWriteContext] = useState("");
  const [callError, setCallError] = useState("");

  useEffect(() => {
    setCallError(""); setResult(null); setReadOperation(null); setWriteOperation(null); clearPrivateKey(); readContext.current = null;
  }, [draftContext, clearPrivateKey]);
  useEffect(() => { if (!active || mode !== "call") { clearPrivateKey(); setWriteOperation(null); setWriteContext(""); } }, [active, mode, clearPrivateKey]);
  useOperationRefresh(readOperation, active && mode === "call", (next) => {
    if (readContext.current?.draftContext !== draftContext) return;
    setReadOperation(next);
    if (next.state === "succeeded" && next.result?.kind === "contract_call" && readContext.current) {
      setResult({ ...readContext.current, value: stringifyResult(next.result.value) || text.successResult });
      setCallError("");
    } else if (next.error) setCallError(next.error.message);
  }, cause => { if (readContext.current?.draftContext === draftContext) setCallError(cause.message); });
  const { description: parsed, error: abiError, loading: abiLoading } = useAbiDescription(abiInput, active);

  const selectedFunction = parsed.functions.find(
    (item) => item.signature === selectedSignature
  );

  const handleSelectFunction = (signature) => {
    view.current?.abort();
    const fn = parsed.functions.find((item) => item.signature === signature);
    setSelectedSignature(signature);
    setParams((fn?.inputs || []).map(() => ""));
  };

  const bindCandidate = (address, candidate) => {
    const selection = candidate.selection;
    const entry = abiDirectory?.entries.find(item => item.relative_path === selection.relative_path && item.file_digest === selection.expected_file_digest);
    if (!entry || abiDirectory.scan_id !== selection.scan_id) { setCandidateNotice(text.staleCandidate); return; }
    const abiSelection = { scanId: selection.scan_id, relativePath: selection.relative_path, expectedFileDigest: selection.expected_file_digest };
    if (address.toLowerCase() === contractAddress.trim().toLowerCase()) {
      setCandidateNotice(text.selectCandidate(selection.relative_path));
      return;
    }
    const retained = traceBindings.filter(binding => binding.address.toLowerCase() !== address.toLowerCase());
    if (retained.length >= 16) {
      setCandidateNotice(text.bindingLimit);
      return;
    }
    setTraceBindings([...retained, { address, abiSelection }]);
    setCandidateNotice(text.candidateBound);
  };
  const adoptAbi = (document, address) => {
    view.current?.abort();
    debug.invalidate();
    pending.current = false; setLoading(false);
    setAbiDocument(document);
    setTypedWatches([]);
    if (address !== undefined) setContractAddress(address);
    setSelectedSignature(""); setParams([]);
    setResult(null); setReadOperation(null); readContext.current = null;
    setWriteOperation(null); setWriteContext(""); setCallError(""); clearPrivateKey();
  };

  useEffect(() => {
    if (!active || request?.payload?.kind !== "transaction-debug" || appliedHandoff.current === request.token) return;
    appliedHandoff.current = request.token;
    setAbiResetToken(request.token);
    const localHash = !request.payload.connection && request.payload.endpoint == null && request.payload.expectedNetwork == null && request.payload.address == null && /^0x[0-9a-fA-F]{64}$/.test(request.payload.hash || "") ? request.payload.hash : null;
    const next = localHash ? { hash: localHash, address: "", connection: null } : transactionDebugHandoff(request.payload);
    view.current?.abort(); pending.current = false; setLoading(false);
    clearPrivateKey(); setWriteOperation(null); setWriteContext("");
    setResult(null); setReadOperation(null); readContext.current = null; setCallError("");
    workbench.clear();
    // A new transaction never inherits the ABI chosen for another recipient.
    setAbiDocument({ abi: "", source: null, label: "" }); setSelectedSignature(""); setParams([]);
    debug.importHash(next?.hash || ""); setContractAddress(next?.address || ""); setMode("debug");
    setImportedConnection(next?.connection || null);
    setHandoffError(next ? "" : text.invalidHandoff);
  }, [active, request, text.invalidHandoff, clearPrivateKey, debug, workbench]);

  const forget = async () => {
    if (!active || view.current?.signal.aborted || pending.current || forgetting) return;
    pending.current = true;
    view.current.abort();
    view.current = new AbortController();
    const signal = view.current.signal;
    clearPrivateKey(); setWriteOperation(null); setCallError("");
    try { await session.forgetIdentity(); }
    finally { if (!signal.aborted) pending.current = false; }
  };

  const handleCall = async () => {
    if (!active || mode !== "call" || view.current?.signal.aborted || pending.current || forgetting || workbench.busy) return;
    const signal=view.current.signal;
    if (!contractAddress.trim()) {
      setCallError(text.addressRequired);
      return;
    }
    if (!selectedFunction) {
      setCallError(text.functionRequired);
      return;
    }
    if (selectedFunction.isReadOnly && (callFrom.trim() || callBlock.trim() !== "latest" || callValue.trim() !== "0" || stateOverrides.trim())) {
      setResult(null); setReadOperation(null); setWriteOperation(null); setCallError("");
      await workbench.simulate();
      return;
    }

    pending.current = true;
    setLoading(true);
    setCallError("");
    setResult(null); setReadOperation(null); setWriteOperation(null);
    workbench.clear();

    try {
      let value;
      if (selectedFunction.isReadOnly) {
        readContext.current = { fn: selectedFunction.signature, args: [...params], draftContext };
        const operation = await startAccountInspection({
          endpoint: chain.rpc,
          expectedNetwork: String(chain.chainId),
          method: "contract_call",
          to: contractAddress,
          abi: abiInput,
          functionName: selectedFunction.signature,
          args: params,
        });
        if (signal.aborted) return;
        setReadOperation(operation);
        const completed = await waitForOperation(operation, {signal});
        if (signal.aborted) return;
        setReadOperation(completed);
        if (completed.result?.kind !== "contract_call") throw new Error(text.readResultMissing);
        value = completed.result.value;
      } else {
        const identity = await session.getIdentity(privateKey.getOnce(), { signal });
        if (signal.aborted) return;
        if (!identity) throw new Error(text.identityRequired);
        const prepared = await prepareEvmWrite({ endpoint: chain.rpc, expectedNetwork: chain.chainId, identityRef: identity.reference, intent: { kind: "contract_call", to: contractAddress, abi: abiInput, function: selectedFunction.signature, args: params } }, {signal});
        if (signal.aborted) return;
        setWriteContext(draftContext);
        setWriteOperation(prepared);
        return;
      }
      if (signal.aborted) return;
      const output = stringifyResult(value);
      setResult({ fn: selectedFunction.signature, args: [...params], value: output || text.successResult });
    } catch (error) {
      if (signal.aborted) return;
      if (error.operation) setReadOperation(error.operation);
      setCallError(error?.message || text.callFailed);
    } finally {
      if (!signal.aborted) { pending.current = false; setLoading(false); }
    }
  };

  const showWrite = writeContext === draftContext && !privateKey.value && !!writeOperation;
  const isWrite = selectedFunction && !selectedFunction.isReadOnly;
  const functionOption = (fn) => ({
    value: fn.signature,
    label: <span className="flex min-w-0 items-start gap-2 py-0.5"><StateTag tone={fn.isReadOnly ? "info" : "warning"}>{fn.isReadOnly ? text.readFunction : text.writeFunction}</StateTag><span className="min-w-0 whitespace-normal break-all font-mono text-xs">{fn.signature}{fn.selector && <span className="mt-0.5 block text-muted-foreground">{fn.selector}</span>}</span></span>,
    searchText: `${fn.name} ${fn.signature} ${fn.selector || ""}`,
  });
  const readFns = parsed.functions.filter((fn) => fn.isReadOnly);
  const writeFns = parsed.functions.filter((fn) => !fn.isReadOnly);
  const changeMode = (next) => {
    view.current?.abort(); debug.invalidate(); clearPrivateKey();
    setWriteOperation(null); setWriteContext(""); setCallError(""); setMode(next);
  };

  return (
    <ToolLayout
      toolbar={<Segmented aria-label={text.mode} className="self-start" value={mode}
        options={[{ value: "call", label: text.callMode }, { value: "debug", label: text.debugMode }]} onChange={changeMode} />}
      form={<FormPanel footer={<>
        {mode === "debug" ? <>
          {handoffError && <Alert type="error" showIcon title={handoffError} />}
          {debug.error && <Alert type="error" showIcon title={debug.error} />}
          <Button type="primary" block loading={debug.busy} disabled={debug.busy || abiLoading || !!abiError || !abiInput || !contractAddress.trim() || !debug.hash.trim()} onClick={() => debug.run()}>{text.analyze}</Button>
        </> : <>
        {callError && <Alert type="error" showIcon title={callError} />}
        {workbench.error && !workbench.operation && <Alert type="error" showIcon title={workbench.error} />}
        <Button type="primary" block danger={isWrite} loading={loading || (!isWrite && workbench.busy === "simulate")} disabled={forgetting || !!workbench.busy || abiLoading || !!abiError || !selectedFunction} onClick={handleCall}>
          {isWrite ? text.prepareWrite : text.callButton}
        </Button>
        {selectedFunction && <div className="flex flex-wrap gap-2">
          {isWrite && <Button loading={workbench.busy === "simulate"} disabled={formBusy || abiLoading || !!abiError || !contractAddress.trim()} onClick={() => { setResult(null); setReadOperation(null); setWriteOperation(null); setCallError(""); void workbench.simulate(); }}>{text.simulateCall}</Button>}
          <Button loading={workbench.busy === "trace"} disabled={formBusy || abiLoading || !!abiError || !contractAddress.trim()} onClick={() => { setResult(null); setReadOperation(null); setWriteOperation(null); setCallError(""); void workbench.trace(); }}>{text.callTree}</Button>
          <Button loading={workbench.busy === "encode"} disabled={formBusy || abiLoading || !!abiError} onClick={() => workbench.encode()}>{text.generateCalldata}</Button>
        </div>}
        </>}
      </>}>
        <FormSection title={text.network}>
          <ChainRpcSelector {...chain} disabled={formBusy} />
        </FormSection>
        <FormSection title={text.contract}>
          <ContractTargetsControl active={active} chain={chain} address={contractAddress} document={abiDocument} disabled={formBusy} canSave={!abiLoading && !abiError} onApply={adoptAbi} />
          <Field label={text.contractAddress}>
            <AddressInput chainId={chain.chainId} aria-label={text.contractAddress} value={contractAddress} onChange={(event) => { view.current?.abort(); debug.invalidate(); setContractAddress(event.target.value); }} placeholder="0x..." disabled={formBusy} className="font-mono" />
          </Field>
          <ContractSourceControl active={active} disabled={formBusy} presets={presets} value={abiDocument} onApply={adoptAbi} resetToken={abiResetToken} chainId={chain.chainId} onDirectory={directory => { setAbiDirectory(directory); setTraceBindings([]); }} />
          <TechDetails summary={locale === "zh" ? "代理解析 / Runtime ABI 候选" : "Proxy resolution / runtime ABI candidates"}>{() => <Suspense fallback={<span role="status">…</span>}><ContractResolverPanel active={active} chain={chain} address={contractAddress} block={callBlock} directory={abiDirectory} onApply={document => adoptAbi(document)} /></Suspense>}</TechDetails>
          <TechDetails summary="Compiler storageLayout / typed variables">{() => <Suspense fallback={<span role="status">…</span>}><StorageLayoutPanel active={active} chain={chain} address={contractAddress} block={callBlock} selection={abiDocument.directorySelection} onWatch={watch => setTypedWatches(previous => [...previous.filter(item => item.address !== watch.address || item.slot !== watch.slot), watch].slice(-32))} /></Suspense>}</TechDetails>
          {navigate && <Button size="small" disabled={!contractAddress.trim() || formBusy} onClick={() => navigate("chain-data", { kind: "account-storage", address: contractAddress })}>{text.inspectProxy}</Button>}
          {candidateNotice && <Hint>{candidateNotice}</Hint>}
          {abiDocument.directorySelection && <TraceAbiBindings directory={abiDirectory} bindings={traceBindings} onChange={setTraceBindings} disabled={formBusy || debug.busy} />}
          {abiError && <Alert type="error" showIcon title={abiError} />}
        </FormSection>
        {mode === "debug" ? <FormSection title={text.transaction}>
          <Field label={text.transactionHash}>
            <Input aria-label={text.transactionHash} value={debug.hash} onChange={(event) => debug.editHash(event.target.value)}
              placeholder="0x…" maxLength={66} className="font-mono" onPressEnter={(event) => { if (!event.nativeEvent?.isComposing) void debug.run(); }} />
          </Field>
        </FormSection> : <FormSection title={text.functionLabel}>
          <Select
            aria-label={text.functionLabel}
            style={{ width: "100%" }}
            showSearch={{ optionFilterProp: "searchText" }}
            options={[
              ...(readFns.length ? [{ label: text.readFunction, options: readFns.map(functionOption) }] : []),
              ...(writeFns.length ? [{ label: text.writeFunction, options: writeFns.map(functionOption) }] : []),
            ]}
            value={selectedSignature || undefined}
            onChange={handleSelectFunction}
            placeholder={text.selectFunction}
            loading={abiLoading}
            disabled={formBusy || abiLoading || !parsed.functions.length}
            optionLabelProp="value"
          />
          {selectedFunction && <div className="flex flex-col gap-1 rounded-md bg-muted/40 px-3 py-2">
            <div className="flex min-w-0 items-start justify-between gap-2"><Mono>{selectedFunction.signature}</Mono><CopyButton value={selectedFunction.signature} label={text.copySignature} /></div>
            {selectedFunction.selector && <div className="flex items-center justify-between gap-2"><Mono>{selectedFunction.selector}</Mono><CopyButton value={selectedFunction.selector} label={text.copySelector} /></div>}
          </div>}
          {selectedFunction?.inputs?.map((input, index) => (
            <Field key={`${input.name}-${index}`} label={input.name || `${text.paramPrefix} ${index + 1}`} extra={<span className="font-mono">{input.type}</span>}>
              <Input
                aria-label={input.name || `${text.paramPrefix} ${index + 1}`}
                value={params[index]}
                onChange={(event) => { view.current?.abort(); const next = [...params]; next[index] = event.target.value; setParams(next); }}
                onPressEnter={(event) => { if (!event.nativeEvent?.isComposing) void handleCall(); }}
                placeholder={input.type}
                disabled={formBusy}
                className="font-mono"
              />
            </Field>
          ))}
          {selectedFunction && !selectedFunction.inputs?.length && <p className="m-0 text-xs text-muted-foreground">{text.noParameters}</p>}
          {selectedFunction && <AdvancedOptions title={text.simulationOptions} summary={`${callBlock}${callFrom ? " · from" : ""}`}>
            <Field label={text.simulationFrom} htmlFor="contract-call-from"><AddressInput chainId={chain.chainId} id="contract-call-from" className="font-mono" value={callFrom} placeholder="0x…" maxLength={42} disabled={formBusy} onChange={event => { view.current?.abort(); setCallFrom(event.target.value); }} /></Field>
            <Field label="Block Tag / Number" htmlFor="contract-call-block" hint="latest · safe · finalized · 12345678 · 0xbc614e"><Input id="contract-call-block" className="font-mono" value={callBlock} disabled={formBusy} onChange={event => { view.current?.abort(); setCallBlock(event.target.value); }} /></Field>
            <Field label={text.simulationValue} htmlFor="contract-call-value"><Input id="contract-call-value" className="font-mono" value={callValue} suffix={chain.symbol} disabled={formBusy} onChange={event => { view.current?.abort(); setCallValue(event.target.value); }} /></Field>
            <TechDetails summary={text.parameterDetails}><p className="m-0 text-xs text-muted-foreground">{text.simulationDetails}</p></TechDetails>
          </AdvancedOptions>}
          {selectedFunction && <StateOverridesControl value={stateOverrides} onChange={next => { view.current?.abort(); setStateOverrides(next); }} disabled={formBusy} />}
          {selectedFunction && <TechDetails summary={locale === "zh" ? "高级 RPC 模拟 / 通用状态差异" : "Advanced RPC simulation / generic state diff"}>{() => <Suspense fallback={<span role="status">…</span>}><DebugSimulationPanel active={active && mode === "call"} chain={chain} typedWatches={typedWatches} onClearWatches={() => setTypedWatches([])} call={{ abi: abiInput, function: selectedSignature, args: params, address: contractAddress, from: callFrom || null, block: callBlock, value: callValue, state_overrides: stateOverrides }} /></Suspense>}</TechDetails>}
        </FormSection>}
        {mode === "call" && (isWrite || session.identity || session.notice) && (
          <FormSection title={text.signer}>
            <SessionIdentityControl active={active} session={session} secret={isWrite ? privateKey : null} label={text.privateKeyLabel} disabled={loading} onForget={forget} onChangeIdentity={() => setWriteOperation(null)} />
            {isWrite && <Hint tone="warning">{text.writeWarning}</Hint>}
          </FormSection>
        )}
      </FormPanel>}
      result={mode === "debug" ? <ResultPanel title={text.debugMode} empty={!debug.operation} emptyText={text.debugEmpty}>
        {debug.operation && <>
          {!debug.matches && <p className="mb-3 mt-0 text-xs text-muted-foreground">{text.previousAnalysis}</p>}
          <ContractDebugResult operation={debug.operation} active={active} tracePending={debug.busy} onBindCandidate={debug.matches ? bindCandidate : undefined} onRequestTrace={debug.matches ? () => debug.run(true) : undefined} />
        </>}
      </ResultPanel> : <ResultPanel title={showWrite ? text.transactionPlan : text.resultLabel} empty={!showWrite && !result && !workbench.calldata && !workbench.operation}
        emptyText={text.noResults}>
        {showWrite ? <WriteOperationPanel active={active} key={writeOperation?.id} operation={writeOperation} onChange={(record) => setWriteOperation((current) => current?.id === record.id ? record : current)} />
          : workbench.operation ? <ContractSimulationResult workbench={workbench} onBindCandidate={bindCandidate} /> : result && <div className="flex flex-col gap-3">
            <p className="m-0 break-all font-mono text-xs text-muted-foreground">{result.fn}{result.args.length ? ` ← ${result.args.join(", ")}` : ""}</p>
            <div className="whitespace-pre-wrap rounded-md bg-muted px-3 py-2.5"><Mono copyable>{result.value}</Mono></div>
          </div>}
        {workbench.calldata && <div className="mt-4 flex flex-col gap-2">
          <div className="flex items-center justify-between gap-2"><span className="text-xs font-medium">Calldata</span><CopyButton value={workbench.calldata} label={text.copyCalldata} /></div>
          <TechDetails summary={`${(workbench.calldata.length - 2) / 2} bytes`}>{() => <div className="max-h-64 overflow-auto"><Mono>{workbench.calldata}</Mono></div>}</TechDetails>
        </div>}
      </ResultPanel>}
    />
  );
}
