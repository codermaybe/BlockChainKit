import { useToolActive } from "../../../../state/ToolLifecycleContext.jsx";
import { lazy, Suspense, useEffect, useRef, useState } from "react";
import { Alert, Button, Input } from "antd";
import { prepareAdvancedTransfer } from "../../../../native/advancedTransfer.js";
import { prepareEvmWrite } from "../../../../native/client.js";
import { useChainRpc } from "../../../../hooks/useChainRpc.js";
import { useSensitiveInput } from "../../../../hooks/useSensitiveInput.js";
import { useSessionIdentity } from "../../../../hooks/useSessionIdentity.js";
import { useI18n } from "../../../../lib/i18n.jsx";
import ChainRpcSelector from "../../../shared/ChainRpcSelector.jsx";
import AddressInput from "../../../shared/AddressInput.jsx";
import SessionIdentityControl from "../../../shared/SessionIdentityControl.jsx";
import WriteOperationPanel from "../../../shared/WriteOperationPanel.jsx";
import ToolTabs from "../../../shared/ToolTabs.jsx";
import { transactionRescueHandoff } from "../../../shared/transactionRescueHandoff.js";
import { useToolNavigation } from "../../../../state/ToolNavigationContext.jsx";
import { AdvancedOptions, Field, FormPanel, FormSection, ResultPanel, ToolLayout } from "../../../kit/workspace.jsx";

const StuckTransactionPanel = lazy(() => import("./StuckTransactionPanel.jsx"));

export default function WalletTransfer({ active: requestedActive = true }) {
  const active = useToolActive(requestedActive);
  const { locale } = useI18n();
  const { request } = useToolNavigation();
  const [tab, setTab] = useState("transfer");
  const [draft, setDraft] = useState(null);
  const consumed = useRef(null);
  useEffect(() => {
    if (!active || request?.id !== "transfer" || !request.token || consumed.current === request.token) return;
    const handoff = transactionRescueHandoff(request.payload);
    if (!handoff) return;
    consumed.current = request.token;
    setDraft({ token: request.token, hash: handoff.hash, address: handoff.address, action: handoff.action,
      endpoint: handoff.connection.rpc, expectedNetwork: handoff.connection.chainId });
    setTab("rescue");
  }, [active, request]);
  return <ToolTabs active={active} activeKey={tab} onChange={setTab} items={[
    { key: "transfer", label: locale === "zh" ? "转账" : "Transfer", children: <TransferForm /> },
    { key: "rescue", label: locale === "zh" ? "卡单处理" : "Stuck transactions", children: <Suspense fallback={<p role="status">{locale === "zh" ? "正在打开卡单处理…" : "Opening stuck transactions…"}</p>}><StuckTransactionPanel draft={draft} /></Suspense> },
  ]} />;
}

export function TransferForm({ active: requestedActive = true }) {
  const active = useToolActive(requestedActive);
  const { locale } = useI18n();
  const zh = locale === "zh";
  const chain = useChainRpc();
  const privateKey = useSensitiveInput("", active);
  const clearPrivateKey = privateKey.clear;
  const session = useSessionIdentity(active);
  const { forgetting } = session;
  const [target, setTarget] = useState("");
  const [amount, setAmount] = useState("");
  const [advanced, setAdvanced] = useState({ nonce: "", gas_limit: "", max_fee_per_gas_gwei: "", max_priority_fee_per_gas_gwei: "", gas_price_gwei: "", data: "" });
  const [operation, setOperation] = useState(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const view=useRef(null);
  const pending = useRef(false);
  useEffect(() => {
    const controller = new AbortController(); view.current = controller; pending.current = false; setBusy(false);
    if (!active) controller.abort();
    return () => { controller.abort(); view.current?.abort(); };
  }, [chain.chainKey, chain.rpc, active]);
  useEffect(() => {pending.current=false;setBusy(false);setError("");setOperation(null);clearPrivateKey();}, [chain.chainKey, chain.rpc, clearPrivateKey]);
  const [draftContext, setDraftContext] = useState("");
  const context = JSON.stringify([chain.rpc, chain.chainId, target, amount, advanced]);
  const invalidateDraft = () => { setOperation(null); setDraftContext(""); };
  const editAdvanced = (key, value) => {
    invalidateDraft();
    setAdvanced((current) => ({ ...current, [key]: value }));
  };
  const forget = async () => {
    if (!active || view.current?.signal.aborted || pending.current || forgetting) return;
    pending.current = true;
    view.current.abort();
    view.current = new AbortController();
    const signal = view.current.signal;
    clearPrivateKey(); setOperation(null); setError("");
    try { await session.forgetIdentity(); }
    finally { if (!signal.aborted) pending.current = false; }
  };
  const prepare = async () => {
    if (!active || view.current?.signal.aborted || pending.current || forgetting) return;
    pending.current = true;
    const signal=view.current.signal;
    setBusy(true); setError(""); setOperation(null);
    try {
      const currentIdentity = await session.getIdentity(privateKey.getOnce(), { signal });
      if (signal.aborted) return;
      if (!currentIdentity) throw new Error(zh ? "请导入当前会话的签名私钥" : "Import a signing identity for this session");
      const options = Object.fromEntries(Object.entries(advanced).filter(([, value]) => value !== ""));
      const custom = Object.keys(options).length > 0;
      const record = await (custom ? prepareAdvancedTransfer : prepareEvmWrite)({ endpoint: chain.rpc, expectedNetwork: chain.chainId, identityRef: currentIdentity.reference,
        intent: custom ? { kind: "advanced_transfer", to: target, amount, options } : { kind: "transfer", to: target, amount } }, {signal});
      if (signal.aborted) return;
      setDraftContext(context); setOperation(record);
    } catch (cause) { if (!signal.aborted) setError(cause?.message || "Native Core request failed"); }
    finally { if (!signal.aborted) { pending.current = false; setBusy(false); } }
  };
  const showPlan = draftContext === context && !privateKey.value && !!operation;
  return <ToolLayout
    form={<FormPanel footer={<>
      {error && <Alert type="error" showIcon title={error} />}
      <Button type="primary" block loading={busy} disabled={forgetting} onClick={prepare}>{zh ? "准备交易计划" : "Prepare transaction plan"}</Button>
    </>}>
      <FormSection title={zh ? "网络" : "Network"}>
        <ChainRpcSelector {...chain} disabled={busy || forgetting} />
      </FormSection>
      <FormSection title={zh ? "签名身份" : "Signer"}>
        <SessionIdentityControl active={active} session={session} secret={privateKey} disabled={busy} onForget={forget} onChangeIdentity={() => setOperation(null)} />
      </FormSection>
      <FormSection title={zh ? "转账" : "Transfer"}>
        <Field label={zh ? "目标地址" : "Recipient"}>
          <AddressInput chainId={chain.chainId} aria-label={zh ? "目标地址" : "Recipient"} placeholder="0x..." value={target} onChange={(event) => { invalidateDraft(); setTarget(event.target.value); }} disabled={busy} className="font-mono" />
        </Field>
        <Field label={zh ? "数量" : "Amount"}>
          <Input aria-label={zh ? "数量" : "Amount"} placeholder="0.0" suffix={chain.symbol} value={amount} onChange={(event) => { invalidateDraft(); setAmount(event.target.value); }} disabled={busy} inputMode="decimal" onPressEnter={(event) => { if (!event.nativeEvent?.isComposing) void prepare(); }} />
        </Field>
      </FormSection>
      <FormSection>
        <AdvancedOptions title={zh ? "高级选项" : "Advanced options"} summary={zh ? "留空自动估算" : "Leave blank for automatic quotes"}>
          {[
            ["nonce", "Nonce"], ["gas_limit", "Gas limit"],
            ["max_fee_per_gas_gwei", "Max fee (Gwei)"], ["max_priority_fee_per_gas_gwei", "Priority fee (Gwei)"],
            ["gas_price_gwei", zh ? "Legacy Gas price（Gwei，与 1559 互斥）" : "Legacy gas price (Gwei, exclusive with 1559)"],
          ].map(([key, label]) => <Field key={key} label={label}><Input aria-label={label} value={advanced[key]} disabled={busy} inputMode="decimal"
            onChange={(event) => editAdvanced(key, event.target.value)} /></Field>)}
          <Field label="Data (hex)"><Input.TextArea aria-label="Data (hex)" value={advanced.data} placeholder="0x" disabled={busy} autoSize={{ minRows: 2, maxRows: 6 }}
            onChange={(event) => editAdvanced("data", event.target.value)} /></Field>
        </AdvancedOptions>
      </FormSection>
    </FormPanel>}
    result={<ResultPanel title={zh ? "交易计划" : "Transaction plan"} empty={!showPlan}
      emptyText={zh ? "准备后在此核对交易" : "Prepare a transaction to review it here."}>
      {showPlan && <WriteOperationPanel active={active} key={operation?.id} operation={operation} onChange={(record) => setOperation((current) => current?.id === record.id ? record : current)} />}
    </ResultPanel>}
  />;
}
