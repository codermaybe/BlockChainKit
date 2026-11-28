import { useToolActive } from "../../../../state/ToolLifecycleContext.jsx";
import { useEffect, useRef, useState } from "react";
import { Alert, Button, Checkbox, Input, InputNumber } from "antd";
import { useAbiDescription } from "../../../../hooks/useAbiDescription.js";
import { startEvmObservation } from "../../../../native/client.js";
import { useChainRpc } from "../../../../hooks/useChainRpc.js";
import { useI18n } from "../../../../lib/i18n.jsx";
import ChainRpcSelector from "../../../shared/ChainRpcSelector.jsx";
import ObservationOperationPanel from "../../../shared/ObservationOperationPanel.jsx";
import { AdvancedOptions, Field, FormPanel, FormSection, ResultPanel, ToolLayout } from "../../../kit/workspace.jsx";

export default function ContractEventListener({ active: requestedActive = true }) {
  const active = useToolActive(requestedActive);
  const { locale } = useI18n();
  const zh = locale === "zh";
  const chain = useChainRpc();
  const [address, setAddress] = useState("");
  const [abi, setAbi] = useState("");
  const [events, setEvents] = useState([]);
  const [fromBlock, setFromBlock] = useState("");
  const [maxPolls, setMaxPolls] = useState(100);
  const [pollIntervalMs, setPollIntervalMs] = useState(3000);
  const [observation, setObservation] = useState(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const view = useRef(null);
  const pending = useRef(false);
  useEffect(() => {
    const controller=new AbortController();view.current=controller;
    pending.current = false; setBusy(false);
    if (!active) controller.abort();
    return () => controller.abort();
  }, [chain.chainKey, chain.rpc, address, active]);
  useEffect(() => {setBusy(false);setError("");setObservation(null);}, [chain.chainKey, chain.rpc, address]);
  const { description, error: abiError, loading: abiLoading } = useAbiDescription(abi, active);
  const rows = description.events.map((event) => ({ key: event.signature, name: event.name, anonymous: event.anonymous, inputs: event.inputs.map((p) => `${p.type} ${p.name || ""}`.trim()).join(", ") }));
  const selectable = rows.filter((row) => !row.anonymous).map((row) => row.key);
  const toggle = (key, checked) => setEvents((current) => checked ? [...current, key] : current.filter((item) => item !== key));
  const start = async () => {
    const signal=view.current.signal;
    if (!active || signal.aborted || pending.current) return;
    pending.current = true;
    setBusy(true); setError("");
    try {
      const next=await startEvmObservation({endpoint:chain.rpc,expectedNetwork:chain.chainId,address,abi,events,fromBlock,pollIntervalMs,maxPolls});
      if (!signal.aborted) setObservation(next);
    } catch (cause) { if (!signal.aborted) setError(cause.message); }
    finally { if (!signal.aborted) { pending.current = false; setBusy(false); } }
  };
  return <ToolLayout
    form={<FormPanel footer={<>
      {error && <Alert type="error" showIcon title={error} />}
      <Button type="primary" block loading={busy} disabled={abiLoading || !!abiError || !events.length} onClick={start}>
        {events.length ? (zh ? `观察 ${events.length} 个事件` : `Observe ${events.length} event${events.length > 1 ? "s" : ""}`) : (zh ? "创建观察任务" : "Create observation")}
      </Button>
    </>}>
      <FormSection title={zh ? "网络" : "Network"}>
        <ChainRpcSelector {...chain} disabled={busy} />
      </FormSection>
      <FormSection title={zh ? "合约" : "Contract"}>
        <Field label={zh ? "合约地址" : "Contract address"} htmlFor="observation-address">
          <Input id="observation-address" value={address} onChange={(e) => setAddress(e.target.value)} placeholder="0x..." className="font-mono" disabled={busy} />
        </Field>
        <Field label={zh ? "合约 ABI（JSON）" : "Contract ABI (JSON)"} htmlFor="observation-abi">
          <Input.TextArea id="observation-abi" rows={4} value={abi} onChange={(e) => { setAbi(e.target.value); setEvents([]); }} placeholder={zh ? "粘贴 ABI JSON，事件会自动列出" : "Paste ABI JSON; events are listed automatically"} className="font-mono !text-xs" disabled={busy} />
        </Field>
        {abiError && <Alert type="error" showIcon title={abiError} />}
      </FormSection>
      <FormSection
        title={zh ? "观察事件" : "Events"}
        extra={selectable.length > 1 && <button type="button" className="text-xs font-medium text-primary hover:underline" onClick={() => setEvents(events.length === selectable.length ? [] : selectable)}>
          {events.length === selectable.length ? (zh ? "取消全选" : "Clear") : (zh ? "全选" : "Select all")}
        </button>}
      >
        {rows.length ? <ul className="scroll-surface m-0 flex max-h-56 list-none flex-col gap-1 overflow-y-auto p-0" tabIndex={0}>
          {rows.map((row) => <li key={row.key}>
            <Checkbox checked={events.includes(row.key)} disabled={row.anonymous || busy} onChange={(event) => toggle(row.key, event.target.checked)}>
              <span className="text-[13px] font-medium">{row.name}</span>
              <span className="ml-1.5 font-mono text-[11px] text-muted-foreground">({row.inputs})</span>
              {row.anonymous && <span className="ml-1.5 text-[11px] text-muted-foreground">{zh ? "匿名事件不支持" : "anonymous events unsupported"}</span>}
            </Checkbox>
          </li>)}
        </ul> : <p className="m-0 text-xs text-muted-foreground">{abiLoading ? (zh ? "解析 ABI…" : "Parsing ABI…") : (zh ? "粘贴 ABI 后在此勾选要观察的事件。" : "Paste an ABI to choose events here.")}</p>}
      </FormSection>
      <FormSection>
        <AdvancedOptions title={zh ? "范围与预算" : "Range and budget"} summary={zh ? `${fromBlock || "最新区块"}起 · ${maxPolls} 轮 · ${pollIntervalMs / 1000}s` : `from ${fromBlock || "tip"} · ${maxPolls} polls · ${pollIntervalMs / 1000}s`}>
          <Field label={zh ? "起始区块" : "Start block"} htmlFor="observation-block" hint={zh ? "十进制，留空则从首次读取的最新区块开始。" : "Decimal. Empty anchors at the first observed tip."}>
            <Input id="observation-block" value={fromBlock} onChange={(e) => setFromBlock(e.target.value)} disabled={busy} inputMode="numeric" />
          </Field>
          <div className="grid grid-cols-2 gap-3">
            <Field label={zh ? "轮询次数上限" : "Maximum polls"} htmlFor="observation-polls"><InputNumber id="observation-polls" className="!w-full" min={1} max={1000} value={maxPolls} onChange={setMaxPolls} disabled={busy} /></Field>
            <Field label={zh ? "轮询间隔（毫秒）" : "Poll interval (ms)"} htmlFor="observation-interval"><InputNumber id="observation-interval" className="!w-full" min={1000} max={30000} step={500} value={pollIntervalMs} onChange={setPollIntervalMs} disabled={busy} /></Field>
          </div>
          <p className="m-0 text-xs leading-relaxed text-muted-foreground">{zh ? "每轮最多读取 64 个区块，最多保留 200 条事件，达到预算后结束。" : "Each poll reads up to 64 blocks; up to 200 events are kept. The task ends at the budget."}</p>
        </AdvancedOptions>
      </FormSection>
    </FormPanel>}
    result={<ResultPanel title={zh ? "观察结果" : "Observation"} empty={!observation} emptyText={zh ? "启动后在此查看事件" : "Start an observation to see events here."}>
      {observation && <ObservationOperationPanel active={active} key={observation.operation.id} observation={observation} onContinuation={setObservation} />}
    </ResultPanel>}
  />;
}
