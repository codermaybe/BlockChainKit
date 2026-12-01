import { useState } from "react";
import { Alert, Button, Input, Segmented } from "antd";
import { useI18n } from "../../lib/i18n.jsx";
import { AdvancedOptions, Field, TechDetails } from "../kit/workspace.jsx";

const TEXT = {
  zh: {
    title: "模拟状态覆盖 (State Overrides)", configured: "已填写", inputMode: "覆盖输入方式", fields: "表单", json: "JSON", jsonArray: "覆盖 JSON 数组",
    invalidJson: "JSON 格式无效，请切换 JSON 修正。", address: "地址", overrideAddress: "覆盖地址", balance: "余额 (Wei)", balanceInput: "Balance", unchanged: "不覆盖", nonce: "Nonce", slot: "Slot", value: "值", slotValue: "Slot value", removeSlot: "删除槽位", addSlot: "添加 Storage Slot", removeAddress: "删除地址", code: "Code", addAddress: "添加覆盖地址", scope: "格式与作用范围",
    details: "仅作用于本次模拟。数值支持十进制或 0x；余额单位 Wei。最多 16 个地址、256 个槽位。JSON 可编辑 code 等完整字段。",
  },
  en: {
    title: "Simulation state overrides", configured: "Configured", inputMode: "Override input mode", fields: "Fields", json: "JSON", jsonArray: "Override JSON array",
    invalidJson: "Invalid JSON. Switch to JSON to correct it.", address: "Address", overrideAddress: "Override address", balance: "Balance (wei)", balanceInput: "Balance", unchanged: "Unchanged", nonce: "Nonce", slot: "Slot", value: "Value", slotValue: "Slot value", removeSlot: "Remove slot", addSlot: "Add storage slot", removeAddress: "Remove address", code: "Code", addAddress: "Add override address", scope: "Format and scope",
    details: "Applies to this simulation. Numbers accept decimal or 0x; balances use wei. Up to 16 addresses and 256 slots. JSON exposes all fields, including code.",
  },
};

export default function StateOverridesControl({ value, onChange, disabled }) {
  const { locale } = useI18n(); const t = TEXT[locale] || TEXT.en;
  const [mode, setMode] = useState("form");
  let rows = []; let malformed = false;
  try { rows = value.trim() ? JSON.parse(value) : []; malformed = !Array.isArray(rows) || rows.some(row => !row || typeof row !== "object" || Array.isArray(row) || (row.state_diff != null && (!Array.isArray(row.state_diff) || row.state_diff.some(slot => !slot || typeof slot !== "object" || Array.isArray(slot) || ["slot", "value"].some(key => slot[key] != null && typeof slot[key] !== "string")))) || ["address", "balance", "nonce", "code"].some(key => row[key] != null && typeof row[key] !== "string")); }
  catch { malformed = true; }
  const update = next => onChange(next.length ? JSON.stringify(next) : "");
  const edit = (index, field, next) => update(rows.map((row, i) => i === index ? { ...row, [field]: next || null } : row));
  return <AdvancedOptions title={t.title} summary={value.trim() ? t.configured : ""}>
    <Segmented aria-label={t.inputMode} value={mode} disabled={disabled} options={[{ value: "form", label: t.fields }, { value: "json", label: t.json }]} onChange={setMode} />
    {mode === "json" ? <Field label={t.jsonArray} htmlFor="contract-state-overrides">
      <Input.TextArea id="contract-state-overrides" value={value} rows={7} className="font-mono !text-xs" placeholder='[{"address":"0x…","balance":"1000000000000000000"}]' disabled={disabled} onChange={event => onChange(event.target.value)} />
    </Field> : malformed ? <Alert type="error" title={t.invalidJson} /> : <div className="flex flex-col gap-3">
      {rows.map((row, index) => <div key={index} className="flex flex-col gap-2 rounded-md border border-border p-3">
        <Field label={t.address}><Input aria-label={`${t.overrideAddress} ${index + 1}`} value={row.address ?? ""} disabled={disabled} placeholder="0x…" onChange={event => edit(index, "address", event.target.value)} /></Field>
        <div className="grid grid-cols-2 gap-2">
          <Field label={t.balance}><Input aria-label={`${t.balanceInput} ${index + 1}`} value={row.balance ?? ""} disabled={disabled} placeholder={t.unchanged} onChange={event => edit(index, "balance", event.target.value)} /></Field>
          <Field label={t.nonce}><Input aria-label={`${t.nonce} ${index + 1}`} value={row.nonce ?? ""} disabled={disabled} placeholder={t.unchanged} onChange={event => edit(index, "nonce", event.target.value)} /></Field>
        </div>
        {(row.state_diff || []).map((slot, slotIndex) => <div key={slotIndex} className="flex items-end gap-2">
          <Field label={t.slot}><Input aria-label={`${t.slot} ${index + 1}.${slotIndex + 1}`} value={slot.slot} disabled={disabled} onChange={event => edit(index, "state_diff", row.state_diff.map((item, j) => j === slotIndex ? { ...item, slot: event.target.value } : item))} /></Field>
          <Field label={t.value}><Input aria-label={`${t.slotValue} ${index + 1}.${slotIndex + 1}`} value={slot.value} disabled={disabled} onChange={event => edit(index, "state_diff", row.state_diff.map((item, j) => j === slotIndex ? { ...item, value: event.target.value } : item))} /></Field>
          <Button aria-label={t.removeSlot} disabled={disabled} onClick={() => edit(index, "state_diff", row.state_diff.filter((_, j) => j !== slotIndex))}>×</Button>
        </div>)}
        <div className="flex gap-2"><Button size="small" disabled={disabled || (row.state_diff?.length || 0) >= 256} onClick={() => edit(index, "state_diff", [...(row.state_diff || []), { slot: "", value: "" }])}>{t.addSlot}</Button><Button size="small" disabled={disabled} onClick={() => update(rows.filter((_, i) => i !== index))}>{t.removeAddress}</Button></div>
        {row.code != null && <Field label={t.code}><Input value={row.code} disabled={disabled} onChange={event => edit(index, "code", event.target.value)} /></Field>}
      </div>)}
      <Button className="self-start" disabled={disabled || rows.length >= 16} onClick={() => update([...rows, { address: "", balance: null, nonce: null, code: null, state_diff: [] }])}>{t.addAddress}</Button>
    </div>}
    <TechDetails summary={t.scope}>{() => <p className="m-0 text-xs text-muted-foreground">{t.details}</p>}</TechDetails>
  </AdvancedOptions>;
}
