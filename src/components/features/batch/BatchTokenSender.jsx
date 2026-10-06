import { useEffect, useRef, useState } from "react";
import { Alert, Button, Card, Input, Radio, Space, Typography } from "antd";
import { importSessionIdentity, prepareEvmWriteBatch } from "../../../native/client.js";
import { useChainRpc } from "../../../hooks/useChainRpc.js";
import { useSensitiveInput } from "../../../hooks/useSensitiveInput.js";
import { useI18n } from "../../../lib/i18n.jsx";
import ChainRpcSelector from "../../shared/ChainRpcSelector.jsx";
import SensitiveField from "../../shared/SensitiveField.jsx";
import BatchOperationPanel from "../../shared/BatchOperationPanel.jsx";

export default function BatchTokenSender() {
  const { locale } = useI18n();
  const zh = locale === "zh";
  const chain = useChainRpc();
  const privateKey = useSensitiveInput();
  const clearPrivateKey = privateKey.clear;
  const [identity, setIdentity] = useState(null);
  const [assetType, setAssetType] = useState("native");
  const [token, setToken] = useState("");
  const [recipients, setRecipients] = useState("");
  const [batch, setBatch] = useState(null);
  const [draftContext, setDraftContext] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const view=useRef(null);
  useEffect(() => {const controller=new AbortController();view.current=controller;return () => controller.abort();}, [chain.chainKey, chain.rpc]);
  useEffect(() => {setBusy(false);setError("");setBatch(null);clearPrivateKey();}, [chain.chainKey, chain.rpc, clearPrivateKey]);
  const context = JSON.stringify([chain.rpc, chain.chainId, assetType, token, recipients]);
  const prepare = async () => {
    const signal=view.current.signal;
    setBusy(true); setError(""); setBatch(null);
    try {
      // Splitting input is presentation work; Native Core validates and executes.
      const intents = recipients.split(/\r?\n/).filter((line) => line.trim()).map((line) => {
        const [to, amount, extra] = line.trim().split(/[,\s]+/);
        if (!to || !amount || extra) throw new Error(zh ? "每行填写接收地址和数量" : "Each row requires a recipient and amount");
        return assetType === "native" ? { kind: "transfer", to, amount } : { kind: "token_transfer", token, to, amount };
      });
      const current = privateKey.value ? await importSessionIdentity(privateKey.getOnce()) : identity;
      if (!current) throw new Error(zh ? "请导入当前会话的签名私钥" : "Import a signing identity for this session");
      if (signal.aborted) return;
      setIdentity(current);
      const result = await prepareEvmWriteBatch({ endpoint: chain.rpc, expectedNetwork: chain.chainId, identityRef: current.reference, intents }, {signal});
      if (signal.aborted) return;
      setDraftContext(context); setBatch(result);
    } catch (cause) { if (!signal.aborted) setError(cause.message); }
    finally { if (!signal.aborted) setBusy(false); }
  };
  return <Card title={zh ? "批量转账" : "Batch transfers"}>
    <Space orientation="vertical" style={{ width: "100%" }}>
      <Alert type="warning" showIcon title={zh ? "一次确认固定批次，每笔交易独立记录" : "Authorize a frozen batch; each transaction has its own record"} description={zh ? "每批最多 50 项，使用同一签名身份和网络。结果不确定时停止后续发送；停止批次不会撤回已广播交易。离开此页面后，可在任务中心查看记录和核对回执。" : "Up to 50 children, one signing identity and network. Uncertain outcomes stop further sends. Stopping cannot recall submitted transactions. Reopen records and check receipts in the task center."} />
      <ChainRpcSelector {...chain} disabled={busy} />
      <SensitiveField disabled={busy} {...privateKey} label={zh ? "会话签名私钥" : "Session signing key"} showWarning={false} />
      {identity && <Typography.Text copyable>{identity.address}</Typography.Text>}
      <Radio.Group value={assetType} onChange={(event) => setAssetType(event.target.value)} disabled={busy} options={[{ label: zh ? "原生币" : "Native asset", value: "native" }, { label: "ERC20", value: "erc20" }]} />
      {assetType === "erc20" && <Input aria-label={zh ? "代币合约" : "Token contract"} value={token} onChange={(event) => setToken(event.target.value)} disabled={busy} placeholder="0x..." />}
      <Input.TextArea aria-label={zh ? "接收地址与数量" : "Recipients and amounts"} rows={8} value={recipients} onChange={(event) => setRecipients(event.target.value)} disabled={busy} placeholder={zh ? "每行：0x接收地址,数量" : "Each row: 0xRecipient,amount"} />
      {error && <Alert type="error" title={error} />}
      <Button type="primary" loading={busy} onClick={prepare}>{zh ? "准备固定批次" : "Prepare frozen batch"}</Button>
      {batch && draftContext === context && !privateKey.value && <BatchOperationPanel key={batch.operation.id} batch={batch} />}
    </Space>
  </Card>;
}
