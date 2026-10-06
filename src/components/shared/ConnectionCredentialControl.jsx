import { useEffect, useRef, useState } from "react";
import { Alert, Button, Input, Space, Typography } from "antd";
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

  return <Space orientation="vertical" style={{ width: "100%" }}>
    <Typography.Text type="secondary">
      {status?.has_credential ? `${zh ? "本次会话已绑定" : "Bound for this session"} (${status.fingerprint})` : zh ? "本次会话未绑定凭据" : "No credential bound for this session"}
    </Typography.Text>
    <Input.Password aria-label={zh ? "连接凭据" : "Connection credential"} value={secret.value} onChange={(event) => secret.setValue(event.target.value)} visibilityToggle={false} maxLength={16384} autoComplete="off" disabled={busy} />
    <Space>
      <Button onClick={() => change(false)} disabled={busy || !secret.value}>{zh ? "绑定到 Rust 会话" : "Bind to Rust session"}</Button>
      <Button onClick={() => { secret.clear(); void change(true); }} disabled={busy || !status?.has_credential}>{zh ? "忘记凭据" : "Forget credential"}</Button>
    </Space>
    <Typography.Text type="secondary" className="!text-xs">{zh ? "重启后需重新绑定。RPC 使用含 {credential} 的公开 URL 模板；忘记凭据只影响后续操作。" : "Bind again after restart. RPC uses a public URL template with {credential}; forgetting affects future operations."}</Typography.Text>
    {(error || statusError) && <Alert type="error" title={error || statusError} showIcon />}
  </Space>;
}
