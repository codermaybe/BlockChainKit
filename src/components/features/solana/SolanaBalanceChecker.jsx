import { useEffect, useRef, useState } from "react";
import { Alert, Button, Card, Input, InputNumber, Radio, Space, Typography } from "antd";
import { useSolanaCluster } from "../../../hooks/useSolanaCluster.js";
import { useI18n } from "../../../lib/i18n.jsx";
import { startSolanaReadBatch } from "../../../native/client.js";
import { parseLineItems } from "../../../utils/presentation.js";
import ChainRpcSelector from "../../shared/ChainRpcSelector.jsx";
import SolanaReadBatchPanel from "../../shared/SolanaReadBatchPanel.jsx";

export default function SolanaBalanceChecker({ active = true }) {
  const { locale } = useI18n(); const zh = locale === "zh";
  const cluster = useSolanaCluster();
  const [mode, setMode] = useState("sol");
  const [mint, setMint] = useState("");
  const [addresses, setAddresses] = useState("");
  const [concurrency, setConcurrency] = useState(8);
  const [expectedGenesis, setExpectedGenesis] = useState(cluster.genesisHash);
  const [batch, setBatch] = useState(null);
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  const view = useRef(null);
  useEffect(() => { const controller = new AbortController(); view.current = controller; setBusy(false); setError(""); setBatch(null); if (!active) controller.abort(); return () => controller.abort(); }, [cluster.clusterKey, cluster.rpc, active]);
  useEffect(() => { setExpectedGenesis(cluster.genesisHash); }, [cluster.genesisHash]);
  const start = async () => {
    const signal = view.current.signal; setBusy(true); setError("");
    try {
      const next = await startSolanaReadBatch({ endpoint: cluster.rpc, expectedGenesisHash: expectedGenesis, addresses: parseLineItems(addresses), asset: mode === "sol" ? { kind: "sol" } : { kind: "spl", mint }, concurrency });
      if (!signal.aborted) setBatch(next);
    } catch (cause) { if (!signal.aborted) setError(cause.message); }
    finally { if (!signal.aborted) setBusy(false); }
  };
  if (!active) return null;
  return <Card title={zh ? "Solana 余额查询" : "Solana balance reads"}>
    <Space orientation="vertical" style={{ width: "100%" }}>
      <ChainRpcSelector family="solana_rpc" chainKey={cluster.clusterKey} rpc={cluster.rpc} chainOptions={cluster.clusterOptions} onChangeChain={cluster.onChangeCluster} onChangeRpc={cluster.onChangeRpc} disabled={busy} />
      <label>{zh ? "预期 Genesis Hash" : "Expected genesis hash"}<Input aria-label="Expected genesis hash" value={expectedGenesis} onChange={(event) => setExpectedGenesis(event.target.value)} disabled={busy} /></label>
      <Radio.Group value={mode} onChange={(event) => setMode(event.target.value)} disabled={busy}><Radio value="sol">SOL</Radio><Radio value="spl">SPL / Token-2022</Radio></Radio.Group>
      {mode === "spl" && <label>Mint<Input aria-label="Mint" value={mint} onChange={(event) => setMint(event.target.value)} disabled={busy} /></label>}
      <label>{zh ? "地址（每行一个，最多 50 个）" : "Addresses (one per line, up to 50)"}<Input.TextArea aria-label="Solana addresses" rows={6} value={addresses} onChange={(event) => setAddresses(event.target.value)} disabled={busy} maxLength={6500} /></label>
      <label>{zh ? "并发上限" : "Concurrency limit"}<InputNumber min={1} max={8} value={concurrency} onChange={setConcurrency} disabled={busy} /></label>
      <Typography.Text type="secondary">{zh ? "网络、地址、mint 与精度由 Rust 核验。输入变化不会修改已记录批次；停止和重启不会自动重跑。" : "Native Core verifies the network, addresses, mint and decimals. Draft edits do not change recorded batches; stopping or restarting never reruns them automatically."}</Typography.Text>
      {error && <Alert type="error" title={error} showIcon />}
      <Button type="primary" onClick={start} loading={busy}>{zh ? "启动固定查询" : "Start frozen reads"}</Button>
      {batch && <SolanaReadBatchPanel key={batch.operation.id} batch={batch} />}
    </Space>
  </Card>;
}
