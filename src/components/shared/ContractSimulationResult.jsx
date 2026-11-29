import CallTraceView from "./CallTraceView.jsx";
import { Alert } from "antd";
import { useI18n } from "../../lib/i18n.jsx";
import { OperationLink } from "../../state/TaskCenterContext.jsx";
import { DataList, Hint, Mono, StateTag, StatusBanner, TechDetails } from "../kit/workspace.jsx";

export default function ContractSimulationResult({ workbench, onBindCandidate }) {
  const { locale } = useI18n();
  const zh = locale === "zh";
  const { operation, result, error } = workbench;
  if (!operation) return null;
  const decoded = result?.revert?.status === "decoded" ? result.revert.decoded : null;
  return <div className="flex flex-col gap-3">
    <div className="flex items-center justify-between gap-2"><StateTag tone={result?.failure ? "danger" : "info"}>{result?.trace ? "debug_traceCall" : "eth_call"}</StateTag><OperationLink id={operation.id} /></div>
    <Hint>{zh ? "本次调用仅模拟执行，不签名、不广播，也不改变链上状态。模拟成功不保证后续真实交易成功。" : "This call simulates execution without signing, broadcasting, or changing chain state. Simulation success does not guarantee a later transaction will succeed."}</Hint>
    {!result && !error && <StatusBanner title={zh ? "正在模拟调用" : "Simulating call"} />}
    {error && <Alert type="error" showIcon title={error} />}
    {result && <DataList items={[
      { key: "function", label: zh ? "函数" : "Function", wide: true, children: <Mono>{result.fn}</Mono> },
      { key: "from", label: "From", children: result.from ? <Mono copyable>{result.from}</Mono> : (zh ? "节点默认" : "Node default") },
      { key: "block", label: "Block", children: result.block },
      { key: "value", label: zh ? "模拟原生币数量" : "Simulated native value", children: result.value },
    ]} />}
    {result?.trace && <CallTraceView diagnostic={result.trace.call_trace} onBindCandidate={onBindCandidate} params={result.trace.params} operation={operation} />}
    {result?.stateOverrides && <TechDetails summary={zh ? "本次模拟状态覆盖" : "State overrides used"}>{() => <pre className="m-0 max-h-64 overflow-auto whitespace-pre-wrap break-all text-xs">{JSON.stringify(result.stateOverrides, null, 2)}</pre>}</TechDetails>}
    {result?.output && <DataList items={result.output.parameters.map((parameter, index) => ({ key: String(index), wide: true,
      label: `${parameter.name || `#${index + 1}`} · ${parameter.type}`,
      children: <Mono copyable>{typeof parameter.value === "string" ? parameter.value : JSON.stringify(parameter.value)}</Mono>,
    }))} />}
    {result?.output && !result.output.parameters.length && <p className="m-0 text-xs text-muted-foreground">{zh ? "调用成功，函数没有返回值。" : "Call succeeded; the function has no return values."}</p>}
    {decoded && <><Mono>{decoded.signature}</Mono><DataList items={decoded.parameters.map((parameter, index) => ({ key: String(index), wide: true, label: `${parameter.name || `#${index + 1}`} · ${parameter.type}`, children: <Mono copyable>{typeof parameter.value === "string" ? parameter.value : JSON.stringify(parameter.value)}</Mono> }))} /></>}
    {result?.failure && !decoded && <Hint>{result.revert?.error?.message || (zh ? "节点未提供可解码的 revert 数据；保留原始错误供检查。" : "The node provided no decodable revert data. Inspect the original error below.")}</Hint>}
    {result && !result.trace && <TechDetails summary={zh ? "模拟原始结果" : "Raw simulation evidence"}>{() => <pre className="m-0 max-h-80 overflow-auto whitespace-pre-wrap break-all text-xs">{JSON.stringify(result.error || { data: result.raw }, null, 2)}</pre>}</TechDetails>}
  </div>;
}
