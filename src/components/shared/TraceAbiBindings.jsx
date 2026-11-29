import { Button, Input, Select } from "antd";
import { useI18n } from "../../lib/i18n.jsx";
import { AdvancedOptions, Field, Hint } from "../kit/workspace.jsx";

export default function TraceAbiBindings({ directory, bindings, onChange, disabled }) {
  const { locale } = useI18n(); const zh = locale === "zh";
  const update = (index, patch) => onChange(bindings.map((binding, at) => at === index ? { ...binding, ...patch } : binding));
  return <AdvancedOptions title={zh ? "调用树 ABI 地址绑定" : "Call tree ABI address bindings"} summary={String(bindings.length)}>
    <Hint>{zh ? "当前合约地址使用所选 ABI。可为子调用或代理实现地址额外绑定目录 ABI；每个地址只接受一个来源，selector 碰撞会明确报告。" : "The focused contract uses the selected ABI. Bind directory ABIs to child contracts or proxy implementations. Each address has one source; selector collisions stay explicit."}</Hint>
    {bindings.map((binding, index) => <div key={index} className="flex flex-col gap-2 rounded-md border border-border p-3">
      <Field label={`${zh ? "绑定地址" : "Binding address"} #${index + 1}`}><Input aria-label={`ABI binding address ${index + 1}`} value={binding.address} placeholder="0x…" className="font-mono" disabled={disabled} onChange={event => update(index, { address: event.target.value })} /></Field>
      <Select aria-label={`ABI binding file ${index + 1}`} value={binding.abiSelection?.relativePath} disabled={disabled || !directory} placeholder={zh ? "选择目录 ABI" : "Select directory ABI"} showSearch={{ optionFilterProp: "label" }}
        options={(directory?.entries || []).map(entry => ({ value: entry.relative_path, label: `${entry.contract_name} · ${entry.relative_path}` }))}
        onChange={path => { const entry = directory.entries.find(item => item.relative_path === path); update(index, { abiSelection: { scanId: directory.scan_id, relativePath: entry.relative_path, expectedFileDigest: entry.file_digest } }); }} />
      <Button size="small" disabled={disabled} onClick={() => onChange(bindings.filter((_, at) => at !== index))}>{zh ? "移除" : "Remove"}</Button>
    </div>)}
    <Button disabled={disabled || !directory || bindings.length >= 16} onClick={() => onChange([...bindings, { address: "", abiSelection: null }])}>{zh ? "添加 ABI 绑定" : "Add ABI binding"}</Button>
  </AdvancedOptions>;
}
