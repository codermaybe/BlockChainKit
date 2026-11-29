import { useEffect, useState } from "react";
import { inspectRpcJson } from "../../native/rpcConsole.js";
import { useToolActive } from "../../state/ToolLifecycleContext.jsx";

// Native supplies exact text and numeric annotations. A failed presentation
// helper must never hide the original response evidence.
export default function RpcJsonView({ json }) {
  const active = useToolActive();
  const [presentation, setPresentation] = useState(null);
  useEffect(() => {
    const controller = new AbortController();
    setPresentation(null);
    if (active && json?.length <= 262144) inspectRpcJson(json, { signal: controller.signal }).then(value => {
      if (!controller.signal.aborted) setPresentation(value);
    }).catch(() => { /* Original bytes remain visible. */ });
    return () => controller.abort();
  }, [active, json]);
  return <pre className="m-0 max-h-96 overflow-auto whitespace-pre-wrap break-all rounded-md bg-muted p-3 text-xs" tabIndex={0}>
    {presentation?.segments?.length ? presentation.segments.map((part, index) => <span key={index} title={part.path ? `${part.path}${part.decimal == null ? "" : `\nDecimal: ${part.decimal}`}` : undefined} className={part.decimal == null ? undefined : "cursor-help underline decoration-dotted underline-offset-4"}>{part.text}</span>) : presentation?.formatted_json || json}
  </pre>;
}
