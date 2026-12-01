import { useEffect, useRef, useState } from "react";
import { Alert, Button, Input, Select } from "antd";
import { prepareDebugSimulation, readDebugSimulation } from "../../native/debugTools.js";
import { decodeStorageLayoutWord } from "../../native/abiDirectory.js";
import { startRpcConsole } from "../../native/rpcConsole.js";
import { waitForOperation } from "../../native/client.js";
import { useToolActive } from "../../state/ToolLifecycleContext.jsx";
import { OperationLink } from "../../state/TaskCenterContext.jsx";
import { Field, Hint, Mono, TechDetails } from "../kit/workspace.jsx";

export function parseSlotWatches(text) {
  return text.split("\n").map(line => line.trim()).filter(Boolean).map(line => {
    const [address, slot, ...label] = line.split(/\s+/);
    if (!/^0x[\da-f]{40}$/i.test(address || "") || !/^0x[\da-f]{64}$/i.test(slot || "")) throw new Error("Each watch needs an address and 32-byte hex slot, optionally followed by a label.");
    return { address, slot, label: label.join(" ") };
  });
}
export default function DebugSimulationPanel({ chain, call, typedWatches = [], onClearWatches, active: requestedActive = true }) {
  const active = useToolActive(requestedActive); const controller = useRef(null);
  const [mode, setMode] = useState("simulate_v1"); const [watches, setWatches] = useState("");
  const [operation, setOperation] = useState(null); const [result, setResult] = useState(null);
  const [busy, setBusy] = useState(false); const [error, setError] = useState("");
  const context = JSON.stringify([chain.rpc, chain.chainId, call, mode, watches, typedWatches]);
  useEffect(() => {
    const next = new AbortController(); controller.current = next; setBusy(false); setError(""); setOperation(null); setResult(null);
    if (!active) next.abort(); return () => next.abort();
  }, [active, context]);
  const project = async (record, offset, signal) => {
    const labels = [...parseSlotWatches(watches), ...typedWatches.map(({ address, slot, label }) => ({ address, slot, label }))];
    const next = await readDebugSimulation({ operation_id: record.id, offset, limit: 50, watches: labels }, { signal });
    for (const change of next.changes) {
      if (signal.aborted) return;
      const watch = typedWatches.find(item => item.address.toLowerCase() === change.address.toLowerCase() && item.slot.toLowerCase() === change.slot?.toLowerCase());
      if (!watch || watch.plan.encoding !== "inplace") continue;
      const { label, encoding, number_of_bytes, offset } = watch.plan;
      for (const side of ["before", "after"]) {
        if (change[side] == null) continue;
        try { change[`typed_${side}`] = await decodeStorageLayoutWord({ label, encoding, number_of_bytes, offset, word: change[side] }); }
        catch (cause) { change.decode_error = cause.message; }
      }
    }
    if (!signal.aborted) setResult(next);
  };
  const run = async () => {
    const signal = controller.current?.signal; if (!active || busy || !signal || signal.aborted) return;
    setBusy(true); setError(""); setResult(null); setOperation(null);
    try {
      parseSlotWatches(watches);
      const prepared = await prepareDebugSimulation({ call: { ...call, state_overrides: typeof call.state_overrides === "string" ? (call.state_overrides.trim() ? JSON.parse(call.state_overrides) : []) : call.state_overrides }, mode }, { signal }); if (signal.aborted) return;
      const started = await startRpcConsole({ endpoint: chain.rpc, expectedNetwork: chain.chainId, method: prepared.method, paramsJson: prepared.params_json }, { signal });
      if (signal.aborted) return; setOperation(started);
      const completed = await waitForOperation(started, { signal }); if (signal.aborted) return;
      setOperation(completed); if (completed.error) throw new Error(completed.error.message);
      await project(completed, 0, signal);
    } catch (cause) { if (!signal.aborted) setError(cause.message); }
    finally { if (!signal.aborted) setBusy(false); }
  };
  const page = async offset => {
    const signal = controller.current?.signal; if (!operation || busy || signal?.aborted) return;
    setBusy(true); setError("");
    try { await project(operation, offset, signal); }
    catch (cause) { if (!signal.aborted) setError(cause.message); }
    finally { if (!signal.aborted) setBusy(false); }
  };
  return <div className="flex flex-col gap-3">
    <Field label="RPC simulation method"><Select aria-label="RPC simulation method" className="w-full" value={mode} onChange={setMode} options={[{ value: "simulate_v1", label: "eth_simulateV1 · validation false" }, { value: "state_diff", label: "debug_traceCall · generic prestate diff" }]} /></Field>
    <Hint>Normal eth_call and call tree remain above. These methods require node support and fail explicitly if unsupported; no automatic fallback and no broadcast. simulateV1 transfers are event evidence, not guaranteed token balance changes.</Hint>
    {mode === "state_diff" && <Field label="Watched storage slots (optional labels)" hint="One address + 32-byte hex slot + optional label per line. All actual changes remain visible."><Input.TextArea aria-label="Watched storage slots" rows={3} value={watches} onChange={event => setWatches(event.target.value)} className="font-mono !text-xs" /></Field>}
    {!!typedWatches.length && <div className="rounded border border-border p-2 text-xs"><span>{typedWatches.length} compiler-typed watched variables</span><ul className="my-2 pl-4">{typedWatches.map((watch, index) => <li key={index} className="break-all">{watch.label} · {watch.plan.label} · {watch.address}</li>)}</ul>{onClearWatches && <Button size="small" onClick={onClearWatches}>Clear typed watches</Button>}</div>}
    <Button disabled={!active || busy || !call.function || !call.address} loading={busy} onClick={run}>Run selected RPC simulation</Button>
    {error && <Alert type="error" title={error} showIcon />}
    {operation && <OperationLink id={operation.id} />}
    {result && <>
      <p className="m-0 text-xs text-muted-foreground">{result.source} · {result.elapsed_ms} ms · {result.total_changes} changes</p>
      {!!result.calls.length && <div className="flex flex-col gap-2">{result.calls.map((item, index) => <div key={index} className="rounded border border-border p-2 text-xs"><strong>Call {index + 1}: {item.status}</strong> · gas {item.gas_used}{item.error && <p className="text-destructive">{item.error}</p>}<TechDetails summary="Return / revert bytes">{() => <Mono>{item.revert_data || item.return_data}</Mono>}</TechDetails></div>)}</div>}
      {!!result.changes.length && <div className="max-h-96 overflow-auto"><table className="w-full text-left text-xs"><thead><tr><th>Account / field / slot</th><th>Before</th><th>After / delta</th></tr></thead><tbody>{result.changes.map((change, index) => <tr key={index} className="border-t border-border align-top"><td className="max-w-48 break-all p-2"><Mono>{change.address}</Mono><div>{change.label || change.field}</div>{change.decode_error && <p className="text-destructive">Typed decode: {change.decode_error}</p>}{change.slot && <TechDetails summary="Storage slot">{() => <Mono>{change.slot}</Mono>}</TechDetails>}</td><td className="max-w-40 break-all p-2"><Mono>{change.typed_before != null ? String(change.typed_before) : change.before ?? "not supplied"}</Mono></td><td className="max-w-40 break-all p-2"><Mono>{change.typed_after != null ? String(change.typed_after) : change.after ?? "not supplied"}</Mono>{change.delta != null && <div>Δ {change.delta}</div>}</td></tr>)}</tbody></table></div>}
      {!!result.transfers.length && <TechDetails summary={`${result.transfers.length} event transfers (not balance proof)`}>{() => <div className="max-h-64 overflow-auto">{result.transfers.map((transfer, index) => <p key={index} className="break-all text-xs">{transfer.asset} · {transfer.from} → {transfer.to} · {transfer.value}</p>)}</div>}</TechDetails>}
      {!result.calls.length && !result.changes.length && <Hint>No call results or changed slots were reported on this page.</Hint>}
      <div className="flex gap-2"><Button size="small" disabled={busy} onClick={() => page(0)}>First page</Button>{result.next_offset != null && <Button size="small" disabled={busy} onClick={() => page(result.next_offset)}>Load next 50 changes</Button>}</div>
      <TechDetails summary="Raw page / artifact provenance">{() => <pre className="max-h-64 overflow-auto whitespace-pre-wrap break-all text-xs">{JSON.stringify(result, null, 2)}</pre>}</TechDetails>
    </>}
  </div>;
}
