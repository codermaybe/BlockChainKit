import { useToolActive } from "../../state/ToolLifecycleContext.jsx";
import { useEffect, useState } from "react";
import { Alert, Button } from "antd";
import { useI18n } from "../../lib/i18n.jsx";
import { Mono } from "../kit/workspace.jsx";
import { shortHash } from "../../utils/presentation.js";
import SensitiveField from "./SensitiveField.jsx";

const TEXT = {
  zh: { signer: "当前签名地址", session: "当前会话", change: "更换", cancel: "取消更换", forget: "忘记", forgetLabel: "忘记签名身份", key: "会话签名私钥", scope: "仅本次会话；准备计划时导入。", forgetHint: "忘记本次应用共享的签名身份；已开始签名的交易仍可能提交。", forgotten: "已忘记签名身份。已提交交易可在任务中心核对。", failed: "忘记失败" },
  en: { signer: "Signing address", session: "This session", change: "Change", cancel: "Cancel change", forget: "Forget", forgetLabel: "Forget signing identity", key: "Session signing key", scope: "This session only; imported when preparing a plan.", forgetHint: "Forgets this identity across the app session. Transactions already signing may still be submitted.", forgotten: "Signing identity forgotten. Submitted transactions remain available in the task center.", failed: "Could not forget identity" },
};

export default function SessionIdentityControl({ active: requestedActive = true, session, secret, label, disabled = false, onForget, onChangeIdentity }) {
  const active = useToolActive(requestedActive);
  const { locale } = useI18n();
  const text = TEXT[locale] || TEXT.en;
  const { identity, forgetting, notice } = session;
  const [editingReference, setEditingReference] = useState(null);
  useEffect(() => { setEditingReference(null); }, [identity]);
  useEffect(() => { if (!active) setEditingReference(null); }, [active]);
  const editing = !!identity && editingReference === identity.reference;
  const locked = !active || disabled || forgetting;
  return <div className="flex flex-col gap-2">
    {identity && <div className="flex min-w-0 flex-wrap items-center gap-2 text-xs">
      <span className="size-1.5 shrink-0 rounded-full bg-success" aria-hidden />
      <span aria-label={text.signer}><Mono copyable={identity.address} title={identity.address}>{shortHash(identity.address)}</Mono></span>
      <span className="text-muted-foreground">{text.session}</span>
      {secret && <Button size="small" type="link" className="!h-auto !px-0 !text-xs" disabled={locked} onClick={() => {
        secret.clear(); onChangeIdentity?.(); setEditingReference(editing ? null : identity.reference);
      }}>{editing ? text.cancel : text.change}</Button>}
      <Button size="small" type="link" className="!h-auto !px-0 !text-xs" aria-label={text.forgetLabel} title={text.forgetHint} disabled={locked} loading={forgetting} onClick={onForget}>{text.forget}</Button>
    </div>}
    {secret && (!identity || editing) && <SensitiveField {...secret} disabled={locked} label={label || text.key} showWarning={false} hint={text.scope} />}
    {notice?.kind === "forgotten" && <p role="status" className="m-0 text-xs text-muted-foreground">{text.forgotten}</p>}
    {notice?.kind === "error" && <Alert type="error" showIcon title={`${text.failed}: ${notice.message}`} />}
  </div>;
}
