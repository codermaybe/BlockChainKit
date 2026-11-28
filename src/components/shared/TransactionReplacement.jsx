import { useEffect, useRef, useState } from "react";
import { Alert, Button, Input } from "antd";
import { prepareTransactionReplacement } from "../../native/advancedTransfer.js";
import { useSensitiveInput } from "../../hooks/useSensitiveInput.js";
import { useSessionIdentity } from "../../hooks/useSessionIdentity.js";
import { useToolActive } from "../../state/ToolLifecycleContext.jsx";
import { useI18n } from "../../lib/i18n.jsx";
import { Field, Hint, Mono } from "../kit/workspace.jsx";
import SessionIdentityControl from "./SessionIdentityControl.jsx";

const TEXT = {
  zh: { speed: "准备同 Nonce 加速", cancel: "准备 0 原生币自转取消", increase: "费率增加（%）", sender: "需使用原发送身份", hint: "默认将原费率提高 20%，EIP-1559 两项同时提高。替换能否被节点接受取决于节点策略；原交易仍可能先被确认。准备后需要再次核对并确认广播。", missing: "请导入原交易的签名身份", back: "收起" },
  en: { speed: "Prepare speed-up", cancel: "Prepare zero-value self-transfer", increase: "Fee increase (%)", sender: "Original signing identity required", hint: "Fees default to a 20% increase, including both EIP-1559 fees. Node acceptance depends on its policy; the original transaction may confirm first. Review and confirm the new plan before broadcasting.", missing: "Import the original signing identity", back: "Close" },
};

export default function TransactionReplacement({ operation, action, onPrepared, onClose, onInvalidate, active: requestedActive = true }) {
  const active = useToolActive(requestedActive);
  const { locale } = useI18n();
  const text = TEXT[locale] || TEXT.en;
  const secret = useSensitiveInput("", active);
  const session = useSessionIdentity(active);
  const [increase, setIncrease] = useState("20");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const view = useRef(null);
  const request = useRef(null);
  const pending = useRef(false);
  useEffect(() => {
    const controller = new AbortController();
    view.current = controller;
    pending.current = false;
    setBusy(false);
    setError("");
    if (!active) controller.abort();
    return () => controller.abort();
  }, [active, operation.id, action]);
  const prepare = async () => {
    const signal = view.current?.signal;
    if (!active || signal?.aborted || pending.current || session.forgetting) return;
    pending.current = true;
    setBusy(true); setError(""); onInvalidate?.();
    try {
      const identity = await session.getIdentity(secret.getOnce(), { signal });
      if (signal.aborted) return;
      if (!identity) throw new Error(text.missing);
      const draft = JSON.stringify([operation.id, action, increase, identity.reference]);
      if (request.current?.draft !== draft) request.current = { draft, id: globalThis.crypto.randomUUID() };
      const record = await prepareTransactionReplacement({ operation, identityRef: identity.reference, action, feeIncreasePercent: increase, requestId: request.current.id }, { signal });
      if (!signal.aborted) { request.current = null; onPrepared(record); }
    } catch (cause) {
      if (!signal.aborted) {
        // A known failed quote can be prepared again on an explicit click.
        // An unknown IPC outcome keeps its claim so the click only recovers it.
        if (cause.operation?.plan_snapshot?.kind === "evm_write_preparation"
          && ["failed", "cancelled", "interrupted"].includes(cause.operation.state)) request.current = null;
        setError(cause?.message || "Preparation failed");
      }
    }
    finally { if (!signal.aborted) { pending.current = false; setBusy(false); } }
  };
  return <div className="flex flex-col gap-3 rounded-md border border-border p-3">
    <Hint tone="warning">{text.hint}</Hint>
    <div className="text-xs">{text.sender}: <Mono>{operation.plan_snapshot.transaction.from}</Mono></div>
    <SessionIdentityControl active={active} session={session} secret={secret} disabled={busy} onChangeIdentity={onInvalidate}
      onForget={async () => { secret.clear(); onInvalidate?.(); await session.forgetIdentity(); }} />
    <Field label={text.increase}><Input aria-label={text.increase} value={increase} inputMode="numeric" disabled={busy}
      onChange={(event) => { setIncrease(event.target.value); onInvalidate?.(); }} /></Field>
    {error && <Alert type="error" showIcon title={error} />}
    <div className="flex flex-wrap gap-2">
      <Button loading={busy} disabled={session.forgetting || !active} onClick={prepare}>{action === "cancel" ? text.cancel : text.speed}</Button>
      <Button disabled={busy} onClick={onClose}>{text.back}</Button>
    </div>
  </div>;
}
