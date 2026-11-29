import { useState } from "react";
import { Button, Input } from "antd";
import { AdvancedOptions, Field, Hint } from "../../../kit/workspace.jsx";

export default function DevNodeToolbar({ zh, disabled, snapshot, onAction }) {
  const [seconds, setSeconds] = useState("3600");
  const [address, setAddress] = useState("");
  const [ether, setEther] = useState("100");
  const [slot, setSlot] = useState("0");
  const [value, setValue] = useState("0");
  const run = action => onAction(action);
  return <AdvancedOptions title={zh ? "Anvil / 本地节点快捷操作" : "Anvil / local node actions"} summary="31337 / 1337 · loopback">
    <Hint>{zh ? "按钮直接执行一次指定操作。仅限本机测试节点；执行前核对实际 Chain ID。" : "Each button executes its labelled action once on a loopback test node, after checking the actual Chain ID."}</Hint>
    <div className="flex flex-wrap gap-2">
      <Button disabled={disabled} onClick={() => run({ kind: "increase_time", seconds: "3600" })}>{zh ? "快进 1 小时" : "+1 hour"}</Button>
      <Button disabled={disabled} onClick={() => run({ kind: "increase_time", seconds: "86400" })}>{zh ? "快进 1 天" : "+1 day"}</Button>
      <Button disabled={disabled} onClick={() => run({ kind: "mine" })}>{zh ? "出 1 个区块" : "Mine 1 block"}</Button>
      <Button disabled={disabled} onClick={() => run({ kind: "snapshot" })}>Snapshot</Button>
      <Button disabled={disabled || !snapshot} onClick={() => run({ kind: "revert", snapshot_id: snapshot })}>Revert{snapshot ? ` ${snapshot}` : ""}</Button>
    </div>
    <Field label={zh ? "自定义快进秒数" : "Custom time increase (seconds)"} htmlFor="dev-seconds"><div className="flex gap-2"><Input id="dev-seconds" value={seconds} disabled={disabled} onChange={e => setSeconds(e.target.value)} maxLength={16} /><Button disabled={disabled} onClick={() => run({ kind: "increase_time", seconds })}>{zh ? "快进" : "Advance"}</Button></div></Field>
    <Field label={zh ? "测试地址" : "Test address"} htmlFor="dev-address"><Input id="dev-address" value={address} disabled={disabled} placeholder="0x…" maxLength={42} onChange={e => setAddress(e.target.value)} /></Field>
    <Field label={zh ? "设置余额 (ETH)" : "Set balance (ETH)"} htmlFor="dev-ether"><div className="flex gap-2"><Input id="dev-ether" value={ether} disabled={disabled} maxLength={160} onChange={e => setEther(e.target.value)} /><Button disabled={disabled || !address} onClick={() => run({ kind: "set_balance", address, ether })}>{zh ? "设置余额" : "Set balance"}</Button></div></Field>
    <AdvancedOptions title={zh ? "设置 Storage" : "Set storage"}>
      <Field label="Slot" htmlFor="dev-slot"><Input id="dev-slot" value={slot} maxLength={78} disabled={disabled} onChange={e => setSlot(e.target.value)} /></Field>
      <Field label={zh ? "值（十进制或 0x hex）" : "Value (decimal or 0x hex)"} htmlFor="dev-slot-value"><Input id="dev-slot-value" value={value} maxLength={78} disabled={disabled} onChange={e => setValue(e.target.value)} /></Field>
      <Button disabled={disabled || !address} onClick={() => run({ kind: "set_storage", address, slot, value })}>{zh ? "写入测试节点槽位" : "Set test-node storage"}</Button>
    </AdvancedOptions>
  </AdvancedOptions>;
}
