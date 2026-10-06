import { useEffect, useRef, useState } from "react";
import { Alert, Button, Card, Input, InputNumber, Radio, Space } from "antd";
import { startEvmReadBatch } from "../../../native/client.js";
import { useChainRpc } from "../../../hooks/useChainRpc.js";
import { useI18n } from "../../../lib/i18n.jsx";
import ChainRpcSelector from "../../shared/ChainRpcSelector.jsx";
import ReadBatchOperationPanel from "../../shared/ReadBatchOperationPanel.jsx";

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
      const result = await startEvmReadBatch({ endpoint:chain.rpc,expectedNetwork:chain.chainId,addresses:addresses.split(/\r?\n/).map((value) => value.trim()).filter(Boolean),asset:mode === "native" ? {kind:"native"} : {kind:"erc20",token},concurrency });
      if(!signal.aborted)setBatch(result);
    } catch (cause) { if(!signal.aborted)setError(cause.message); }
    finally { if(!signal.aborted)setBusy(false); }
  };
  return <Card title={zh ? "批量余额查询" : "Batch balance reads"}>
    <Space orientation="vertical" style={{width:"100%"}}>
      <Alert type="info" showIcon title={zh ? "Rust 固定地址列表并执行查询" : "Native Core freezes and executes the address list"} description={zh ? "每批最多 50 个地址，并发上限 8。编辑草稿不会改变已启动的任务；失败或中断的任务不会自动重试。可在任务中心重新查看结果。" : "Up to 50 addresses with concurrency at most 8. Editing the draft does not change active tasks. Failures and interruptions are not retried automatically. Reopen results in the task center."} />
      <ChainRpcSelector {...chain} disabled={busy} />
      <Radio.Group value={mode} onChange={(event) => setMode(event.target.value)} disabled={busy} options={[{label:zh ? "原生币" : "Native asset",value:"native"},{label:"ERC20",value:"erc20"}]} />
      {mode === "erc20" && <Input aria-label={zh ? "代币合约" : "Token contract"} value={token} onChange={(event) => setToken(event.target.value)} disabled={busy} placeholder="0x..." />}
      <InputNumber aria-label={zh ? "并发上限" : "Concurrency limit"} min={1} max={8} precision={0} value={concurrency} onChange={(value) => setConcurrency(value || 1)} disabled={busy} />
      <Input.TextArea aria-label={zh ? "地址列表" : "Address list"} rows={6} value={addresses} onChange={(event) => setAddresses(event.target.value)} disabled={busy} placeholder={zh ? "每行一个地址" : "One address per line"} />
      {error && <Alert type="error" title={error} />}
      <Button type="primary" loading={busy} onClick={start}>{zh ? "固定列表并开始查询" : "Freeze list and start reads"}</Button>
      {batch && <ReadBatchOperationPanel key={batch.operation.id} batch={batch} />}
    </Space>
  </Card>;
}
