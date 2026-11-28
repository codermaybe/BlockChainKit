import { useEffect, useRef, useState } from "react";
import { Alert, Button, Input, Segmented } from "antd";
import { useSolanaCluster } from "../../../hooks/useSolanaCluster.js";
import { useOperationRefresh } from "../../../hooks/useOperationRefresh.js";
import { useI18n } from "../../../lib/i18n.jsx";
import { useToolActive } from "../../../state/ToolLifecycleContext.jsx";
import { OperationLink } from "../../../state/TaskCenterContext.jsx";
import { startSolanaInspection } from "../../../native/solanaInspection.js";
import { formatNativeUnits, waitForOperation } from "../../../native/client.js";
import { operationStateLabel, operationStateTone } from "../../../utils/presentation.js";
import ChainRpcSelector from "../../shared/ChainRpcSelector.jsx";
import { AdvancedOptions, DataList, Field, FormPanel, FormSection, Hint, Mono, ResultPanel, StateTag, TechDetails, ToolLayout } from "../../kit/workspace.jsx";

export function SolanaInspectionResult({ operation }) {
  const { locale } = useI18n(); const zh = locale === "zh";
  let data; try { data = operation.result && JSON.parse(operation.result.value); } catch { /* Raw result remains in the task record. */ }
  return <div className="flex flex-col gap-3">
    <div className="flex items-center justify-between gap-2"><StateTag tone={operationStateTone(operation.state)}>{operationStateLabel(operation.state, locale)}</StateTag><OperationLink id={operation.id} /></div>
    {operation.error && <Alert type="error" showIcon title={operation.error.message} />}
    {data && <>
      {data.kind === "account" && !data.exists && <Hint>{zh ? "此节点在查询区块未返回该账户。" : "The node returned no account at this slot."}</Hint>}
      {data.kind === "transaction" && !data.available && <Hint>{zh ? "此节点没有返回交易详情；可能尚未确认、历史已裁剪或签名不存在。状态查询结果如下。" : "Transaction details are unavailable: it may be unconfirmed, pruned or unknown. Signature status is shown below."}</Hint>}
      {data.metadata_available === false && <Hint>{zh ? "交易存在，但节点没有返回执行元数据。" : "The transaction exists but execution metadata is unavailable."}</Hint>}
      <DataList items={[
        { key: "id", label: data.kind === "account" ? "Pubkey" : "Signature", wide: true, children: <Mono copyable>{data.pubkey || data.signature}</Mono> },
        { key: "slot", label: "Slot", children: data.slot || data.status?.slot || "—" },
        data.status && { key: "confirmation", label: zh ? "确认状态" : "Confirmation", children: data.status.found ? data.status.confirmation_status : (zh ? "未找到" : "Not found") },
        data.owner && { key: "owner", label: "Owner program", wide: true, children: <Mono copyable>{data.owner}</Mono> },
        data.lamports != null && { key: "lamports", label: "Lamports", children: data.lamports },
        data.lamports != null && { key: "sol", label: "SOL", children: formatNativeUnits(data.lamports, 9) },
        data.data_length != null && { key: "size", label: zh ? "数据长度" : "Data length", children: `${data.data_length} bytes` },
        data.executable != null && { key: "executable", label: "Executable", children: String(data.executable) },
        data.fee_lamports != null && { key: "fee", label: zh ? "手续费" : "Fee", children: `${data.fee_lamports} lamports (${formatNativeUnits(data.fee_lamports, 9)} SOL)` },
        data.execution_success != null && { key: "execution", label: zh ? "执行结果" : "Execution", children: data.execution_success ? (zh ? "成功" : "Succeeded") : (zh ? "失败" : "Failed") },
        data.compute_units != null && { key: "compute", label: "Compute units", children: data.compute_units },
      ]} />
      {(data.error || data.status?.error) && <Alert type="error" showIcon title={zh ? "交易执行错误" : "Transaction execution error"} description={<pre className="whitespace-pre-wrap break-all text-xs">{JSON.stringify(data.error || data.status?.error, null, 2)}</pre>} />}
      {data.logs_available === false && <Hint>{zh ? "节点未保留执行日志。" : "The node has no execution logs."}</Hint>}
      {data.logs_truncated && <Hint>{zh ? `仅展示前 ${data.logs.length} / ${data.logs_total} 条日志，完整证据可在任务详情查看。` : `Showing ${data.logs.length} of ${data.logs_total} logs; inspect task evidence for the full response.`}</Hint>}
      {data.logs && <TechDetails summary={`Logs (${data.logs.length})`}>{() => <pre className="m-0 max-h-96 overflow-auto whitespace-pre-wrap break-all text-xs">{data.logs.join("\n") || (zh ? "无日志" : "No logs")}</pre>}</TechDetails>}
      <TechDetails summary={zh ? "网络与原始结果" : "Network and raw result"}>{() => <pre className="m-0 max-h-80 overflow-auto whitespace-pre-wrap break-all text-xs">{JSON.stringify(data,null,2)}</pre>}</TechDetails>
    </>}
  </div>;
}

export default function SolanaInspector({ active: requestedActive = true }) {
  const active = useToolActive(requestedActive); const { locale } = useI18n(); const zh = locale === "zh";
  const cluster = useSolanaCluster(); const [mode, setMode] = useState("transaction");
  const [input,setInput] = useState(""); const [genesis,setGenesis] = useState(cluster.genesisHash);
  const [operation,setOperation] = useState(null); const [error,setError] = useState(""); const [busy,setBusy] = useState(false);
  const view = useRef(null); const pending = useRef(false);
  useEffect(() => { setGenesis(cluster.genesisHash); },[cluster.genesisHash]);
  useEffect(() => { const controller = new AbortController(); view.current=controller; pending.current=false; setBusy(false); if(!active)controller.abort(); return ()=>controller.abort(); }, [active,cluster.rpc,mode,input,genesis]);
  useEffect(() => { setOperation(null); setError(""); }, [cluster.rpc,mode,input,genesis]);
  useOperationRefresh(operation,active,setOperation,cause=>setError(cause.message));
  async function inspect() {
    const signal = view.current?.signal; if(!active || signal?.aborted || pending.current)return;
    pending.current=true; setBusy(true);setError("");setOperation(null);
    try {
      const next=await startSolanaInspection({endpoint:cluster.rpc,expectedGenesisHash:genesis,query:mode==="account"?{kind:mode,pubkey:input}:{kind:mode,signature:input}});
      if(signal.aborted)return;setOperation(next);
      const done=await waitForOperation(next,{signal});if(!signal.aborted)setOperation(done);
    } catch(cause){if(!signal.aborted){setError(cause.message);if(cause.operation)setOperation(cause.operation);}}
    finally{if(!signal.aborted){pending.current=false;setBusy(false);}}
  }
  return <ToolLayout form={<FormPanel footer={<>
    {error&&!operation?.error&&<Alert type="error" showIcon title={error}/>}
    <Button type="primary" block loading={busy} onClick={inspect}>{zh?"查询":"Inspect"}</Button>
  </>}><FormSection title={zh?"网络":"Network"}>
    <ChainRpcSelector family="solana_rpc" chainLabel={zh?"集群":"Cluster"} chainKey={cluster.clusterKey} rpc={cluster.rpc} chainOptions={cluster.clusterOptions} onChangeChain={cluster.onChangeCluster} onChangeRpc={cluster.onChangeRpc} disabled={busy}/>
  </FormSection><FormSection>
    <Segmented block value={mode} onChange={setMode} options={[{value:"transaction",label:zh?"交易":"Transaction"},{value:"account",label:zh?"账户":"Account"}]}/>
    <Field label={mode==="transaction"?"Signature":"Pubkey"} htmlFor="solana-inspect-input"><Input.TextArea id="solana-inspect-input" rows={3} value={input} maxLength={128} onChange={e=>setInput(e.target.value)} className="!font-mono !text-xs"/></Field>
    <AdvancedOptions title={zh?"高级选项":"Advanced"}><Field label="Expected genesis hash"><Input aria-label="Expected genesis hash" value={genesis} onChange={e=>setGenesis(e.target.value)}/></Field></AdvancedOptions>
  </FormSection></FormPanel>} result={<ResultPanel title={zh?"检查结果":"Inspection result"} empty={!operation} emptyText={zh?"输入 Signature 或 Pubkey 后查询。":"Inspect a signature or public key."}>{operation&&<SolanaInspectionResult operation={operation}/>}</ResultPanel>}/>;
}
