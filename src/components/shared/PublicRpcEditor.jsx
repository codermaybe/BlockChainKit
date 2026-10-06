import { useState } from "react";
import { Alert, Button, Input, Space } from "antd";
import { hasEmbeddedRpcCredential } from "../../config/settingsPersistence.js";
import { getConnectionStatus } from "../../native/client.js";
import { useI18n } from "../../lib/i18n.jsx";

export default function PublicRpcEditor({ value, onSave, disabled = false, family = "evm_rpc", placeholder }) {
  const { locale } = useI18n();
  const [draft, setDraft] = useState(value);
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  const save = async () => {
    setBusy(true); setError("");
    try {
      const endpoint = draft.trim();
      if (hasEmbeddedRpcCredential(endpoint)) {
        setDraft("");
        throw new Error(locale === "zh" ? "请使用含 {credential} 的公开 RPC 模板，并单独绑定凭据" : "Use a public RPC template with {credential} and bind credentials separately");
      }
      // Native validates complete public profiles before shared settings receive them.
      const status = endpoint ? await getConnectionStatus({ family, endpoint }) : null;
      onSave?.(status?.profile.endpoint || "");
    } catch (cause) { setError(cause.message); }
    finally { setBusy(false); }
  };
  return <Space orientation="vertical" style={{ width: "100%" }}>
    <Space.Compact style={{ width: "100%" }}>
      <Input value={draft} onChange={(event) => setDraft(event.target.value)} placeholder={placeholder} disabled={disabled || busy} onPressEnter={save} />
      <Button onClick={save} disabled={disabled || busy}>{locale === "zh" ? "保存" : "Save"}</Button>
    </Space.Compact>
    {error && <Alert title={error} type="error" showIcon />}
  </Space>;
}
