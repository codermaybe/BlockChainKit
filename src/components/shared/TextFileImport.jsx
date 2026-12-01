import { useEffect, useRef, useState } from "react";
import { Alert, Button, Input } from "antd";
import { readDraftText } from "../../native/scratchpad.js";
import { chooseTextFile } from "../../native/fileDialog.js";
import { useToolActive } from "../../state/ToolLifecycleContext.jsx";
import { useI18n } from "../../lib/i18n.jsx";
import { Field } from "../kit/workspace.jsx";

export default function TextFileImport({ onImport, disabled = false, draftKey = "" }) {
  const active = useToolActive(); const { locale } = useI18n(); const zh = locale === "zh";
  const [open, setOpen] = useState(false); const [path, setPath] = useState("");
  const [busy, setBusy] = useState(false); const [error, setError] = useState("");
  const generation = useRef({ value: 0 }); const pending = useRef(false);
  useEffect(() => { const counter = generation.current; pending.current = false; setBusy(false); return () => { counter.value++; }; }, [active, disabled, draftKey]);
  async function importFile(browse = false) {
    if (!active || disabled || pending.current) return;
    pending.current = true; const ticket = ++generation.current.value; setBusy(true); setError("");
    try {
      const selected = browse ? await chooseTextFile(path || undefined) : path.trim();
      if (!selected || ticket !== generation.current.value) return;
      setPath(selected);
      const text = await readDraftText(selected);
      if (ticket === generation.current.value) { onImport(text); setOpen(false); }
    } catch (cause) { if (ticket === generation.current.value) setError(cause.message); }
    finally { if (ticket === generation.current.value) { pending.current = false; setBusy(false); } }
  }
  return <div className="flex flex-col gap-2">
    <div className="flex flex-wrap items-center gap-2">
      <Button size="small" loading={busy} disabled={disabled || !active} onClick={() => importFile(true)}>{zh ? "导入 CSV / TXT" : "Import CSV / TXT"}</Button>
      <Button size="small" type="text" disabled={busy || disabled} onClick={() => setOpen(!open)}>{zh ? "编辑路径" : "Edit path"}</Button>
    </div>
    {path && !open && <span className="truncate text-xs text-muted-foreground" title={path}>{path}</span>}
    {open && <Field label={zh ? "本地文件路径" : "Local file path"}>
      <Input aria-label={zh ? "本地文件路径" : "Local file path"} value={path} placeholder="/path/to/addresses.csv" disabled={busy || disabled} onChange={event => { generation.current.value++; setPath(event.target.value); setError(""); }} onPressEnter={event => { if (!event.nativeEvent?.isComposing) void importFile(); }} />
      <Button size="small" loading={busy} disabled={disabled || !path.trim()} onClick={() => importFile()}>{zh ? "读取到草稿" : "Read into draft"}</Button>
    </Field>}
    {error && <Alert showIcon type="error" title={error} />}
  </div>;
}
