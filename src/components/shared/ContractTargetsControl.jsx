import { useEffect, useRef, useState } from "react";
import { Alert, Button, Input, Select } from "antd";
import { listContractTargets, saveContractTarget, deleteContractTarget } from "../../native/contractTargets.js";
import { useI18n } from "../../lib/i18n.jsx";
import { Field } from "../kit/workspace.jsx";

const TEXT = {
  zh: { saved: "已保存合约", choose: "选择常用合约", save: "保存", remove: "删除", bookmarkName: "合约书签名称", name: "名称", saveContract: "保存合约" },
  en: { saved: "Saved contracts", choose: "Choose a saved contract", save: "Save", remove: "Remove", bookmarkName: "Saved contract name", name: "Name", saveContract: "Save contract" },
};

export default function ContractTargetsControl({ active, chain, address, document, disabled, canSave = true, onApply }) {
  const { locale } = useI18n(); const t = TEXT[locale] || TEXT.en;
  const [targets, setTargets] = useState([]); const [name, setName] = useState(""); const [editing, setEditing] = useState(false);
  const [busy, setBusy] = useState(false); const [error, setError] = useState(""); const [selected, setSelected] = useState(null);
  const view = useRef(null);
  useEffect(() => {
    const state = { live: active, pending: false, sequence: 0 }; view.current = state;
    setTargets([]); setSelected(null); setError(""); setBusy(false); setEditing(false);
    if (active) listContractTargets({ chainId: chain.chainId, endpoint: chain.rpc }).then(items => { if (state.live && state.sequence === 0) setTargets(items); }, cause => { if (state.live && state.sequence === 0) setError(cause.message); });
    return () => { state.live = false; };
  }, [active, chain.chainId, chain.rpc]);
  async function run(action) {
    const state = view.current; if (!state?.live || state.pending || disabled) return;
    state.pending = true; state.sequence++; setBusy(true); setError("");
    try {
      await action();
      if (!state.live) return;
      const items = await listContractTargets({ chainId: chain.chainId, endpoint: chain.rpc });
      if (state.live) { setTargets(items); setEditing(false); setName(""); setSelected(null); }
    } catch (cause) { if (state.live) setError(cause.message); }
    finally { state.pending = false; if (state.live) setBusy(false); }
  }
  return <div className="flex flex-col gap-2">
    <Field label={t.saved}>
      <div className="flex gap-2">
        <Select aria-label={t.saved} className="min-w-0 flex-1" disabled={disabled || busy} value={selected || undefined} placeholder={t.choose} showSearch={{ optionFilterProp: "label" }} options={targets.map(target => ({ value: target.id, label: `${target.name} · ${target.address}` }))} onChange={id => { const target = targets.find(item => item.id === id); if (target) { setSelected(id); onApply({ ...target.abi, label: target.name }, target.address); } }} />
        <Button disabled={disabled || busy || !canSave || !address.trim() || !document.abi} onClick={() => { setEditing(!editing); setName(document.label || document.source?.contract_name || ""); }}>{t.save}</Button>
        {selected && <Button disabled={disabled || busy} onClick={() => run(() => deleteContractTarget(selected))}>{t.remove}</Button>}
      </div>
    </Field>
    {editing && <div className="flex gap-2"><Input aria-label={t.bookmarkName} value={name} maxLength={64} disabled={busy} onChange={event => setName(event.target.value)} placeholder={t.name} /><Button type="primary" disabled={!name.trim() || busy || disabled || !canSave} loading={busy} onClick={() => run(() => saveContractTarget({ chainId: chain.chainId, endpoint: chain.rpc, address, name, abi: document.abi }))}>{t.saveContract}</Button></div>}
    {error && <Alert type="error" showIcon title={error} />}
  </div>;
}
