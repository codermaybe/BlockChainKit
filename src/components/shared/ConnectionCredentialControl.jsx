import { useEffect, useRef, useState } from "react";
import { Alert, Button, Input, Typography } from "antd";
import { bindConnectionCredential, forgetConnectionCredential, getConnectionStatus } from "../../native/client.js";
import { useSensitiveInput } from "../../hooks/useSensitiveInput.js";
import { useI18n } from "../../lib/i18n.jsx";

// Only this isolated input holds a draft secret. Parent views receive no key or reference.
export default function ConnectionCredentialControl({ family, endpoint }) {
  return <CredentialSession key={`${family}:${endpoint}`} family={family} endpoint={endpoint} />;
}

function CredentialSession({ family, endpoint }) {
  const { locale } = useI18n();
  const zh = locale === "zh";
  const secret = useSensitiveInput();
  const [status, setStatus] = useState(null);
  const [error, setError] = useState("");
  const [statusError, setStatusError] = useState("");
  const [busy, setBusy] = useState(false);
  const current = useRef({ live: false, revision: -1, request: 0 });
  const profile = { family, endpoint };

  useEffect(() => {
    const view = current.current;
    view.live = true;
    const refresh = async () => {
      const request = ++view.request;
      try {
        const reply = await getConnectionStatus({ family, endpoint });
        if (view.live && request === view.request && reply.revision >= view.revision) {
          view.revision = reply.revision;
          setStatus(reply);
          setStatusError("");
        }
      } catch (cause) { if (view.live && request === view.request) setStatusError(cause.message); }
    };
    void refresh();
    const timer = setInterval(refresh, 5000);
    return () => { view.live = false; view.request++; clearInterval(timer); };
  }, [family, endpoint]);

  const change = async (forget) => {
    const view = current.current;
    ++view.request;
    setBusy(true);
    setError("");
    try {
      const reply = forget ? await forgetConnectionCredential(profile) : await bindConnectionCredential(profile, secret.getOnce());
      if (view.live && reply.revision >= view.revision) { view.revision = reply.revision; setStatus(reply); }
    } catch (cause) { if (view.live) setError(cause.message); }
    finally { if (view.live) setBusy(false); }
  };

  const bound = !!status?.has_credential;
  return <div className="flex flex-col gap-2 rounded-md border border-border bg-muted/30 p-3">
    <div className="flex items-center gap-2 text-xs">
      <span className={`size-1.5 shrink-0 rounded-full ${bound ? "bg-success" : "bg-muted-foreground/50"}`} aria-hidden />
      <span className="min-w-0 flex-1 truncate text-muted-foreground">
        {bound ? `${zh ? "本次会话已绑定" : "Bound for this session"} (${status.fingerprint})` : zh ? "本次会话未绑定凭据" : "No credential bound for this session"}
      </span>
      {bound && <Button size="small" type="link" className="!h-auto !p-0" onClick={() => { secret.clear(); void change(true); }} disabled={busy}>{zh ? "忘记凭据" : "Forget credential"}</Button>}
    </div>
    <div className="flex gap-2">
      <Input.Password aria-label={zh ? "连接凭据" : "Connection credential"} placeholder={zh ? (bound ? "输入新凭据以替换" : "粘贴 API Key 或连接凭据") : (bound ? "Enter a new credential to replace" : "Paste an API key or connection credential")} value={secret.value} onChange={(event) => secret.setValue(event.target.value)} visibilityToggle={false} maxLength={16384} autoComplete="off" disabled={busy} />
      <Button onClick={() => change(false)} disabled={busy || !secret.value}>{zh ? "绑定到 Rust 会话" : "Bind to Rust session"}</Button>
    </div>
    <Typography.Text type="secondary" className="!text-xs">{zh ? "仅保存在本次 Rust 会话，重启后需重新绑定。" : "Held only in this Rust session; bind again after restart."}</Typography.Text>
    {(error || statusError) && <Alert type="error" title={error || statusError} showIcon />}
  </div>;
}
