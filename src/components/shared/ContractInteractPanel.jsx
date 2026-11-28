import { useToolActive } from "../../state/ToolLifecycleContext.jsx";
import { useOperationRefresh } from "../../hooks/useOperationRefresh.js";
import React, { useEffect, useRef, useState } from "react";
import { Alert, Button, Input, Select } from "antd";
import { CONTRACT_PRESETS } from "../../config/abis.js";
import { useAbiDescription } from "../../hooks/useAbiDescription.js";
import { useChainRpc } from "../../hooks/useChainRpc.js";
import { useSensitiveInput } from "../../hooks/useSensitiveInput.js";
import { useSessionIdentity } from "../../hooks/useSessionIdentity.js";
import { useI18n } from "../../lib/i18n.jsx";
import ChainRpcSelector from "./ChainRpcSelector.jsx";
import SessionIdentityControl from "./SessionIdentityControl.jsx";
import { prepareEvmWrite, startAccountInspection, waitForOperation } from "../../native/client.js";

import WriteOperationPanel from "./WriteOperationPanel.jsx";
import { Field, FormPanel, FormSection, Mono, ResultPanel, StateTag, ToolLayout } from "../kit/workspace.jsx";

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
  const text = TEXT[locale] || TEXT.zh;
  const isEn = locale === "en";
  const chain = useChainRpc();
  const privateKey = useSensitiveInput("", active);
  const clearPrivateKey = privateKey.clear;
  const [presetKey, setPresetKey] = useState(presets[0]?.key || "general");
  const [contractAddress, setContractAddress] = useState("");
  const [customAbi, setCustomAbi] = useState("");
  const [selectedSignature, setSelectedSignature] = useState("");
  const [params, setParams] = useState([]);
  const [result, setResult] = useState(null);
  const [readOperation, setReadOperation] = useState(null);
  const readContext = useRef(null);
  const [loading, setLoading] = useState(false);
  const view=useRef(null);
  const pending = useRef(false);
  useEffect(() => {
    const controller = new AbortController(); view.current = controller; pending.current = false; setLoading(false);
    if (!active) controller.abort();
    return () => { controller.abort(); view.current?.abort(); };
  }, [chain.chainKey, chain.rpc, contractAddress, active]);
  const session = useSessionIdentity(active);
  const { forgetting } = session;
  const formBusy = loading || forgetting;
  const [writeOperation, setWriteOperation] = useState(null);
  const [writeContext, setWriteContext] = useState("");
  const [callError, setCallError] = useState("");

  useEffect(() => {
    setCallError(""); setResult(null); setReadOperation(null); setWriteOperation(null); clearPrivateKey();
  }, [chain.chainKey, chain.rpc, contractAddress, clearPrivateKey]);
  useOperationRefresh(readOperation, active, (next) => {
    setReadOperation(next);
    if (next.state === "succeeded" && next.result?.kind === "contract_call" && readContext.current) {
      setResult({ ...readContext.current, value: stringifyResult(next.result.value) || text.successResult });
      setCallError("");
    } else if (next.error) setCallError(next.error.message);
  }, cause => setCallError(cause.message));
  const selectedPreset = presets.find((item) => item.key === presetKey) || presets[0];
  const abiInput = selectedPreset?.abi || customAbi;
  const draftContext = JSON.stringify([chain.rpc, chain.chainId, contractAddress, abiInput, selectedSignature, params]);
  const getPresetName = (item) => {
    if (!item) return "";
    return isEn ? item.nameEn || item.name : item.nameZh || item.name;
  };
  const getPresetDescription = (item) => {
    if (!item) return "";
    return isEn ? item.descriptionEn || item.description : item.descriptionZh || item.description;
  };

  const { description: parsed, error: abiError, loading: abiLoading } = useAbiDescription(abiInput, active);

  const selectedFunction = parsed.functions.find(
    (item) => item.signature === selectedSignature
  );

  const handleSelectFunction = (signature) => {
    const fn = parsed.functions.find((item) => item.signature === signature);
    setSelectedSignature(signature);
    setParams((fn?.inputs || []).map(() => ""));
  };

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
    if (!active || view.current?.signal.aborted || pending.current || forgetting) return;
    const signal=view.current.signal;
    if (!contractAddress.trim()) {
      setCallError(text.addressRequired);
      return;
    }
    if (!selectedFunction) {
      setCallError(text.functionRequired);
      return;
    }

    pending.current = true;
    setLoading(true);
    setCallError("");
    setResult(null); setReadOperation(null); setWriteOperation(null);

    try {
      let value;
      if (selectedFunction.isReadOnly) {
        readContext.current = { fn: selectedFunction.signature, args: [...params] };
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
        if (completed.result?.kind !== "contract_call") throw new Error(isEn ? "Contract read result missing" : "合约读取结果缺失");
        value = completed.result.value;
      } else {
        const identity = await session.getIdentity(privateKey.getOnce(), { signal });
        if (signal.aborted) return;
        if (!identity) throw new Error(isEn ? "Import a session signing identity" : "请导入会话签名身份");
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
    label: <span className="flex items-center gap-2"><StateTag tone={fn.isReadOnly ? "info" : "warning"}>{fn.isReadOnly ? text.readFunction : text.writeFunction}</StateTag><span className="truncate font-mono text-xs">{fn.signature}</span></span>,
    searchText: fn.signature,
  });
  const readFns = parsed.functions.filter((fn) => fn.isReadOnly);
  const writeFns = parsed.functions.filter((fn) => !fn.isReadOnly);

  return (
    <ToolLayout
      form={<FormPanel footer={<>
        {callError && <Alert type="error" showIcon title={callError} />}
        <Button type="primary" block danger={isWrite} loading={loading} disabled={forgetting || abiLoading || !!abiError || !selectedFunction} onClick={handleCall}>
          {isWrite ? (isEn ? "Prepare write plan" : "准备写入计划") : text.callButton}
        </Button>
      </>}>
        <FormSection title={isEn ? "Network" : "网络"}>
          <ChainRpcSelector {...chain} disabled={formBusy} />
        </FormSection>
        <FormSection title={isEn ? "Contract" : "合约"}>
          <Field label={text.contractType} hint={getPresetDescription(selectedPreset)}>
            <Select
              aria-label={text.contractType}
              style={{ width: "100%" }}
              options={presets.map((item) => ({ label: getPresetName(item), value: item.key }))}
              value={presetKey}
              onChange={(value) => { setPresetKey(value); setSelectedSignature(""); setParams([]); }}
              disabled={formBusy}
            />
          </Field>
          <Field label={text.contractAddress}>
            <Input aria-label={text.contractAddress} value={contractAddress} onChange={(event) => setContractAddress(event.target.value)} placeholder="0x..." disabled={formBusy} className="font-mono" />
          </Field>
          {!selectedPreset?.abi && (
            <Field label={text.abi}>
              <Input.TextArea
                aria-label={text.abi}
                rows={4}
                value={customAbi}
                onChange={(event) => { setCustomAbi(event.target.value); setSelectedSignature(""); setParams([]); }}
                placeholder={text.abiPlaceholder}
                disabled={formBusy}
                className="font-mono !text-xs"
              />
            </Field>
          )}
          {abiError && <Alert type="error" showIcon title={abiError} />}
        </FormSection>
        <FormSection title={text.functionLabel}>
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
          />
          {selectedFunction?.inputs?.map((input, index) => (
            <Field key={`${input.name}-${index}`} label={input.name || `${text.paramPrefix} ${index + 1}`} extra={<span className="font-mono">{input.type}</span>}>
              <Input
                aria-label={input.name || `${text.paramPrefix} ${index + 1}`}
                value={params[index]}
                onChange={(event) => { const next = [...params]; next[index] = event.target.value; setParams(next); }}
                onPressEnter={(event) => { if (!event.nativeEvent?.isComposing) void handleCall(); }}
                placeholder={input.type}
                disabled={formBusy}
                className="font-mono"
              />
            </Field>
          ))}
          {selectedFunction && !selectedFunction.inputs?.length && <p className="m-0 text-xs text-muted-foreground">{isEn ? "This function takes no parameters." : "该函数无需参数。"}</p>}
        </FormSection>
        {(isWrite || session.identity || session.notice) && (
          <FormSection title={isEn ? "Signer" : "签名身份"}>
            <SessionIdentityControl active={active} session={session} secret={isWrite ? privateKey : null} label={text.privateKeyLabel} disabled={loading} onForget={forget} onChangeIdentity={() => setWriteOperation(null)} />
          </FormSection>
        )}
      </FormPanel>}
      result={<ResultPanel title={showWrite ? (isEn ? "Transaction plan" : "交易计划") : text.resultLabel} empty={!showWrite && !result}
        emptyText={isEn ? "No results yet" : "暂无调用结果"}>
        {showWrite ? <WriteOperationPanel active={active} key={writeOperation?.id} operation={writeOperation} onChange={(record) => setWriteOperation((current) => current?.id === record.id ? record : current)} />
          : result && <div className="flex flex-col gap-3">
            <p className="m-0 break-all font-mono text-xs text-muted-foreground">{result.fn}{result.args.length ? ` ← ${result.args.join(", ")}` : ""}</p>
            <div className="whitespace-pre-wrap rounded-md bg-muted px-3 py-2.5"><Mono copyable>{result.value}</Mono></div>
          </div>}
      </ResultPanel>}
    />
  );
}
