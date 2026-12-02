import { useState } from "react";
import { Alert, Button, Drawer, Input } from "antd";
import { useAddressBook } from "../../state/AddressBookContext.jsx";
import { saveAddressLabel, deleteAddressLabel } from "../../native/addressBook.js";
import { useI18n } from "../../lib/i18n.jsx";
import { Field, Mono } from "../kit/workspace.jsx";
export default function AddressBookDrawer({ open, onClose }) {
  const { labels, error: loadError, refresh } = useAddressBook();
  const { locale } = useI18n(); const zh = locale === "zh";
  const [draft, setDraft] = useState({ chain_id: "1", address: "", label: "" });
  const [error, setError] = useState(""); const [busy, setBusy] = useState(false);
  const run = async action => { if (busy) return; setBusy(true); setError(""); try { await action(); await refresh(); } catch (cause) { setError(cause.message); } finally { setBusy(false); } };
  return <Drawer open={open} onClose={onClose} width={520} title={zh ? "地址标签" : "Address labels"} closable={{ placement: "end" }}>
    <div className="flex flex-col gap-3">
      <p className="m-0 text-xs text-muted-foreground">{zh ? "按链保存非秘密地址别名，最多 256 条。地址输入框可选择别名，或输入 @名称后离开输入框。" : "Up to 256 non-secret address labels, scoped by chain. Choose a label in address inputs, or type @name and leave the field."}</p>
      <Field label="Chain ID" htmlFor="label-chain"><Input id="label-chain" value={draft.chain_id} maxLength={78} disabled={busy} onChange={e => setDraft({ ...draft, chain_id: e.target.value })} /></Field>
      <Field label={zh ? "地址" : "Address"} htmlFor="label-address"><Input id="label-address" value={draft.address} maxLength={42} disabled={busy} onChange={e => setDraft({ ...draft, address: e.target.value })} /></Field>
      <Field label={zh ? "标签" : "Label"} htmlFor="label-name"><Input id="label-name" value={draft.label} maxLength={64} disabled={busy} onChange={e => setDraft({ ...draft, label: e.target.value })} /></Field>
      {(error || loadError) && <Alert type="error" title={error || loadError} />}
      <Button type="primary" disabled={busy} onClick={() => run(() => saveAddressLabel(draft))}>{zh ? "保存标签" : "Save label"}</Button>
      {labels.map(entry => <div className="border-t border-border pt-3" key={`${entry.chain_id}:${entry.address}`}>
        <div className="flex justify-between gap-2 text-sm"><span>{entry.label} · {entry.chain_id}</span><span className="flex gap-2"><Button size="small" disabled={busy} onClick={() => setDraft(entry)}>{zh ? "编辑" : "Edit"}</Button><Button size="small" disabled={busy} onClick={() => run(() => deleteAddressLabel({ chain_id: entry.chain_id, address: entry.address }))}>{zh ? "删除" : "Delete"}</Button></span></div><Mono copyable>{entry.address}</Mono>
      </div>)}
    </div>
  </Drawer>;
}
