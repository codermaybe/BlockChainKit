import { useCallback, useEffect, useState } from "react";
import { Alert, Button, Input, Typography, Space, message } from "antd";
import { CopyOutlined } from "@ant-design/icons";
import { convertEvmUnits } from "../../../../native/client.js";
import { useI18n } from "../../../../lib/i18n.jsx";

const { Title, Paragraph } = Typography;
const EMPTY = { wei: "", gwei: "", ether: "" };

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

  return <div style={{ maxWidth: 720 }}>
    <Title level={4}>{zh ? "单位换算器（Wei / Gwei / Ether）" : "Unit Converter (Wei / Gwei / Ether)"}</Title>
    <Paragraph type="secondary">{zh ? "输入任意一项，其余精确换算。支持非负 uint256，Gwei 最多 9 位小数，Ether 最多 18 位；不会发起交易。" : "Enter a value for exact conversion. Supports unsigned uint256, up to 9 decimal places for Gwei and 18 for Ether; no transaction is created."}</Paragraph>
    <Space orientation="vertical" style={{ width: "100%" }} size="middle">
      {current?.error && <Alert type="error" title={current.error} showIcon />}
      {loading && <Typography.Text type="secondary" role="status">{zh ? "换算中…" : "Converting…"}</Typography.Text>}
      {["wei", "gwei", "ether"].map((field) => <div key={field}>
        <label htmlFor={`units-${field}`} style={{ display: "block", marginBottom: 4 }}>{field === "wei" ? zh ? "Wei（整数）" : "Wei (integer)" : field === "gwei" ? "Gwei" : "Ether"}</label>
        <Input id={`units-${field}`} aria-busy={loading} aria-invalid={field === unit && !!current?.error} maxLength={160} value={fields[field]} onChange={(event) => setDraft({ unit: field, value: event.target.value })}
          suffix={<Button type="text" size="small" aria-label={`${zh ? "复制" : "Copy"} ${field}`} icon={<CopyOutlined />} disabled={!fields[field] || loading || !!current?.error} onClick={() => copy(fields[field])} />} />
      </div>)}
    </Space>
  </div>;
}
