import { useCallback, useEffect, useState } from "react";
import { Alert, Button, Input, Typography, message } from "antd";
import { CopyOutlined } from "@ant-design/icons";
import { convertEvmUnits } from "../../../../native/client.js";
import { useI18n } from "../../../../lib/i18n.jsx";

const EMPTY = { wei: "", gwei: "", ether: "" };
const UNITS = [
  { field: "ether", decimals: 18 },
  { field: "gwei", decimals: 9 },
  { field: "wei", decimals: 0 },
];

export default function UnitConverter() {
  const { locale } = useI18n();
  const zh = locale === "zh";
  const [draft, setDraft] = useState({ unit: "ether", value: "" });
  const [snapshot, setSnapshot] = useState(null);
  const { unit, value } = draft;
  useEffect(() => {
    if (!value) return;
    let closed = false;
    const timer = setTimeout(() => {
      convertEvmUnits(value, unit).then(
        (result) => { if (!closed) setSnapshot({ unit, value, result, error: "" }); },
        (cause) => { if (!closed) setSnapshot({ unit, value, result: EMPTY, error: cause.message }); },
      );
    }, 200);
    return () => { closed = true; clearTimeout(timer); };
  }, [unit, value]);
  const current = value && snapshot?.unit === unit && snapshot.value === value ? snapshot : null;
  const fields = value ? { ...(current?.result || EMPTY), [unit]: value } : EMPTY;
  const loading = !!value && !current;
  const copy = useCallback(async (content) => {
    try { await navigator.clipboard.writeText(content); message.success(zh ? "已复制" : "Copied"); }
    catch { message.error(zh ? "复制失败" : "Copy failed"); }
  }, [zh]);
  const label = (field) => field === "wei" ? (zh ? "Wei（整数）" : "Wei (integer)") : field === "gwei" ? "Gwei" : "Ether";
  const decimalsHint = (decimals) => decimals ? (zh ? `最多 ${decimals} 位小数` : `Up to ${decimals} decimals`) : (zh ? "非负整数" : "Unsigned integer");

  return <section className="max-w-3xl rounded-lg border border-border bg-card shadow-sm">
    <div className="divide-y divide-border">
      {UNITS.map(({ field, decimals }) => <div key={field} className="grid gap-2 px-5 py-4 sm:grid-cols-[120px_minmax(0,1fr)] sm:items-center">
        <div>
          <label htmlFor={`units-${field}`} className="block text-[13px] font-medium text-foreground">{label(field)}</label>
          <span className="text-[11px] text-muted-foreground">{decimalsHint(decimals)}</span>
        </div>
        <Input id={`units-${field}`} aria-busy={loading} aria-invalid={field === unit && !!current?.error} maxLength={160} value={fields[field]} onChange={(event) => setDraft({ unit: field, value: event.target.value })}
          placeholder="0" inputMode="decimal" className="font-mono"
          suffix={<Button type="text" size="small" aria-label={`${zh ? "复制" : "Copy"} ${field}`} icon={<CopyOutlined />} disabled={!fields[field] || loading || !!current?.error} onClick={() => copy(fields[field])} />} />
      </div>)}
    </div>
    <div className="flex min-h-11 flex-col justify-center gap-2 border-t border-border bg-muted/40 px-5 py-3">
      {current?.error ? <Alert type="error" title={current.error} showIcon />
        : loading ? <Typography.Text type="secondary" role="status" className="!text-xs">{zh ? "换算中…" : "Converting…"}</Typography.Text>
          : <Typography.Text type="secondary" className="!text-xs">{zh ? "输入任意一项，其余两项按 uint256 精确换算。" : "Type in any field; the others convert exactly within uint256."}</Typography.Text>}
    </div>
  </section>;
}
