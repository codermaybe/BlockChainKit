import { useEffect, useRef, useState } from "react";
import { startRpcInspection, waitForOperation } from "../../native/client.js";
import { decodeContractOutput, decodeContractRevert, encodeContractCalldata, prepareContractSimulation } from "../../native/contractWorkbench.js";
import { startCallDebug } from "../../native/transactionDebug.js";
import { useOperationRefresh } from "../../hooks/useOperationRefresh.js";

// A simulation is a durable finite read. Its draft has no Session Identity and
// cannot authorize the separate write Operation shown by the contract panel.
export function useContractWorkbench({ active, context, chain, abi, signature, args, address, from, block, value, stateOverrides = "", abiSelection, bindings = [] }) {
  const [busy, setBusy] = useState("");
  const [error, setError] = useState("");
  const [calldata, setCalldata] = useState(null);
  const [operation, setOperation] = useState(null);
  const [result, setResult] = useState(null);
  const view = useRef(null);
  const frozen = useRef(null);
  useEffect(() => {
    const controller = new AbortController(); view.current = { controller, pending: false };
    setBusy(""); if (!active) controller.abort();
    return () => { controller.abort(); view.current?.controller.abort(); };
  }, [active, context]);
  useEffect(() => { setError(""); setCalldata(null); setOperation(null); setResult(null); frozen.current = null; }, [context]);

  const decode = async (record, signal) => {
    const evidence = frozen.current;
    if (!evidence || signal.aborted) return;
    setOperation(record);
    if (record.error) {
      setError(record.error.detail?.message || record.error.message);
      const reverted = record.error.detail?.data == null ? null : await decodeContractRevert(evidence.abi, record.error.detail.data);
      if (!signal.aborted) setResult({ ...evidence, revert: reverted, failure: true, error: record.error });
      return;
    }
    if (record.state !== "succeeded") return;
    if (record.result?.kind === "call_debug") {
      setResult({ ...evidence, trace: record.result.call_debug }); setCalldata(record.result.call_debug?.params?.[0]?.data || null); setError(""); return;
    }
    if (record.result?.kind !== "rpc_read") throw new Error("The simulation has no RPC result");
    const raw = JSON.parse(record.result.value);
    if (typeof raw !== "string") throw new Error("The simulation returned no hex data");
    const output = await decodeContractOutput(evidence.outputSignature, raw);
    if (!signal.aborted) { setResult({ ...evidence, output, raw }); setError(""); }
  };
  useOperationRefresh(operation, active, async next => {
    const signal = view.current?.controller.signal;
    if (!signal || signal.aborted) return;
    try { await decode(next, signal); } catch (cause) { if (!signal.aborted) setError(cause.message); }
  }, cause => setError(cause.message));

  const run = async (kind, action) => {
    const current = view.current;
    if (!active || !current || current.controller.signal.aborted || current.pending) return;
    current.pending = true; setBusy(kind); setError("");
    try { await action(current.controller.signal); }
    catch (cause) { if (!current.controller.signal.aborted) setError(cause.message); }
    finally { current.pending = false; if (!current.controller.signal.aborted) setBusy(""); }
  };
  const encode = () => run("encode", async signal => {
    const encoded = await encodeContractCalldata({ abi, functionName: signature, args });
    if (!signal.aborted) setCalldata(encoded.data);
  });
  const simulate = () => run("simulate", async signal => {
    setOperation(null); setResult(null);
    const overrides = stateOverrides.trim() ? JSON.parse(stateOverrides) : [];
    const prepared = await prepareContractSimulation({ abi, functionName: signature, args, address, from, block, value, stateOverrides: overrides });
    if (signal.aborted) return;
    frozen.current = { abi, fn: signature, args: [...args], from, block, value, outputSignature: prepared.output_signature, stateOverrides: prepared.params[2] || null };
    setCalldata(prepared.data);
    const started = await startRpcInspection({ endpoint: chain.rpc, expectedNetwork: chain.chainId, method: prepared.method, params: prepared.params });
    if (signal.aborted) return;
    setOperation(started);
    try { await decode(await waitForOperation(started, { signal }), signal); }
    catch (cause) {
      if (signal.aborted) return;
      if (cause.operation) await decode(cause.operation, signal);
      else throw cause;
    }
  });
  const trace = () => run("trace", async signal => {
    if (!abiSelection) throw new Error("Select an ABI from the current directory before tracing a call.");
    if (bindings.some(binding => !binding.abiSelection || !binding.address.trim())) throw new Error("Complete or remove each trace ABI binding.");
    const overrides = stateOverrides.trim() ? JSON.parse(stateOverrides) : [];
    setOperation(null); setResult(null);
    frozen.current = { abi, fn: signature, args: [...args], from, block, value, stateOverrides: overrides };
    const started = await startCallDebug({ endpoint: chain.rpc, expectedNetwork: chain.chainId, abiSelection, functionName: signature, args, address, from, block, value, stateOverrides: overrides, bindings });
    if (signal.aborted) return;
    setOperation(started);
    try { await decode(await waitForOperation(started, { signal }), signal); }
    catch (cause) { if (!signal.aborted) { if (cause.operation) await decode(cause.operation, signal); else throw cause; } }
  });
  const clear = () => {
    view.current?.controller.abort(); view.current = { controller: new AbortController(), pending: false };
    setResult(null); setOperation(null); setError(""); setBusy(""); frozen.current = null;
  };
  return { busy, error, calldata, operation, result, encode, simulate, trace, clear };
}
