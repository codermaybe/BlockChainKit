import { useEffect, useRef, useState } from "react";
import { Alert, Button, Input, Typography } from "antd";
import { importSessionIdentity, prepareEvmWrite } from "../../../../native/client.js";
import { useChainRpc } from "../../../../hooks/useChainRpc.js";
import { useSensitiveInput } from "../../../../hooks/useSensitiveInput.js";
import { useI18n } from "../../../../lib/i18n.jsx";
import ChainRpcSelector from "../../../shared/ChainRpcSelector.jsx";
import SensitiveField from "../../../shared/SensitiveField.jsx";
import WriteOperationPanel from "../../../shared/WriteOperationPanel.jsx";
import { Field, FormPanel, FormSection, ResultPanel, ToolLayout } from "../../../kit/workspace.jsx";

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
  const showPlan = draftContext === context && !privateKey.value && !!operation;
  return <ToolLayout
    form={<FormPanel footer={<>
      {error && <Alert type="error" showIcon title={error} />}
      <Button type="primary" block loading={busy} onClick={prepare}>{zh ? "准备交易计划" : "Prepare transaction plan"}</Button>
    </>}>
      <FormSection title={zh ? "网络" : "Network"}>
        <ChainRpcSelector {...chain} disabled={busy} />
      </FormSection>
      <FormSection title={zh ? "签名身份" : "Signer"}>
        <SensitiveField disabled={busy} {...privateKey} label={zh ? "会话签名私钥" : "Session signing key"} showWarning={false}
          hint={identity && !privateKey.value ? null : (zh ? "私钥只交给 Rust 会话，导入后立即从界面清除。" : "The key goes only to the Rust session and is cleared from the view after import.")} />
        {identity && <div className="flex min-w-0 items-center gap-2 rounded-md bg-muted px-3 py-2 text-xs">
          <span className="shrink-0 text-muted-foreground">{zh ? "当前签名地址" : "Signing address"}</span>
          <Typography.Text copyable className="min-w-0 !font-mono !text-xs">{identity.address}</Typography.Text>
        </div>}
      </FormSection>
      <FormSection title={zh ? "转账" : "Transfer"}>
        <Field label={zh ? "目标地址" : "Recipient"}>
          <Input aria-label={zh ? "目标地址" : "Recipient"} placeholder="0x..." value={target} onChange={(event) => setTarget(event.target.value)} disabled={busy} className="font-mono" />
        </Field>
        <Field label={zh ? "数量" : "Amount"}>
          <Input aria-label={zh ? "数量" : "Amount"} placeholder="0.0" suffix={chain.symbol} value={amount} onChange={(event) => setAmount(event.target.value)} disabled={busy} inputMode="decimal" />
        </Field>
      </FormSection>
    </FormPanel>}
    result={<ResultPanel title={zh ? "交易计划" : "Transaction plan"} empty={!showPlan}
      emptyText={zh ? "填写左侧信息并准备计划。计划会冻结 nonce、Gas 与费用上限，核对无误后再确认广播。" : "Fill in the form and prepare a plan. It freezes nonce, gas, and fee caps; authorize broadcasting after review."}>
      {showPlan && <WriteOperationPanel key={operation?.id} operation={operation} onChange={(record) => setOperation((current) => current?.id === record.id ? record : current)} />}
    </ResultPanel>}
  />;
}
