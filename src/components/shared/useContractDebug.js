import { useEffect, useRef, useState } from "react";
import { useOperationRefresh } from "../../hooks/useOperationRefresh.js";
import { waitForOperation } from "../../native/client.js";
import { startTransactionDebug } from "../../native/transactionDebug.js";

// Analysis snapshots remain historical when a draft changes. Only replies for
// the current context can publish; reopening observes an existing Native task.
export function useContractDebug({ active, chain, address, document, bindings = [] }) {
  const [hash, setHash] = useState("");
  const [snapshot, setSnapshot] = useState(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const [revision, setRevision] = useState(0);
  const current = useRef(null);
  const selection = document.directorySelection;
  const context = JSON.stringify([chain.rpc, String(chain.chainId), address, hash, selection, document.abi_digest, document.abi, bindings]);
  const matches = snapshot?.context === context;

  useEffect(() => {
    const view = { controller: new AbortController(), pending: false };
    current.current = view;
    setBusy(false); setError("");
    if (!active) view.controller.abort();
    return () => view.controller.abort();
  }, [active, context, revision]);

  useOperationRefresh(snapshot?.operation, active && matches, (operation) => {
    setSnapshot((previous) => previous?.context === context && previous.operation.id === operation.id ? { ...previous, operation } : previous);
  }, (cause) => { if (matches) setError(cause.message); });

  function invalidate() {
    current.current?.controller.abort();
    // An edit may preserve the context (for example, pasting the same hash).
    // Always replace the aborted view before the next explicit analysis.
    setRevision((value) => value + 1);
    setBusy(false); setError("");
  }
  function editHash(value) { invalidate(); setHash(value); }
  function importHash(value) { invalidate(); setSnapshot(null); setHash(value); }
  async function run(trace = false) {
    const view = current.current;
    if (!active || !view || view.controller.signal.aborted || view.pending || !document.abi || !address.trim() || !hash.trim()) return;
    if (bindings.some(binding => !binding.abiSelection || !binding.address.trim())) { setError("Complete or remove each trace ABI binding."); return; }
    if (trace && (!matches || !snapshot.operation.result?.transaction_debug?.inspection.receipt)) return;
    view.pending = true; setBusy(true); setError("");
    const { signal } = view.controller;
    try {
      const operation = await startTransactionDebug({ endpoint: chain.rpc, expectedNetwork: String(chain.chainId), hash: hash.trim(), focusAddress: address.trim(), abiSelection: selection, abi: document.abi, trace, bindings });
      if (signal.aborted) return;
      setSnapshot({ operation, context });
      const completed = await waitForOperation(operation, { signal });
      if (!signal.aborted) setSnapshot({ operation: completed, context });
    } catch (cause) {
      if (!signal.aborted) {
        if (cause.operation) setSnapshot({ operation: cause.operation, context });
        setError(cause.message);
      }
    } finally {
      view.pending = false;
      if (!signal.aborted) setBusy(false);
    }
  }
  return { hash, editHash, importHash, operation: snapshot?.operation, matches, busy, error, run, invalidate };
}
