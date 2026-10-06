import { useEffect, useRef, useState } from "react";
import { Alert, Button, Card, Input, Space, Typography } from "antd";
import { importSessionIdentity, prepareEvmWrite } from "../../../../native/client.js";
import { useChainRpc } from "../../../../hooks/useChainRpc.js";
import { useSensitiveInput } from "../../../../hooks/useSensitiveInput.js";
import { useI18n } from "../../../../lib/i18n.jsx";
import ChainRpcSelector from "../../../shared/ChainRpcSelector.jsx";
import SensitiveField from "../../../shared/SensitiveField.jsx";
import WriteOperationPanel from "../../../shared/WriteOperationPanel.jsx";

export default function WalletTransfer() {
  const { locale } = useI18n();
  const zh = locale === "zh";
  const chain = useChainRpc();
  const privateKey = useSensitiveInput();
  const clearPrivateKey = privateKey.clear;
  const [identity, setIdentity] = useState(null);
  const [target, setTarget] = useState("");
  const [amount, setAmount] = useState("");
  const [operation, setOperation] = useState(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const view=useRef(null);
  useEffect(() => {const controller=new AbortController();view.current=controller;return () => controller.abort();}, [chain.chainKey, chain.rpc]);
  useEffect(() => {setBusy(false);setError("");setOperation(null);clearPrivateKey();}, [chain.chainKey, chain.rpc, clearPrivateKey]);
  const [draftContext, setDraftContext] = useState("");
  const context = `${chain.rpc}|${chain.chainId}|${target}|${amount}`;
  const prepare = async () => {
    const signal=view.current.signal;
    setBusy(true); setError(""); setOperation(null);
    try {
      const currentIdentity = privateKey.value ? await importSessionIdentity(privateKey.getOnce()) : identity;
      if (!currentIdentity) throw new Error(zh ? "请导入当前会话的签名私钥" : "Import a signing identity for this session");
      if (signal.aborted) return;
      setIdentity(currentIdentity);
      const record = await prepareEvmWrite({ endpoint: chain.rpc, expectedNetwork: chain.chainId, identityRef: currentIdentity.reference, intent: { kind: "transfer", to: target, amount } }, {signal});
      if (signal.aborted) return;
      setDraftContext(context); setOperation(record);
    } catch (cause) { if (!signal.aborted) setError(cause?.message || "Native Core request failed"); }
    finally { if (!signal.aborted) setBusy(false); }
  };
  return <Card title={zh ? "原生币转账" : "Native Transfer"}>
    <Space orientation="vertical" style={{ width: "100%" }}>
      <Alert type="warning" showIcon title={zh ? "链上写入" : "On-chain write"} description={zh ? "先准备并核对固定计划，再确认广播。已提交的交易可以在本页核对回执。" : "Prepare and inspect a frozen plan, then authorize broadcasting. Check pending receipts on this page."} />
      <ChainRpcSelector {...chain} disabled={busy} />
      <SensitiveField disabled={busy} {...privateKey} label={zh ? "会话签名私钥" : "Session signing key"} showWarning={false} />
      {identity && <Typography.Text copyable>{identity.address}</Typography.Text>}
      <Input aria-label={zh ? "目标地址" : "Recipient"} placeholder="0x..." value={target} onChange={(event) => setTarget(event.target.value)} disabled={busy} />
      <Input aria-label={zh ? "数量" : "Amount"} placeholder={zh ? "数量" : "Amount"} suffix={chain.symbol} value={amount} onChange={(event) => setAmount(event.target.value)} disabled={busy} />
      {error && <Alert type="error" title={error} />}
      <Button type="primary" loading={busy} onClick={prepare}>{zh ? "准备交易计划" : "Prepare transaction plan"}</Button>
      {draftContext === context && !privateKey.value && <WriteOperationPanel key={operation?.id} operation={operation} onChange={(record) => setOperation((current) => current?.id === record.id ? record : current)} />}
    </Space>
  </Card>;
}
