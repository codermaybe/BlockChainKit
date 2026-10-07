import React, { useEffect, useRef, useState } from "react";
import { Alert, Button, Input, Select, Typography, message } from "antd";
import { CONTRACT_PRESETS } from "../../config/abis.js";
import { LOG_CATEGORY } from "../../config/categories.js";
import { useAbiDescription } from "../../hooks/useAbiDescription.js";
import { useChainRpc } from "../../hooks/useChainRpc.js";
import { useSensitiveInput } from "../../hooks/useSensitiveInput.js";
import { useI18n } from "../../lib/i18n.jsx";
import { useTaskLog } from "../../state/TaskLogContext";
import ChainRpcSelector from "./ChainRpcSelector.jsx";
import SensitiveField from "./SensitiveField.jsx";
import { importSessionIdentity, prepareEvmWrite, startAccountInspection, waitForOperation } from "../../native/client.js";

import WriteOperationPanel from "./WriteOperationPanel.jsx";
import { Field, FormPanel, FormSection, Hint, ResultPanel, StateTag, ToolLayout } from "../kit/workspace.jsx";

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

export default function ContractInteractPanel({ presets = CONTRACT_PRESETS }) {
  const { locale } = useI18n();
  const text = TEXT[locale] || TEXT.zh;
  const isEn = locale === "en";
  const chain = useChainRpc();
  const privateKey = useSensitiveInput();
  const clearPrivateKey = privateKey.clear;
  const { addLog } = useTaskLog();
  const [presetKey, setPresetKey] = useState(presets[0]?.key || "general");
  const [contractAddress, setContractAddress] = useState("");
  const [customAbi, setCustomAbi] = useState("");
  const [selectedSignature, setSelectedSignature] = useState("");
  const [params, setParams] = useState([]);
  const [result, setResult] = useState(null);
  const [loading, setLoading] = useState(false);
  const view=useRef(null);
  useEffect(() => {const controller=new AbortController();view.current=controller;return () => controller.abort();}, [chain.chainKey, chain.rpc]);
  const [sessionIdentity, setSessionIdentity] = useState(null);
  const [writeOperation, setWriteOperation] = useState(null);
  const [writeContext, setWriteContext] = useState("");
  const [callError, setCallError] = useState("");

  useEffect(() => {setLoading(false);setCallError("");setResult(null);setWriteOperation(null);clearPrivateKey();}, [chain.chainKey, chain.rpc, clearPrivateKey]);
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

  const { description: parsed, error: abiError, loading: abiLoading } = useAbiDescription(abiInput);

  const selectedFunction = parsed.functions.find(
    (item) => item.signature === selectedSignature
  );

  const handleSelectFunction = (signature) => {
    const fn = parsed.functions.find((item) => item.signature === signature);
    setSelectedSignature(signature);
    setParams((fn?.inputs || []).map(() => ""));
  };

  const handleCall = async () => {
    const signal=view.current.signal;
    if (!contractAddress.trim()) {
      message.error(text.addressRequired);
      return;
    }
    if (!selectedFunction) {
      message.error(text.functionRequired);
      return;
    }

    setLoading(true);
    setCallError("");
    setResult(null); setWriteOperation(null);
    addLog({
      level: "info",
      category: LOG_CATEGORY.CONTRACT,
      message: text.callStarted,
      meta: { chainKey: chain.chainKey, fn: selectedFunction.name },
    });

    try {
      let value;
      if (selectedFunction.isReadOnly) {
        const operation = await startAccountInspection({
          endpoint: chain.rpc,
          expectedNetwork: String(chain.chainId),
          method: "contract_call",
          to: contractAddress,
          abi: abiInput,
          functionName: selectedFunction.signature,
          args: params,
        });
        const completed = await waitForOperation(operation, {signal});
        if (completed.result?.kind !== "contract_call") throw new Error(isEn ? "Contract read result missing" : "合约读取结果缺失");
        value = completed.result.value;
      } else {
        const identity = privateKey.value ? await importSessionIdentity(privateKey.getOnce()) : sessionIdentity;
        if (!identity) throw new Error(isEn ? "Import a session signing identity" : "请导入会话签名身份");
        if (signal.aborted) return;
        setSessionIdentity(identity);
        const prepared = await prepareEvmWrite({ endpoint: chain.rpc, expectedNetwork: chain.chainId, identityRef: identity.reference, intent: { kind: "contract_call", to: contractAddress, abi: abiInput, function: selectedFunction.signature, args: params } }, {signal});
        if (signal.aborted) return;
        setWriteContext(draftContext);
        setWriteOperation(prepared);
        return;
      }
      if (signal.aborted) return;
      const output = stringifyResult(value);
      setResult({ fn: selectedFunction.signature, args: [...params], value: output || text.successResult });
      addLog({
        level: "success",
        category: LOG_CATEGORY.CONTRACT,
        message: text.callSucceeded,
        meta: { chainKey: chain.chainKey, fn: selectedFunction.name },
      });
      message.success(text.successResult);
    } catch (error) {
      if (signal.aborted) return;
      setCallError(error?.message || text.callFailed);
      addLog({
        level: "error",
        category: LOG_CATEGORY.CONTRACT,
        message: text.callFailed,
        meta: { chainKey: chain.chainKey, error: error?.message || text.unknownError },
      });
      message.error(error?.message || text.callFailed);
    } finally {
      if (!signal.aborted) setLoading(false);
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
        <Button type="primary" block danger={isWrite} loading={loading} disabled={abiLoading || !!abiError || !selectedFunction} onClick={handleCall}>
          {isWrite ? (isEn ? "Prepare write plan" : "准备写入计划") : text.callButton}
        </Button>
      </>}>
        <FormSection title={isEn ? "Network" : "网络"}>
          <ChainRpcSelector {...chain} disabled={loading} />
        </FormSection>
        <FormSection title={isEn ? "Contract" : "合约"}>
          <Field label={text.contractType} hint={getPresetDescription(selectedPreset)}>
            <Select
              aria-label={text.contractType}
              style={{ width: "100%" }}
              options={presets.map((item) => ({ label: getPresetName(item), value: item.key }))}
              value={presetKey}
              onChange={(value) => { setPresetKey(value); setSelectedSignature(""); setParams([]); }}
              disabled={loading}
            />
          </Field>
          <Field label={text.contractAddress}>
            <Input aria-label={text.contractAddress} value={contractAddress} onChange={(event) => setContractAddress(event.target.value)} placeholder="0x..." disabled={loading} className="font-mono" />
          </Field>
          {!selectedPreset?.abi && (
            <Field label={text.abi}>
              <Input.TextArea
                aria-label={text.abi}
                rows={4}
                value={customAbi}
                onChange={(event) => { setCustomAbi(event.target.value); setSelectedSignature(""); setParams([]); }}
                placeholder={text.abiPlaceholder}
                disabled={loading}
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
            disabled={loading || abiLoading || !parsed.functions.length}
          />
          {selectedFunction?.inputs?.map((input, index) => (
            <Field key={`${input.name}-${index}`} label={input.name || `${text.paramPrefix} ${index + 1}`} extra={<span className="font-mono">{input.type}</span>}>
              <Input
                aria-label={input.name || `${text.paramPrefix} ${index + 1}`}
                value={params[index]}
                onChange={(event) => { const next = [...params]; next[index] = event.target.value; setParams(next); }}
                placeholder={input.type}
                disabled={loading}
                className="font-mono"
              />
            </Field>
          ))}
          {selectedFunction && !selectedFunction.inputs?.length && <p className="m-0 text-xs text-muted-foreground">{isEn ? "This function takes no parameters." : "该函数无需参数。"}</p>}
        </FormSection>
        {isWrite && (
          <FormSection title={isEn ? "Signer" : "签名身份"}>
            <Hint tone="warning">{text.writeWarning}</Hint>
            <SensitiveField disabled={loading} {...privateKey} label={text.privateKeyLabel} showWarning={false} />
          </FormSection>
        )}
      </FormPanel>}
      result={<ResultPanel title={showWrite ? (isEn ? "Transaction plan" : "交易计划") : text.resultLabel} empty={!showWrite && !result}
        emptyText={isEn ? "Read functions return their value here. Write functions produce a frozen plan to review before broadcasting." : "读函数的返回值显示在这里；写函数会生成固定交易计划，核对后再确认广播。"}>
        {showWrite ? <WriteOperationPanel key={writeOperation?.id} operation={writeOperation} onChange={(record) => setWriteOperation((current) => current?.id === record.id ? record : current)} />
          : result && <div className="flex flex-col gap-3">
            <p className="m-0 break-all font-mono text-xs text-muted-foreground">{result.fn}{result.args.length ? ` ← ${result.args.join(", ")}` : ""}</p>
            <Typography.Paragraph copyable={{ text: result.value }} className="!mb-0 whitespace-pre-wrap break-all rounded-md bg-muted px-3 py-2.5 font-mono !text-[13px]">{result.value}</Typography.Paragraph>
          </div>}
      </ResultPanel>}
    />
  );
}
