import { useCallback, useEffect, useRef, useState } from "react";
import { Alert, Button, Input, InputNumber, Select } from "antd";
import { computePowerTool, inspectSignatureComponents, deriveEphemeralAccounts, startVanity, pollVanity, cancelVanity } from "../../../native/powerTools.js";
import { useSensitiveInput } from "../../../hooks/useSensitiveInput.js";
import { useToolActive } from "../../../state/ToolLifecycleContext.jsx";
import { OperationLink } from "../../../state/TaskCenterContext.jsx";
import { Field, FormPanel, FormSection, Hint, Mono, ResultPanel, TechDetails, ToolLayout } from "../../kit/workspace.jsx";

const MODES = [
  ["units", "Custom token decimals"], ["uint256", "Uint256 arithmetic"], ["signed_integer", "Signed integer / two’s complement"],
  ["rlp_encode", "RLP encode"], ["rlp_decode", "RLP decode"], ["signature", "Signature r / s / v"],
  ["hd", "Ephemeral HD accounts"], ["vanity", "Parallel vanity EOA"],
];
export default function PowerTools({ active: requestedActive = true }) {
  const active = useToolActive(requestedActive);
  const [mode, setMode] = useState("units");
  const [input, setInput] = useState(""); const [secondary, setSecondary] = useState("");
  const [decimals, setDecimals] = useState(18); const [bits, setBits] = useState(256);
  const [direction, setDirection] = useState("to_base"); const [operation, setOperation] = useState("add");
  const [workers, setWorkers] = useState(1); const [attempts, setAttempts] = useState("1000000"); const [seconds, setSeconds] = useState(30);
  const [result, setResult] = useState(null); const [error, setError] = useState(""); const [busy, setBusy] = useState(false);
  const secret = useSensitiveInput("", active); const passphrase = useSensitiveInput("", active);
  const { clear: clearSecret } = secret; const { clear: clearPassphrase } = passphrase;
  const generation = useRef(0); const job = useRef(null); const timer = useRef(null);
  const vanityClaim = useRef(null);
  const cancelPending = useCallback(() => {
    generation.current++; clearTimeout(timer.current);
    if (job.current) { void cancelVanity(job.current).catch(() => {}); job.current = null; }
  }, []);
  const reset = useCallback(() => {
    cancelPending();
    setResult(null); setError(""); setBusy(false);
  }, [cancelPending]);
  useEffect(() => {
    if (!active) { reset(); clearSecret(); clearPassphrase(); }
    return cancelPending;
  }, [active, reset, cancelPending, clearSecret, clearPassphrase]);
  const edit = setter => value => { vanityClaim.current = null; reset(); setter(value); };
  const field = (label, value, setter, placeholder) => <Field label={label}><Input aria-label={label} value={value} placeholder={placeholder} className="font-mono" onChange={event => edit(setter)(event.target.value)} /></Field>;
  const run = async () => {
    if (!active || busy) return;
    reset(); const version = generation.current; setBusy(true);
    try {
      let next;
      if (mode === "signature") next = await inspectSignatureComponents({ signature: input, digest: secondary || null });
      else if (mode === "hd") next = await deriveEphemeralAccounts({ mnemonic: secret.getOnce(), passphrase: passphrase.getOnce() });
      else if (mode === "vanity") {
        const draft = JSON.stringify([input, secondary, workers, attempts, seconds]);
        if (vanityClaim.current?.draft !== draft) vanityClaim.current = { draft, requestId: globalThis.crypto.randomUUID() };
        const started = await startVanity({ request_id: vanityClaim.current.requestId, prefix: input, suffix: secondary, workers, max_attempts: attempts, timeout_seconds: seconds });
        vanityClaim.current = null;
        if (generation.current !== version) { void cancelVanity(started.job_id).catch(() => {}); return; }
        job.current = started.job_id;
        setResult({ job_id: started.job_id, status: "running", attempts: "0", elapsed_ms: 0 });
        const poll = async () => {
          try {
            const progress = await pollVanity(started.job_id);
            if (generation.current !== version) return;
            setResult(progress);
            if (progress.status === "running") timer.current = setTimeout(poll, 400);
            else { job.current = null; setBusy(false); }
          } catch (cause) {
            if (generation.current === version) { setError(cause.message); setBusy(false); if (job.current) void cancelVanity(job.current).catch(() => {}); job.current = null; }
          }
        };
        void poll(); return;
      } else {
        const request = mode === "units" ? { kind: mode, input, decimals, direction }
          : mode === "uint256" ? { kind: mode, left: input, right: secondary, operation }
            : mode === "signed_integer" ? { kind: mode, input, bits, direction }
              : { kind: mode, input };
        next = await computePowerTool(request);
      }
      if (generation.current === version) setResult(next);
    } catch (cause) { if (generation.current === version) { setError(cause.message); setBusy(false); } }
    finally { if (generation.current === version && mode !== "vanity") setBusy(false); }
  };
  const changeMode = next => { reset(); secret.clear(); passphrase.clear(); setInput(""); setSecondary(""); setDirection(next === "signed_integer" ? "to_twos_complement" : "to_base"); setMode(next); };
  return <ToolLayout form={<FormPanel footer={<>
    {error && <Alert type="error" showIcon title={error} />}
    <Button type="primary" block disabled={!active || busy} loading={busy} onClick={run}>{mode === "hd" ? "Derive 20 accounts locally" : mode === "vanity" ? "Start bounded search" : "Calculate locally"}</Button>
    {busy && mode === "vanity" && <Button block onClick={reset}>Cancel search</Button>}
  </>}><FormSection title="Advanced local tools">
    <Field label="Local tool"><Select aria-label="Local tool" className="w-full" value={mode} options={MODES.map(([value, label]) => ({ value, label }))} onChange={changeMode} /></Field>
    {mode === "units" && <><Field label="Token decimals"><InputNumber aria-label="Token decimals" min={0} max={255} value={decimals} onChange={edit(setDecimals)} /></Field><Field label="Direction"><Select className="w-full" value={direction} onChange={edit(setDirection)} options={[{ value: "to_base", label: "Display amount → base integer" }, { value: "from_base", label: "Base integer → display amount" }]} /></Field></>}
    {mode === "uint256" && <Field label="Operation"><Select className="w-full" value={operation} onChange={edit(setOperation)} options={["add", "subtract", "multiply", "divide", "modulo", "power"].map(value => ({ value, label: value }))} /></Field>}
    {mode === "signed_integer" && <><Field label="Integer width"><InputNumber aria-label="Integer width" min={8} max={256} step={8} value={bits} onChange={edit(setBits)} /></Field><Field label="Direction"><Select className="w-full" value={direction} onChange={edit(setDirection)} options={[{ value: "to_twos_complement", label: "Signed → two’s complement" }, { value: "from_twos_complement", label: "Two’s complement → signed" }]} /></Field></>}
    {mode === "hd" ? <>
      <Field label="Mnemonic (ephemeral)"><Input.Password aria-label="Mnemonic (ephemeral)" autoComplete="off" value={secret.value} onChange={event => { reset(); secret.setValue(event.target.value); }} /></Field>
      <Field label="BIP-39 passphrase"><Input.Password aria-label="BIP-39 passphrase" autoComplete="off" value={passphrase.value} onChange={event => { reset(); passphrase.setValue(event.target.value); }} /></Field>
      <Hint>Derives address/path only for m/44′/60′/0′/0/0…19. Mnemonic and passphrase are one-use, never persisted, and cleared when hidden. No balance scanning or account import.</Hint>
    </> : <>
      {field(mode === "signature" ? "Signature hex" : mode === "vanity" ? "Address prefix (hex, no 0x)" : mode === "uint256" ? "Left integer" : mode === "rlp_encode" ? "RLP JSON (hex strings / nested arrays)" : "Input", input, setInput, mode === "rlp_encode" ? '["0x01",[]]' : "")}
      {["uint256", "signature", "vanity"].includes(mode) && field(mode === "signature" ? "32-byte digest (optional recovery)" : mode === "vanity" ? "Address suffix (hex, no 0x)" : "Right integer", secondary, setSecondary)}
    </>}
    {mode === "vanity" && <>
      <Field label="Workers (1–8, bounded by CPU)"><InputNumber min={1} max={8} value={workers} onChange={edit(setWorkers)} /></Field>
      {field("Maximum attempts (≤100000000)", attempts, setAttempts)}
      <Field label="Time limit (seconds, ≤120)"><InputNumber min={1} max={120} value={seconds} onChange={edit(setSeconds)} /></Field>
      <Hint>EOA only; case-insensitive hex, prefix + suffix ≤10 characters. Search cancels when hidden. A found private key is displayed only here and never persisted.</Hint>
    </>}
  </FormSection></FormPanel>} result={<ResultPanel title="Local result" empty={!result} emptyText="Run the selected local tool. No RPC request or transaction is sent.">
    {result && <div className="flex flex-col gap-3"><Button size="small" onClick={reset}>Clear result</Button>{result.warning && <Alert type="warning" title={result.warning} showIcon />}{result.error && <Alert type="error" title={result.error} showIcon />}
      {mode === "vanity" && result.job_id && <OperationLink id={result.job_id} />}
      {mode === "vanity" ? <><p className="text-xs">{result.status} · {result.attempts} attempts · {result.elapsed_ms} ms</p>{result.address && <Mono copyable>{result.address}</Mono>}{result.status === "found" && result.private_key && <Field label="Found private key (hidden by default)"><Input.Password aria-label="Found private key" value={result.private_key} readOnly autoComplete="off" /></Field>}<Hint>Store the found key safely before leaving. It is never added to history, diagnostic details, clipboard or shared account state.</Hint></>
        : result.accounts ? <div className="max-h-[60vh] overflow-auto"><table className="w-full text-left text-xs"><thead><tr><th>Derivation path</th><th>Address</th></tr></thead><tbody>{result.accounts.map(account => <tr key={account.path} className="border-t border-border"><td className="p-2"><Mono>{account.path}</Mono></td><td className="break-all p-2"><Mono copyable>{account.address}</Mono></td></tr>)}</tbody></table></div>
          : <><Mono copyable>{result.output ?? [result.r && `r: ${result.r}`, result.s && `s: ${result.s}`, result.v != null && `v: ${result.v}`, result.y_parity != null && `yParity: ${result.y_parity}`, result.recovered_address && `Recovered: ${result.recovered_address}`].filter(Boolean).join("\n")}</Mono><TechDetails summary="Calculation details">{() => <pre className="max-h-64 overflow-auto whitespace-pre-wrap break-all text-xs">{JSON.stringify(result, null, 2)}</pre>}</TechDetails></>}
    </div>}
  </ResultPanel>} />;
}
