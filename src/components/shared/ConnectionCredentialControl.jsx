import { useEffect, useRef, useState } from "react";
import { Alert, Button, Input } from "antd";
import { bindConnectionCredential, forgetConnectionCredential, getConnectionStatus } from "../../native/client.js";
import { isNativeRuntimeAvailable, nativeRuntimeRequiredMessage } from "../../native/runtime.js";
import { useSensitiveInput } from "../../hooks/useSensitiveInput.js";
import { useI18n } from "../../lib/i18n.jsx";
import { useToolActive } from "../../state/ToolLifecycleContext.jsx";
import { notifyConnectionCredentialChange, watchConnectionCredentialChanges } from "../../state/connectionCredentials.js";

const TEXT = {
  zh: { bound: "本次会话已绑定", unbound: "本次会话未绑定凭据", loading: "正在读取凭据状态", unknown: "凭据状态未知", replace: "替换", cancel: "取消替换", forget: "忘记凭据", label: "连接凭据", placeholder: "粘贴 API Key 或连接凭据", bind: "绑定凭据", scope: "仅本次会话，重启后重新绑定。" },
  en: { bound: "Bound for this session", unbound: "No credential bound for this session", loading: "Loading credential status", unknown: "Credential status unavailable", replace: "Replace", cancel: "Cancel replacement", forget: "Forget credential", label: "Connection credential", placeholder: "Paste an API key or connection credential", bind: "Bind credential", scope: "This session only; bind again after restart." },
};

// Only this isolated input holds a draft secret. Parent views receive no key or reference.
export default function ConnectionCredentialControl({ family, endpoint, active = true }) {
  const visible = useToolActive(active);
  const { locale } = useI18n();
  const text = TEXT[locale] || TEXT.en;
  if (!visible) return null;
  if (!isNativeRuntimeAvailable()) return <div className="flex flex-col gap-2">
    <Alert type="info" title={nativeRuntimeRequiredMessage(locale)} showIcon />
    <div className="flex gap-2">
      <Input.Password aria-label={text.label} placeholder={text.placeholder} value="" visibilityToggle={false} disabled />
      <Button disabled>{text.bind}</Button>
    </div>
  </div>;
  // A cached tool retains ordinary drafts, but never a hidden credential input.
  return <CredentialSession key={`${family}:${endpoint}`} family={family} endpoint={endpoint} />;
}

function CredentialSession({ family, endpoint }) {
  const { locale } = useI18n();
  const text = TEXT[locale] || TEXT.en;
  const secret = useSensitiveInput();
  const [status, setStatus] = useState(null);
  const [error, setError] = useState("");
  const [statusError, setStatusError] = useState("");
  const [busy, setBusy] = useState(false);
  const [editing, setEditing] = useState(false);
  const current = useRef(null);
  const profile = { family, endpoint };

  useEffect(() => {
    const view = { live: true, revision: -1, request: 0, busy: false, refreshing: false, dirty: false };
    current.current = view;
    const refresh = async () => {
      if (!view.live) return;
      if (view.busy || view.refreshing) {
        view.dirty = true;
        if (view.refreshing) view.request++;
        return;
      }
      view.refreshing = true;
      view.dirty = false;
      const request = ++view.request;
      try {
        const reply = await getConnectionStatus({ family, endpoint });
        if (view.live && request === view.request && reply.revision >= view.revision) {
          view.revision = reply.revision;
          setStatus(reply);
          setStatusError("");
        }
      } catch (cause) { if (view.live && request === view.request) setStatusError(cause.message); }
      finally {
        view.refreshing = false;
        if (view.dirty && !view.busy) void refresh();
      }
    };
    view.refresh = refresh;
    const stop = watchConnectionCredentialChanges({ family, endpoint }, refresh);
    window.addEventListener("focus", refresh);
    void refresh();
    return () => { view.live = false; view.request++; stop(); window.removeEventListener("focus", refresh); };
  }, [family, endpoint]);

  const change = async (forget) => {
    const view = current.current;
    if (!view?.live || view.busy) return;
    view.busy = true;
    view.dirty ||= view.refreshing;
    ++view.request;
    setBusy(true);
    setError("");
    try {
      const reply = forget ? await forgetConnectionCredential(profile) : await bindConnectionCredential(profile, secret.getOnce());
      if (view.live && reply.revision >= view.revision) { view.revision = reply.revision; setStatus(reply); setStatusError(""); setEditing(false); }
      // The mutation can finish after this view closes; other active controls
      // must still learn that their snapshot is stale.
      notifyConnectionCredentialChange(profile);
    } catch (cause) { if (view.live) setError(cause.message); }
    finally {
      view.busy = false;
      if (view.live) { setBusy(false); if (view.dirty) void view.refresh(); }
    }
  };

  const bound = !!status?.has_credential;
  return <div className="flex flex-col gap-2">
    <div className="flex flex-wrap items-center gap-2 text-xs">
      <span className={`size-1.5 shrink-0 rounded-full ${bound && !statusError ? "bg-success" : "bg-muted-foreground/50"}`} aria-hidden />
      <span className="min-w-0 flex-1 truncate text-muted-foreground" title={text.scope}>
        {statusError ? text.unknown : !status ? text.loading : bound ? `${text.bound} (${status.fingerprint})` : text.unbound}
      </span>
      {bound && <>
        <Button size="small" type="link" disabled={busy} onClick={() => { secret.clear(); setEditing(!editing); }}>{editing ? text.cancel : text.replace}</Button>
        <Button size="small" type="link" onClick={() => { secret.clear(); void change(true); }} disabled={busy}>{text.forget}</Button>
      </>}
    </div>
    {(!bound || editing) && <div className="flex gap-2">
      <Input.Password aria-label={text.label} placeholder={text.placeholder} value={secret.value} onChange={(event) => secret.setValue(event.target.value)} visibilityToggle={false} maxLength={16384} autoComplete="off" disabled={busy} />
      <Button onClick={() => change(false)} disabled={busy || !secret.value}>{text.bind}</Button>
    </div>}
    {(error || statusError) && <Alert type="error" title={error || statusError} showIcon />}
  </div>;
}
