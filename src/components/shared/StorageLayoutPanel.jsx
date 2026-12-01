import { useEffect, useRef, useState } from "react";
import { Alert, Button, Input } from "antd";
import { planStorageLayout } from "../../native/abiDirectory.js";
import { durableDebugRead } from "../../native/debugTools.js";
import { useToolActive } from "../../state/ToolLifecycleContext.jsx";
import { OperationLink } from "../../state/TaskCenterContext.jsx";
import { Field, Hint, Mono } from "../kit/workspace.jsx";

export function parseLayoutPath(text) {
  return text.split("\n").map(line => line.trim()).filter(Boolean).map(line => {
    const colon = line.indexOf(":"); const kind = line.slice(0, colon); const value = line.slice(colon + 1).trim();
    if (colon < 0 || !["field", "key", "index"].includes(kind) || !value) throw new Error("Use one field:name, key:value or index:number per line.");
    return { kind, value };
  });
}
export default function StorageLayoutPanel({ chain, address, block = "latest", selection, onApply, onWatch, active: requestedActive = true }) {
  const active = useToolActive(requestedActive);
  const [layout, setLayout] = useState(""); const [path, setPath] = useState("field:balances\nkey:0x0000000000000000000000000000000000000000");
  const [result, setResult] = useState(null); const [operations, setOperations] = useState([]);
  const [busy, setBusy] = useState(false); const [error, setError] = useState(""); const controller = useRef(null);
  const context = JSON.stringify([chain.rpc, chain.chainId, address, block, selection, layout, path]);
  useEffect(() => {
    const next = new AbortController(); controller.current = next; setBusy(false); setResult(null); setOperations([]); setError("");
    if (!active) next.abort();
    return () => next.abort();
  }, [active, context]);
  const run = async read => {
    const signal = controller.current?.signal; if (!active || busy || !signal || signal.aborted) return;
    setBusy(true); setError(""); setResult(null); setOperations([]);
    try {
      const request = { ...(layout.trim() ? { layout: JSON.parse(layout) } : { selection: selection && { scan_id: selection.scanId, relative_path: selection.relativePath, expected_file_digest: selection.expectedFileDigest } }), path: parseLayoutPath(path), words: [] };
      let readBlock = block;
      if (read) {
        if (block === "pending") throw new Error("Typed multiword decoding requires a mined block, not pending.");
        const requestedBlock = /^\d+$/.test(block) ? `0x${BigInt(block).toString(16)}` : block;
        const pinned = await durableDebugRead(chain, "eth_getBlockByNumber", [requestedBlock, false], signal); if (signal.aborted) return;
        if (!pinned.value?.number) throw new Error("Node did not return a concrete block for typed storage reads.");
        readBlock = pinned.value.number; setOperations(previous => [...previous, pinned.operation.id]);
      }
      const seen = new Set();
      for (let round = 0; round < 258; round++) {
        const planned = await planStorageLayout(request); if (signal.aborted) return;
        setResult({ ...planned, ...(read ? { read_block: readBlock } : {}) });
        if (!read) break;
        const missing = (planned.reads || []).filter(item => !seen.has(item.slot));
        if (!missing.length) break;
        if (seen.size + missing.length > 256) throw new Error("Layout exceeds the 256-word bounded read limit; select a narrower variable/path.");
        for (const item of missing) {
          const response = await durableDebugRead(chain, "eth_getStorageAt", [address, item.slot, readBlock], signal); if (signal.aborted) return;
          seen.add(item.slot); request.words.push({ slot: item.slot, value: response.value });
          setOperations(previous => [...previous, response.operation.id]);
        }
      }
    } catch (cause) { if (!signal.aborted) setError(cause.message); }
    finally { if (!signal.aborted) setBusy(false); }
  };
  return <div className="flex flex-col gap-3">
    <Field label="Solc storageLayout JSON" hint={selection ? "Leave empty to use the selected artifact’s layout, or paste a layout explicitly." : "Paste the compiler storageLayout object (storage + types)."}><Input.TextArea aria-label="Solc storageLayout JSON" rows={4} value={layout} onChange={event => setLayout(event.target.value)} className="font-mono !text-xs" /></Field>
    <Field label="Variable / path / mapping keys" hint="One step per line: field:balances → key:0x…; arrays use index:2; structs use field:member."><Input.TextArea aria-label="Variable / path / mapping keys" rows={3} value={path} onChange={event => setPath(event.target.value)} className="font-mono !text-xs" /></Field>
    <div className="flex flex-wrap gap-2"><Button disabled={!active || busy || (!layout.trim() && !selection)} loading={busy} onClick={() => run(false)}>Calculate typed slot</Button><Button disabled={!active || busy || !address.trim() || (!layout.trim() && !selection)} onClick={() => run(true)}>Read / decode via RPC</Button></div>
    <Hint>RPC reads are durable operations. Dynamic arrays and bytes may need multiple words. Packed offsets and types come from compiler metadata, not address heuristics.</Hint>
    {error && <Alert type="error" title={error} showIcon />}
    {result && <><div className="flex flex-wrap gap-2">{onApply && <Button size="small" disabled={busy} onClick={() => onApply(result.slot, false)}>Use calculated slot</Button>}{onWatch && <Button size="small" disabled={busy || !address.trim() || result.encoding !== "inplace"} onClick={() => onWatch({ address, slot: result.slot, label: path.split("\n").join(" / "), plan: result })}>Watch typed variable in state diff</Button>}{operations.map(id => <OperationLink key={id} id={id} />)}</div><pre className="max-h-80 overflow-auto whitespace-pre-wrap break-all text-xs"><Mono>{JSON.stringify(result, null, 2)}</Mono></pre></>}
  </div>;
}
