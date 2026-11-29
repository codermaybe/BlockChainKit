import { Input } from "antd";
import { useI18n } from "../../lib/i18n.jsx";
import { AdvancedOptions, Field, Hint } from "../kit/workspace.jsx";
const EXAMPLE = '[\n  {\n    "address": "0x…",\n    "balance": "1000000000000000000",\n    "nonce": "1",\n    "code": "0x60006000f3",\n    "state_diff": [{ "slot": "0", "value": "1" }]\n  }\n]';
export default function StateOverridesControl({ value, onChange, disabled }) {
  const { locale } = useI18n(); const zh = locale === "zh";
  return <AdvancedOptions title={zh ? "模拟状态覆盖 (State Overrides)" : "Simulation state overrides"} summary={value.trim() ? (zh ? "已填写" : "Configured") : ""}>
    <Field label={zh ? "覆盖 JSON 数组" : "Override JSON array"} htmlFor="contract-state-overrides">
      <Input.TextArea id="contract-state-overrides" value={value} rows={7} className="font-mono !text-xs" placeholder={EXAMPLE} disabled={disabled} onChange={event => onChange(event.target.value)} />
    </Field>
    <Hint>{zh ? "所有数值使用十进制或 0x 字符串；balance 单位为 Wei。仅填写需要覆盖的字段。state_diff 的 slot/value 为 uint256；Native 会补齐 32 字节。最多 16 个地址、256 个槽位。" : "Use decimal or 0x strings for every number; balance is in wei. Include only fields to override. Native pads uint256 state_diff slot/value to 32 bytes. Limits: 16 addresses, 256 slots."}</Hint>
    <Hint>{zh ? "仅用于 eth_call / debug_traceCall；真实发送不会包含这些覆盖。节点不支持时保留错误，不会去掉覆盖后自动重试。" : "Applies only to eth_call / debug_traceCall. Overrides never enter a write plan. Unsupported nodes return their error without retrying with overrides removed."}</Hint>
  </AdvancedOptions>;
}
