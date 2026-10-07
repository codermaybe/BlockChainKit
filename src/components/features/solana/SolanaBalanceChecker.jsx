import { useEffect, useRef, useState } from "react";
import { Alert, Button, Input, InputNumber, Radio } from "antd";
import { useSolanaCluster } from "../../../hooks/useSolanaCluster.js";
import { useI18n } from "../../../lib/i18n.jsx";
import { startSolanaReadBatch } from "../../../native/client.js";
import { parseLineItems } from "../../../utils/presentation.js";
import ChainRpcSelector from "../../shared/ChainRpcSelector.jsx";
import SolanaReadBatchPanel from "../../shared/SolanaReadBatchPanel.jsx";
import { AdvancedOptions, Field, FormPanel, FormSection, ResultPanel, ToolLayout } from "../../kit/workspace.jsx";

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
  const count = parseLineItems(addresses).length;
  const genesisCustom = expectedGenesis !== cluster.genesisHash;
  return <ToolLayout
    form={<FormPanel footer={<>
      {error && <Alert type="error" title={error} showIcon />}
      <Button type="primary" block onClick={start} loading={busy}>{zh ? "启动固定查询" : "Start frozen reads"}</Button>
    </>}>
      <FormSection title={zh ? "网络" : "Network"}>
        <ChainRpcSelector family="solana_rpc" chainLabel={zh ? "集群" : "Cluster"} chainKey={cluster.clusterKey} rpc={cluster.rpc} chainOptions={cluster.clusterOptions} onChangeChain={cluster.onChangeCluster} onChangeRpc={cluster.onChangeRpc} disabled={busy} />
      </FormSection>
      <FormSection title={zh ? "资产" : "Asset"}>
        <Radio.Group value={mode} onChange={(event) => setMode(event.target.value)} disabled={busy} optionType="button" buttonStyle="solid" options={[{ label: "SOL", value: "sol" }, { label: "SPL / Token-2022", value: "spl" }]} />
        {mode === "spl" && <Field label="Mint" htmlFor="solana-mint"><Input id="solana-mint" aria-label="Mint" value={mint} onChange={(event) => setMint(event.target.value)} disabled={busy} className="font-mono" /></Field>}
      </FormSection>
      <FormSection title={zh ? "地址" : "Addresses"}>
        <Field extra={`${count} / 50`} hint={zh ? "每行一个地址。网络、地址、mint 与精度由 Rust 核验。" : "One address per line. Native Core verifies the network, addresses, mint and decimals."}>
          <Input.TextArea aria-label="Solana addresses" rows={7} value={addresses} onChange={(event) => setAddresses(event.target.value)} disabled={busy} maxLength={6500} className="font-mono !text-xs" />
        </Field>
      </FormSection>
      <FormSection>
        <AdvancedOptions title={zh ? "高级选项" : "Advanced"} summary={`${zh ? "并发" : "concurrency"} ${concurrency}${genesisCustom ? (zh ? " · 自定义 genesis" : " · custom genesis") : ""}`}>
          <Field label={zh ? "预期 Genesis Hash" : "Expected genesis hash"} hint={zh ? "默认取所选集群的 genesis，仅在私有集群或自定义节点时修改。" : "Defaults to the selected cluster. Change only for private clusters or custom nodes."}>
            <Input aria-label="Expected genesis hash" value={expectedGenesis} onChange={(event) => setExpectedGenesis(event.target.value)} disabled={busy} className="font-mono !text-xs" />
          </Field>
          <Field label={zh ? "并发上限" : "Concurrency limit"}>
            <InputNumber min={1} max={8} value={concurrency} onChange={setConcurrency} disabled={busy} />
          </Field>
        </AdvancedOptions>
      </FormSection>
    </FormPanel>}
    result={<ResultPanel title={zh ? "查询结果" : "Results"} empty={!batch} emptyText={zh ? "每项结果保留独立 slot，不代表同一时刻的快照。停止或重启不会自动重跑。" : "Each read keeps its own slot rather than one atomic snapshot. Stopping or restarting never reruns automatically."}>
      {batch && <SolanaReadBatchPanel key={batch.operation.id} batch={batch} />}
    </ResultPanel>}
  />;
}
