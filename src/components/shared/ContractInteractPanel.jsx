import React, { useEffect, useRef, useState } from "react";
import { Alert, Button, Card, Input, Select, Space, Typography, message } from "antd";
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

const { Text } = Typography;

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
  const [result, setResult] = useState("-");
  const [loading, setLoading] = useState(false);
  const view=useRef(null);
  useEffect(() => {const controller=new AbortController();view.current=controller;return () => controller.abort();}, [chain.chainKey, chain.rpc]);
  const [sessionIdentity, setSessionIdentity] = useState(null);
  const [writeOperation, setWriteOperation] = useState(null);
  const [writeContext, setWriteContext] = useState("");
  const [callError, setCallError] = useState("");

  useEffect(() => {setLoading(false);setCallError("");setResult("-");setWriteOperation(null);clearPrivateKey();}, [chain.chainKey, chain.rpc, clearPrivateKey]);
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
    setResult("-"); setWriteOperation(null);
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
        setResult(isEn ? "Prepared; review the transaction plan" : "准备完成，请核对固定交易计划");
        return;
      }
      if (signal.aborted) return;
      const output = stringifyResult(value);
      setResult(output || text.successResult);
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

  return (
    <Card title={text.title}>
      <Space orientation="vertical" size="middle" style={{ width: "100%" }}>
        <ChainRpcSelector {...chain} disabled={loading} />
        {callError && <Alert type="error" title={callError} />}
        {abiError && <Alert type="error" title={abiError} />}
        {writeContext === draftContext && !privateKey.value && <WriteOperationPanel key={writeOperation?.id} operation={writeOperation} onChange={(record) => setWriteOperation((current) => current?.id === record.id ? record : current)} />}

        <div className="grid grid-cols-1 gap-3 lg:grid-cols-2">
          <div className="space-y-2">
            <Text strong>{text.contractType}</Text>
            <Select
              style={{ width: "100%" }}
              options={presets.map((item) => ({
                label: getPresetName(item),
                value: item.key,
              }))}
              value={presetKey}
              onChange={(value) => {
                setPresetKey(value);
                setSelectedSignature("");
                setParams([]);
              }}
              disabled={loading}
            />
            {selectedPreset && (
              <Text type="secondary">{getPresetDescription(selectedPreset)}</Text>
            )}
          </div>
          <div className="space-y-2">
            <Text strong>{text.contractAddress}</Text>
            <Input
              value={contractAddress}
              onChange={(event) => setContractAddress(event.target.value)}
              placeholder="0x..."
              disabled={loading}
            />
          </div>
        </div>

        {!selectedPreset?.abi && (
          <div className="space-y-2">
            <Text strong>{text.abi}</Text>
            <Input.TextArea
              rows={5}
              value={customAbi}
              onChange={(event) => {
                setCustomAbi(event.target.value);
                setSelectedSignature("");
                setParams([]);
              }}
              placeholder={text.abiPlaceholder}
              disabled={loading}
            />
          </div>
        )}

        <div className="space-y-2">
          <Text strong>{text.functionLabel}</Text>
          <Select
            style={{ width: "100%" }}
            options={parsed.functions.map((fn) => ({
              label: `${fn.isReadOnly ? text.readFunction : text.writeFunction} · ${fn.signature}`,
              value: fn.signature,
            }))}
            value={selectedSignature || undefined}
            onChange={handleSelectFunction}
            placeholder={text.selectFunction}
            loading={abiLoading}
            disabled={loading || abiLoading || !parsed.functions.length}
          />
        </div>

        {selectedFunction?.inputs?.map((input, index) => (
          <div className="space-y-2" key={`${input.name}-${index}`}>
            <Text strong>{input.name || `${text.paramPrefix} ${index + 1}`} ({input.type})</Text>
            <Input
              value={params[index]}
              onChange={(event) => {
                const next = [...params];
                next[index] = event.target.value;
                setParams(next);
              }}
              disabled={loading}
            />
          </div>
        ))}

        {selectedFunction && !selectedFunction.isReadOnly && (
          <>
            <Alert type="warning" showIcon title={text.writeWarning} />
            <SensitiveField disabled={loading} {...privateKey} label={text.privateKeyLabel} showWarning={false} />
          </>
        )}

        <Space wrap>
          <Button type="primary" loading={loading} disabled={abiLoading || !!abiError || !selectedFunction} onClick={handleCall}>
            {selectedFunction?.isReadOnly ? text.callButton : isEn ? "Prepare write plan" : "准备写入计划"}
          </Button>
          <Text>{text.resultLabel}: {result}</Text>
        </Space>
      </Space>
    </Card>
  );
}
