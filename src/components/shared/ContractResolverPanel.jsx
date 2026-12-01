import { useEffect, useRef, useState } from "react";
import { Alert, Button, Select } from "antd";
import { matchRuntimeBytecode, readDirectoryAbi, resolveContract } from "../../native/abiDirectory.js";
import { durableDebugRead } from "../../native/debugTools.js";
import { useToolActive } from "../../state/ToolLifecycleContext.jsx";
import { OperationLink } from "../../state/TaskCenterContext.jsx";
import { Hint, Mono } from "../kit/workspace.jsx";

export default function ContractResolverPanel({ chain, address, block = "latest", directory, onApply, active: requestedActive = true }) {
  const active = useToolActive(requestedActive); const controller = useRef(null);
  const [resolution, setResolution] = useState(null); const [matches, setMatches] = useState(null);
  const [choice, setChoice] = useState(null); const [operations, setOperations] = useState([]);
  const [busy, setBusy] = useState(false); const [error, setError] = useState("");
  const context = JSON.stringify([chain.rpc, chain.chainId, address, block, directory?.scan_id]);
  useEffect(() => {
    const next = new AbortController(); controller.current = next;
    setBusy(false); setError(""); setResolution(null); setMatches(null); setChoice(null); setOperations([]);
    if (!active) next.abort(); return () => next.abort();
  }, [active, context]);
  const run = async () => {
    const signal = controller.current?.signal; if (!active || busy || !signal || signal.aborted) return;
    setBusy(true); setError(""); setMatches(null); setChoice(null); setOperations([]);
    try {
      if (block === "pending") throw new Error("Proxy resolution needs a mined block, not pending.");
      const requestedBlock = /^\d+$/.test(block) ? `0x${BigInt(block).toString(16)}` : block;
      const pinned = await durableDebugRead(chain, "eth_getBlockByNumber", [requestedBlock, false], signal); if (signal.aborted) return;
      if (!pinned.value?.number || !pinned.value?.hash) throw new Error("Node did not return a concrete block number and hash.");
      setOperations(previous => [...previous, pinned.operation.id]);
      const observations = []; let resolved;
      for (let step = 0; step < 24; step++) {
        resolved = await resolveContract({ target_address: address, observations, block: pinned.value.number }); if (signal.aborted) return;
        setResolution({ ...resolved, pinned_block: pinned.value.number, pinned_hash: pinned.value.hash });
        if (resolved.complete || !resolved.reads?.length) break;
        for (const read of resolved.reads) {
          const params = [...read.params]; params[params.length - 1] = pinned.value.number;
          const response = await durableDebugRead(chain, read.method, params, signal); if (signal.aborted) return;
          setOperations(previous => [...previous, response.operation.id]);
          let observation = read.method === "eth_call"
            ? observations.find(item => item.beacon_word && `0x${item.beacon_word.slice(-40)}`.toLowerCase() === read.address.toLowerCase())
            : observations.find(item => item.address.toLowerCase() === read.address.toLowerCase());
          if (!observation) { observation = { address: read.address, code: "0x" }; observations.push(observation); }
          if (read.method === "eth_getCode") observation.code = response.value;
          else if (read.method === "eth_call") observation.beacon_result = response.value;
          else if (String(params[1]).toLowerCase() === "0x360894a13ba1a3210667c828492db98dca3e2076cc3735a920a3ca505d382bbc") observation.implementation_word = response.value;
          else observation.beacon_word = response.value;
        }
      }
      if (!resolved?.complete) throw new Error("Resolution did not complete within the bounded read limit.");
      if (!directory?.entries?.length) return;
      const code = observations.find(item => item.address.toLowerCase() === resolved.resolved_address.toLowerCase())?.code;
      if (!code || code === "0x") return;
      const candidates = directory.entries.map(entry => ({ scan_id: directory.scan_id, relative_path: entry.relative_path, expected_file_digest: entry.file_digest }));
      const next = { matches: [], ambiguous: false, warnings: [] };
      for (let offset = 0; offset < candidates.length; offset += 64) {
        const batch = await matchRuntimeBytecode({ code, candidates: candidates.slice(offset, offset + 64) }); if (signal.aborted) return;
        next.matches.push(...batch.matches); next.warnings.push(...batch.warnings);
      }
      const checked = await durableDebugRead(chain, "eth_getBlockByNumber", [pinned.value.number, false], signal); if (signal.aborted) return;
      setOperations(previous => [...previous, checked.operation.id]);
      if (checked.value?.hash !== pinned.value.hash) throw new Error("Pinned block changed during resolution. Resolve again before choosing an ABI.");
      next.ambiguous = next.matches.length > 1; next.warnings = [...new Set(next.warnings)]; setMatches(next);
    } catch (cause) { if (!signal.aborted) setError(cause.message); }
    finally { if (!signal.aborted) setBusy(false); }
  };
  const apply = async () => {
    const signal = controller.current?.signal; const candidate = matches?.matches?.[choice];
    const entry = directory?.entries.find(item => item.relative_path === candidate?.source.relative_path);
    if (!active || busy || !entry || signal?.aborted) return;
    setBusy(true); setError("");
    try {
      const checked = await durableDebugRead(chain, "eth_getBlockByNumber", [resolution.pinned_block, false], signal); if (signal.aborted) return;
      if (checked.value?.hash !== resolution.pinned_hash) throw new Error("Pinned block was reorganized. Resolve again before applying a candidate.");
      const selection = { scanId: directory.scan_id, relativePath: entry.relative_path, expectedFileDigest: entry.file_digest };
      const document = await readDirectoryAbi(selection);
      if (!signal.aborted) onApply({ ...document, directorySelection: selection });
    } catch (cause) { if (!signal.aborted) setError(cause.message); }
    finally { if (!signal.aborted) setBusy(false); }
  };
  return <div className="flex flex-col gap-3">
    <Hint>Resolve EIP-1967 / beacon / minimal-proxy / delegated runtime using this RPC and block. Target address remains unchanged: implementation ABI is only a candidate, never proof of behavior or safety.</Hint>
    <Button disabled={!active || busy || !address.trim()} loading={busy} onClick={run}>Resolve proxy / match runtime</Button>
    {error && <Alert type="error" title={error} showIcon />}
    {resolution && <><div className="flex flex-wrap gap-2">{operations.map(id => <OperationLink key={id} id={id} />)}</div><pre className="max-h-56 overflow-auto whitespace-pre-wrap break-all text-xs"><Mono>{JSON.stringify(resolution, null, 2)}</Mono></pre></>}
    {matches && <>
      <Alert type="info" showIcon title={matches.ambiguous ? "Multiple ABI candidates. Choose explicitly; no automatic selection." : "Runtime similarity is not ABI correctness. Masked matches ignore compiler link / immutable ranges."} />
      <Select aria-label="Runtime ABI candidate" className="w-full" value={choice} placeholder="Choose runtime ABI candidate" options={matches.matches.map((item, index) => ({ value: index, label: `${item.confidence} · masked ${item.masked_bytes} bytes · ${item.source.relative_path}` }))} onChange={setChoice} />
      <Button disabled={choice == null || busy} onClick={apply}>Use candidate ABI (keep target address)</Button>
      {!matches.matches.length && <Hint>No runtime match in the scanned directory.</Hint>}
      {!!matches.warnings?.length && <Alert type="warning" title={matches.warnings.join(" · ")} />}
    </>}
    {!directory && <Hint>Scan an ABI directory above to compare runtime artifacts.</Hint>}
  </div>;
}
