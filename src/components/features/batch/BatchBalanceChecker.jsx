import { useEffect, useRef, useState } from "react";
import { Alert, Button, Input, InputNumber, Radio } from "antd";
import { startEvmReadBatch } from "../../../native/client.js";
import { useChainRpc } from "../../../hooks/useChainRpc.js";
import { useI18n } from "../../../lib/i18n.jsx";
import { parseLineItems } from "../../../utils/presentation.js";
import ChainRpcSelector from "../../shared/ChainRpcSelector.jsx";
import ReadBatchOperationPanel from "../../shared/ReadBatchOperationPanel.jsx";
import { AdvancedOptions, Field, FormPanel, FormSection, ResultPanel, ToolLayout } from "../../kit/workspace.jsx";

export default function BatchBalanceChecker() {
  const { locale } = useI18n();
  const zh = locale === "zh";
  const chain = useChainRpc();
  const [mode, setMode] = useState("native");
  const [token, setToken] = useState("");
  const [addresses, setAddresses] = useState("");
  const [concurrency, setConcurrency] = useState(8);
  const [batch, setBatch] = useState(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const view=useRef(null);
  useEffect(()=>{const controller=new AbortController();view.current=controller;setBatch(null);setError("");setBusy(false);return()=>controller.abort();},[chain.chainKey,chain.rpc]);
  const start = async () => {
    const signal=view.current.signal;
    setBusy(true); setError("");
    try {
      const result = await startEvmReadBatch({ endpoint:chain.rpc,expectedNetwork:chain.chainId,addresses:parseLineItems(addresses),asset:mode === "native" ? {kind:"native"} : {kind:"erc20",token},concurrency });
      if(!signal.aborted)setBatch(result);
    } catch (cause) { if(!signal.aborted)setError(cause.message); }
    finally { if(!signal.aborted)setBusy(false); }
  };
  const count = parseLineItems(addresses).length;
  return <ToolLayout
    form={<FormPanel footer={<>
      {error && <Alert type="error" showIcon title={error} />}
      <Button type="primary" block loading={busy} onClick={start}>{zh ? "固定列表并开始查询" : "Freeze list and start reads"}</Button>
    </>}>
      <FormSection title={zh ? "网络" : "Network"}>
        <ChainRpcSelector {...chain} disabled={busy} />
      </FormSection>
      <FormSection title={zh ? "资产" : "Asset"}>
        <Radio.Group value={mode} onChange={(event) => setMode(event.target.value)} disabled={busy} optionType="button" buttonStyle="solid" options={[{label:zh ? `原生币 ${chain.symbol || ""}`.trim() : `Native ${chain.symbol || ""}`.trim(),value:"native"},{label:"ERC20",value:"erc20"}]} />
        {mode === "erc20" && <Field label={zh ? "代币合约" : "Token contract"}><Input aria-label={zh ? "代币合约" : "Token contract"} value={token} onChange={(event) => setToken(event.target.value)} disabled={busy} placeholder="0x..." className="font-mono" /></Field>}
      </FormSection>
      <FormSection title={zh ? "地址列表" : "Addresses"}>
        <Field extra={`${count} / 50`} hint={zh ? "每行一个地址。启动后列表被固定，编辑草稿不影响已启动的任务。" : "One address per line. The list is frozen at start; later edits do not change active tasks."}>
          <Input.TextArea aria-label={zh ? "地址列表" : "Address list"} rows={8} value={addresses} onChange={(event) => setAddresses(event.target.value)} disabled={busy} placeholder={"0x...\n0x..."} className="font-mono !text-xs" />
        </Field>
      </FormSection>
      <FormSection>
        <AdvancedOptions title={zh ? "高级选项" : "Advanced"} summary={`${zh ? "并发" : "concurrency"} ${concurrency}`}>
          <Field label={zh ? "并发上限" : "Concurrency limit"} hint={zh ? "1–8。失败或中断的任务不会自动重试。" : "1–8. Failed or interrupted tasks are not retried automatically."}>
            <InputNumber aria-label={zh ? "并发上限" : "Concurrency limit"} min={1} max={8} precision={0} value={concurrency} onChange={(value) => setConcurrency(value || 1)} disabled={busy} />
          </Field>
        </AdvancedOptions>
      </FormSection>
    </FormPanel>}
    result={<ResultPanel title={zh ? "查询结果" : "Results"} empty={!batch} emptyText={zh ? "启动后逐个地址显示余额与状态，可导出 CSV，也可在任务中心重新查看。" : "Balances and states appear per address once started. Export CSV or reopen from the task center."}>
      {batch && <ReadBatchOperationPanel key={batch.operation.id} batch={batch} />}
    </ResultPanel>}
  />;
}
