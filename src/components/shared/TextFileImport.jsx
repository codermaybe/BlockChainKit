import { useEffect, useRef, useState } from "react";
import { Alert, Button, Input } from "antd";
import { readDraftText } from "../../native/scratchpad.js";
import { useToolActive } from "../../state/ToolLifecycleContext.jsx";
import { useI18n } from "../../lib/i18n.jsx";
import { Field } from "../kit/workspace.jsx";

// Imports replace the visible draft only. Preparing or executing remains an
// independent action owned by the enclosing capability.
export default function TextFileImport({ onImport, disabled = false, draftKey = "" }) {
  const active = useToolActive(); const { locale } = useI18n(); const zh = locale === "zh";
  const [open, setOpen] = useState(false); const [path, setPath] = useState("");
  const [busy, setBusy] = useState(false); const [error, setError] = useState("");
  const generation = useRef({ value: 0 }); const pending = useRef(false);
  useEffect(() => { const counter = generation.current; pending.current = false; setBusy(false); return () => { counter.value++; }; }, [active, disabled, draftKey]);
  async function importFile() {
    if (!active || disabled || pending.current) return;
    pending.current = true; const ticket = ++generation.current.value; setBusy(true); setError("");
    try { const text = await readDraftText(path.trim()); if (ticket === generation.current.value) { onImport(text); setOpen(false); } }
    catch (cause) { if (ticket === generation.current.value) setError(cause.message); }
    finally { if (ticket === generation.current.value) { pending.current = false; setBusy(false); } }
  }
  return <div className="flex flex-col gap-2">
    <Button size="small" className="self-start" disabled={disabled} onClick={() => setOpen(!open)}>{zh ? "导入 CSV / TXT" : "Import CSV / TXT"}</Button>
    {open && <Field label={zh ? "本地文件路径" : "Local file path"} hint={zh ? "UTF-8 文本，最多 256 KiB；导入只替换草稿，请核对后再执行。" : "UTF-8, up to 256 KiB. Import only replaces this draft; review it before execution."}>
      <Input aria-label={zh ? "本地文件路径" : "Local file path"} value={path} placeholder="/path/to/addresses.csv" disabled={busy || disabled} onChange={event => { generation.current.value++; setPath(event.target.value); setError(""); }} />
      <Button size="small" loading={busy} disabled={disabled || !path.trim()} onClick={importFile}>{zh ? "读取到草稿" : "Read into draft"}</Button>
      {error && <Alert showIcon type="error" title={error} />}
    </Field>}
  </div>;
}
