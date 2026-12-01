import { useToolActive } from "../../../../state/ToolLifecycleContext.jsx";
import { useEffect, useState } from "react";
import { Alert, Input, Typography } from "antd";
import { CopyButton } from "../../../kit/workspace.jsx";
import { convertEvmUnits } from "../../../../native/client.js";
import { useI18n } from "../../../../lib/i18n.jsx";

const TEXT = {
  zh: {
    wei: "Wei（整数）",
    decimals: count => `最多 ${count} 位小数`,
    unsigned: "非负整数",
    converting: "换算中…",
    instructions: "输入任意一项，其余两项按 uint256 精确换算。",
    integerDigits: count => `${count} 位整数`,
    decimalDigits: (integer, fraction) => `整数 ${integer} 位 / 小数 ${fraction} 位`,
    leadingZeros: "（含前导零）",
  },
  en: {
    wei: "Wei (integer)",
    decimals: count => `Up to ${count} decimals`,
    unsigned: "Unsigned integer",
    converting: "Converting…",
    instructions: "Type in any field; the others convert exactly within uint256.",
    integerDigits: count => `${count} integer ${count === 1 ? "digit" : "digits"}`,
    decimalDigits: (integer, fraction) => `${integer} integer ${integer === 1 ? "digit" : "digits"} / ${fraction} decimal ${fraction === 1 ? "digit" : "digits"}`,
    leadingZeros: " (including leading zeros)",
  },
};

// Counts the displayed decimal characters; Native still validates the value.
function digitLabel(value, decimals, text) {
  if (!/^[0-9]+(?:\.[0-9]+)?$/.test(value)) return "";
  const [integer, fraction] = value.split(".");
  if (fraction?.length > decimals) return "";
  const label = fraction ? text.decimalDigits(integer.length, fraction.length) : text.integerDigits(integer.length);
  return label + (integer.length > 1 && integer.startsWith("0") ? text.leadingZeros : "");
}

const EMPTY = { wei: "", gwei: "", ether: "" };
const UNITS = [
  { field: "ether", decimals: 18 },
  { field: "gwei", decimals: 9 },
  { field: "wei", decimals: 0 },
];

export default function UnitConverter({ active: requestedActive = true }) {
  const active = useToolActive(requestedActive);
  const { locale } = useI18n();
  const text = TEXT[locale] || TEXT.en;
  const [draft, setDraft] = useState({ unit: "ether", value: "" });
  const [snapshot, setSnapshot] = useState(null);
  const { unit, value } = draft;
  useEffect(() => {
    if (!active || !value) return;
    let closed = false;
    const timer = setTimeout(() => {
      convertEvmUnits(value, unit).then(
        (result) => { if (!closed) setSnapshot({ unit, value, result, error: "" }); },
        (cause) => { if (!closed) setSnapshot({ unit, value, result: EMPTY, error: cause.message }); },
      );
    }, 200);
    return () => { closed = true; clearTimeout(timer); };
  }, [unit, value, active]);
  const current = value && snapshot?.unit === unit && snapshot.value === value ? snapshot : null;
  const fields = value ? { ...(current?.result || EMPTY), [unit]: value } : EMPTY;
  const loading = active && !!value && !current;
  const label = (field) => field === "wei" ? text.wei : field === "gwei" ? "Gwei" : "Ether";
  const decimalsHint = (decimals) => decimals ? text.decimals(decimals) : text.unsigned;

  return <section className="max-w-3xl rounded-lg border border-border bg-card">
    <div className="divide-y divide-border">
      {UNITS.map(({ field, decimals }) => {
        const digits = current?.error ? "" : digitLabel(fields[field], decimals, text);
        return <div key={field} className="grid gap-2 px-5 py-4 sm:grid-cols-[120px_minmax(0,1fr)] sm:items-center">
          <div>
            <label htmlFor={`units-${field}`} className="block text-[13px] font-medium text-foreground">{label(field)}</label>
            <span className="text-[11px] text-muted-foreground">{decimalsHint(decimals)}</span>
          </div>
          <div className="min-w-0">
            <Input id={`units-${field}`} aria-describedby={digits ? `units-${field}-digits` : undefined} aria-busy={loading} aria-invalid={field === unit && !!current?.error} maxLength={160} value={fields[field]} onChange={(event) => setDraft({ unit: field, value: event.target.value })}
              placeholder="0" inputMode="decimal" className="font-mono"
              suffix={<CopyButton value={fields[field]} disabled={loading || !!current?.error} />} />
            {digits && <span id={`units-${field}-digits`} className="mt-1 block text-[11px] tabular-nums text-muted-foreground">{digits}</span>}
          </div>
        </div>;
      })}
    </div>
    <div className="flex min-h-11 flex-col justify-center gap-2 border-t border-border bg-muted/40 px-5 py-3">
      {current?.error ? <Alert type="error" title={current.error} showIcon />
        : loading ? <Typography.Text type="secondary" role="status" className="!text-xs">{text.converting}</Typography.Text>
          : <Typography.Text type="secondary" className="!text-xs">{text.instructions}</Typography.Text>}
    </div>
  </section>;
}
