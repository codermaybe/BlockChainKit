import { useEffect, useRef, useState } from "react";
import { Alert, Button, Input, Radio, Typography } from "antd";
import { importSessionIdentity, prepareEvmWriteBatch } from "../../../native/client.js";
import { useChainRpc } from "../../../hooks/useChainRpc.js";
import { useSensitiveInput } from "../../../hooks/useSensitiveInput.js";
import { useI18n } from "../../../lib/i18n.jsx";
import ChainRpcSelector from "../../shared/ChainRpcSelector.jsx";
import SensitiveField from "../../shared/SensitiveField.jsx";
import BatchOperationPanel from "../../shared/BatchOperationPanel.jsx";
import { Field, FormPanel, FormSection, Hint, ResultPanel, ToolLayout } from "../../kit/workspace.jsx";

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
  const rows = recipients.split(/\r?\n/).filter((line) => line.trim()).length;
  const showBatch = batch && draftContext === context && !privateKey.value;
  return <ToolLayout
    form={<FormPanel footer={<>
      {error && <Alert type="error" showIcon title={error} />}
      <Button type="primary" block loading={busy} onClick={prepare}>{zh ? "准备固定批次" : "Prepare frozen batch"}</Button>
    </>}>
      <FormSection title={zh ? "网络" : "Network"}>
        <ChainRpcSelector {...chain} disabled={busy} />
      </FormSection>
      <FormSection title={zh ? "签名身份" : "Signer"}>
        <SensitiveField disabled={busy} {...privateKey} label={zh ? "会话签名私钥" : "Session signing key"} showWarning={false} />
        {identity && <div className="flex min-w-0 items-center gap-2 rounded-md bg-muted px-3 py-2 text-xs">
          <span className="shrink-0 text-muted-foreground">{zh ? "当前签名地址" : "Signing address"}</span>
          <Typography.Text copyable className="min-w-0 !font-mono !text-xs">{identity.address}</Typography.Text>
        </div>}
      </FormSection>
      <FormSection title={zh ? "资产与接收方" : "Asset and recipients"}>
        <Radio.Group value={assetType} onChange={(event) => setAssetType(event.target.value)} disabled={busy} optionType="button" buttonStyle="solid" options={[{ label: zh ? `原生币 ${chain.symbol || ""}`.trim() : `Native ${chain.symbol || ""}`.trim(), value: "native" }, { label: "ERC20", value: "erc20" }]} />
        {assetType === "erc20" && <Field label={zh ? "代币合约" : "Token contract"}><Input aria-label={zh ? "代币合约" : "Token contract"} value={token} onChange={(event) => setToken(event.target.value)} disabled={busy} placeholder="0x..." className="font-mono" /></Field>}
        <Field label={zh ? "接收地址与数量" : "Recipients and amounts"} extra={`${rows} / 50`} hint={zh ? "每行一笔：地址,数量（逗号或空格分隔）。" : "One transfer per row: address,amount (comma or space)."}>
          <Input.TextArea aria-label={zh ? "接收地址与数量" : "Recipients and amounts"} rows={8} value={recipients} onChange={(event) => setRecipients(event.target.value)} disabled={busy} placeholder={"0xRecipient,0.1\n0xRecipient,0.25"} className="font-mono !text-xs" />
        </Field>
      </FormSection>
    </FormPanel>}
    result={<ResultPanel title={zh ? "批次计划" : "Batch plan"} empty={!showBatch} emptyText={zh ? "准备后显示固定批次的总额、手续费上限与每笔明细，核对后一次确认整个批次。" : "Once prepared, the frozen batch shows totals, fee caps and each transfer. Authorize the whole batch after review."}>
      {showBatch && <BatchOperationPanel key={batch.operation.id} batch={batch} />}
      {showBatch && <Hint tone="warning" className="mt-4">{zh ? "结果不确定时会停止后续发送；停止批次不会撤回已广播的交易。离开页面后可在任务中心核对回执。" : "Uncertain outcomes stop further sends. Stopping cannot recall broadcast transactions. Check receipts in the task center after leaving."}</Hint>}
    </ResultPanel>}
  />;
}
