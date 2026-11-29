import { Alert, Button } from "antd";
import { operationStateLabel, operationStateTone } from "../../../../utils/presentation.js";
import ArtifactViewer from "../../../shared/ArtifactViewer.jsx";
import RpcJsonView from "../../../shared/RpcJsonView.jsx";
import { CopyButton, DataList, Hint, StateTag, TechDetails } from "../../../kit/workspace.jsx";
export default function ConsoleResult({ operation, active, zh, locale, openTask }) {
  let result;
  try { result = operation.result && JSON.parse(operation.result.value); } catch { /* The original stored value stays available in task details. */ }
  return <div className="flex flex-col gap-3">
    <div className="flex flex-wrap items-center justify-between gap-2">
      <StateTag tone={operationStateTone(operation.state)}>{operationStateLabel(operation.state, locale)}</StateTag>
      <Button size="small" disabled={!openTask} onClick={() => openTask?.(operation.id)}>{zh ? "查看任务" : "View task"} #{operation.id}</Button>
    </div>
    {operation.state === "indeterminate" && <Hint tone="warning">{zh ? "请求可能已经改变节点状态，当前无法确认结果。先检查节点实际状态；此请求不会自动重试。" : "The request may have changed node state. Inspect the node before making another request; this request will not be retried automatically."}</Hint>}
    {operation.error && <Alert type="error" showIcon title={operation.error.message} />}
    <DataList items={[
      { key: "method", label: "RPC", children: operation.plan_snapshot?.request?.method },
      { key: "created", label: zh ? "请求时间" : "Requested at", children: operation.created_at_ms ? new Date(operation.created_at_ms).toLocaleString() : "—" },
      { key: "effect", label: zh ? "影响" : "Effect", children: operation.effect_class },
      { key: "chain", label: "Chain ID", children: operation.observed_chain_id || operation.plan_snapshot?.expected_network || "—" },
      { key: "endpoint", label: zh ? "来源" : "Source", children: operation.plan_snapshot?.endpoint, wide: true },
      result && { key: "time", label: zh ? "请求耗时" : "Request time", children: `${result.elapsed_ms} ms` },
      result && { key: "size", label: zh ? "响应大小" : "Response size", children: `${result.response_bytes} bytes` },
    ]} />
    {result?.decoded_form && <p className="m-0 text-xs text-muted-foreground">{zh ? "显示的是经过连接凭据保护处理的响应证据。" : "The displayed evidence has been processed to protect connection credentials."}</p>}
    {result?.response_json && <div>
      <div className="mb-1 flex items-center justify-between text-xs"><span>{zh ? "响应" : "Response"}</span><CopyButton value={result.response_json} /></div>
      <RpcJsonView json={result.response_json} />
    </div>}
    {operation.result?.artifact && <TechDetails active={active} summary={zh ? "完整响应证据" : "Complete response evidence"}>
      {() => <ArtifactViewer active={active} operationId={operation.id} artifact={operation.result.artifact} />}
    </TechDetails>}
    {operation.error?.detail && <TechDetails active={active} summary={zh ? "错误详情" : "Error details"}>{() => <pre className="m-0 overflow-auto whitespace-pre-wrap break-all text-xs">{JSON.stringify(operation.error.detail, null, 2)}</pre>}</TechDetails>}
    {operation.plan_snapshot?.request?.request_json && <TechDetails active={active} summary={zh ? "执行的请求" : "Executed request"}>{() => <pre className="m-0 overflow-auto whitespace-pre-wrap break-all text-xs">{operation.plan_snapshot.request.request_json}</pre>}</TechDetails>}
  </div>;
}
