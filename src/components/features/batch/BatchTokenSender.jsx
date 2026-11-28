import { useToolActive } from "../../../state/ToolLifecycleContext.jsx";
import { useEffect, useRef, useState } from "react";
import { Alert, Button, Input, Segmented } from "antd";
import { prepareEvmWriteBatch } from "../../../native/client.js";
import { useChainRpc } from "../../../hooks/useChainRpc.js";
import { useSensitiveInput } from "../../../hooks/useSensitiveInput.js";
import { useSessionIdentity } from "../../../hooks/useSessionIdentity.js";
import { useI18n } from "../../../lib/i18n.jsx";
import ChainRpcSelector from "../../shared/ChainRpcSelector.jsx";
import SessionIdentityControl from "../../shared/SessionIdentityControl.jsx";
import BatchOperationPanel from "../../shared/BatchOperationPanel.jsx";
import TextFileImport from "../../shared/TextFileImport.jsx";
import { Field, FormPanel, FormSection, ResultPanel, ToolLayout } from "../../kit/workspace.jsx";

export default function BatchTokenSender({ active: requestedActive = true }) {
  const active = useToolActive(requestedActive);
  const { locale } = useI18n();
  const zh = locale === "zh";
  const chain = useChainRpc();
  const privateKey = useSensitiveInput("", active);
  const clearPrivateKey = privateKey.clear;
  const session = useSessionIdentity(active);
  const { forgetting } = session;
  const [assetType, setAssetType] = useState("native");
  const [token, setToken] = useState("");
  const [recipients, setRecipients] = useState("");
  const [batch, setBatch] = useState(null);
  const [draftContext, setDraftContext] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const view=useRef(null);
  const pending = useRef(false);
  useEffect(() => {
    const controller = new AbortController(); view.current = controller; pending.current = false; setBusy(false);
    if (!active) controller.abort();
    return () => { controller.abort(); view.current?.abort(); };
  }, [chain.chainKey, chain.rpc, active]);
  useEffect(() => {pending.current=false;setBusy(false);setError("");setBatch(null);clearPrivateKey();}, [chain.chainKey, chain.rpc, clearPrivateKey]);
  const context = JSON.stringify([chain.rpc, chain.chainId, assetType, token, recipients]);
  const forget = async () => {
    if (!active || view.current?.signal.aborted || pending.current || forgetting) return;
    pending.current = true;
    view.current.abort();
    view.current = new AbortController();
    const signal = view.current.signal;
    clearPrivateKey(); setBatch(null); setError("");
    try { await session.forgetIdentity(); }
    finally { if (!signal.aborted) pending.current = false; }
  };
  const prepare = async () => {
    if (!active || view.current?.signal.aborted || pending.current || forgetting) return;
    pending.current = true;
    const signal=view.current.signal;
    setBusy(true); setError(""); setBatch(null);
    try {
      // Splitting input is presentation work; Native Core validates and executes.
      const intents = recipients.split(/\r?\n/).filter((line) => line.trim()).map((line) => {
        const [to, amount, extra] = line.trim().split(/[,\s]+/);
        if (!to || !amount || extra) throw new Error(zh ? "每行填写接收地址和数量" : "Each row requires a recipient and amount");
        return assetType === "native" ? { kind: "transfer", to, amount } : { kind: "token_transfer", token, to, amount };
      });
      const current = await session.getIdentity(privateKey.getOnce(), { signal });
      if (signal.aborted) return;
      if (!current) throw new Error(zh ? "请导入当前会话的签名私钥" : "Import a signing identity for this session");
      const result = await prepareEvmWriteBatch({ endpoint: chain.rpc, expectedNetwork: chain.chainId, identityRef: current.reference, intents }, {signal});
      if (signal.aborted) return;
      setDraftContext(context); setBatch(result);
    } catch (cause) { if (!signal.aborted) setError(cause.message); }
    finally { if (!signal.aborted) { pending.current = false; setBusy(false); } }
  };
  const rows = recipients.split(/\r?\n/).filter((line) => line.trim()).length;
  const showBatch = batch && draftContext === context && !privateKey.value;
  return <ToolLayout
    form={<FormPanel footer={<>
      {error && <Alert type="error" showIcon title={error} />}
      <Button type="primary" block loading={busy} disabled={forgetting} onClick={prepare}>{zh ? "准备批次" : "Prepare batch"}</Button>
    </>}>
      <FormSection title={zh ? "网络" : "Network"}>
        <ChainRpcSelector {...chain} disabled={busy || forgetting} />
      </FormSection>
      <FormSection title={zh ? "签名身份" : "Signer"}>
        <SessionIdentityControl active={active} session={session} secret={privateKey} disabled={busy} onForget={forget} onChangeIdentity={() => setBatch(null)} />
      </FormSection>
      <FormSection title={zh ? "资产与接收方" : "Asset and recipients"}>
        <Segmented block value={assetType} onChange={setAssetType} disabled={busy} options={[{ label: zh ? `原生币 ${chain.symbol || ""}`.trim() : `Native ${chain.symbol || ""}`.trim(), value: "native" }, { label: "ERC20", value: "erc20" }]} />
        {assetType === "erc20" && <Field label={zh ? "代币合约" : "Token contract"}><Input aria-label={zh ? "代币合约" : "Token contract"} value={token} onChange={(event) => setToken(event.target.value)} disabled={busy} placeholder="0x..." className="font-mono" /></Field>}
        <Field label={zh ? "接收地址与数量" : "Recipients and amounts"} extra={`${rows} / 50`} hint={zh ? "每行一笔：地址,数量（逗号或空格分隔）。" : "One transfer per row: address,amount (comma or space)."}>
          <Input.TextArea aria-label={zh ? "接收地址与数量" : "Recipients and amounts"} rows={8} value={recipients} onChange={(event) => setRecipients(event.target.value)} disabled={busy} placeholder={"0xRecipient,0.1\n0xRecipient,0.25"} className="font-mono !text-xs" />
        </Field>
        <TextFileImport disabled={busy || forgetting} onImport={setRecipients} draftKey={context} />
      </FormSection>
    </FormPanel>}
    result={<ResultPanel title={zh ? "批次计划" : "Batch plan"} empty={!showBatch} emptyText={zh ? "准备后在此核对批次" : "Prepare a batch to review it here."}>
      {showBatch && <BatchOperationPanel active={active} key={batch.operation.id} batch={batch} />}
    </ResultPanel>}
  />;
}
