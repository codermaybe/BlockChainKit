import { useEffect, useRef, useState } from "react";
import { Alert, Button, Input, Space } from "antd";
import { hasEmbeddedRpcCredential } from "../../config/settingsPersistence.js";
import { getConnectionStatus } from "../../native/client.js";
import { useI18n } from "../../lib/i18n.jsx";
import { useToolActive } from "../../state/ToolLifecycleContext.jsx";

export default function PublicRpcEditor(props) {
  const active = useToolActive();
  // Until validated, a pasted endpoint may itself contain a credential.
  return active ? <RpcDraft key={`${props.family}:${props.value}`} {...props} /> : null;
}

function RpcDraft({ value, onSave, disabled = false, family = "evm_rpc", placeholder }) {
  const { locale } = useI18n();
  const [draft, setDraft] = useState(value);
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  const current = useRef(null);
  useEffect(() => {
    const view = { live: true, pending: false };
    current.current = view;
    return () => { view.live = false; };
  }, []);
  const save = async () => {
    const view = current.current;
    if (!view?.live || view.pending || disabled) return;
    view.pending = true;
    setBusy(true); setError("");
    try {
      const endpoint = draft.trim();
      if (hasEmbeddedRpcCredential(endpoint)) {
        setDraft("");
        throw new Error(locale === "zh" ? "请使用含 {credential} 的公开 RPC 模板，并单独绑定凭据" : "Use a public RPC template with {credential} and bind credentials separately");
      }
      // Native validates complete public profiles before shared settings receive them.
      const status = endpoint ? await getConnectionStatus({ family, endpoint }) : null;
      if (view.live) onSave?.(status?.profile.endpoint || "");
    } catch (cause) { if (view.live) setError(cause.message); }
    finally { view.pending = false; if (view.live) setBusy(false); }
  };
  return <Space orientation="vertical" style={{ width: "100%" }}>
    <Space.Compact style={{ width: "100%" }}>
      <Input value={draft} onChange={(event) => setDraft(event.target.value)} placeholder={placeholder} disabled={disabled || busy} onPressEnter={event => { if (!event.nativeEvent?.isComposing) void save(); }} />
      <Button onClick={save} disabled={disabled || busy}>{locale === "zh" ? "保存" : "Save"}</Button>
    </Space.Compact>
    {error && <Alert title={error} type="error" showIcon />}
  </Space>;
}
