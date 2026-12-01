import { useEffect, useRef, useState } from "react";
import { Alert, Button, Input, Segmented } from "antd";
import { predictDeploymentAddress } from "../../../native/scratchpad.js";
import { useToolActive } from "../../../state/ToolLifecycleContext.jsx";
import { useI18n } from "../../../lib/i18n.jsx";
import { DataList, Field, FormPanel, FormSection, Mono, TechDetails, ResultPanel, ToolLayout } from "../../kit/workspace.jsx";

export default function DeploymentAddressPanel({ active: requestedActive = true }) {
  const active = useToolActive(requestedActive);
  const { locale } = useI18n(); const zh = locale === "zh";
  const [kind, setKind] = useState("create"), [deployer, setDeployer] = useState(""), [nonce, setNonce] = useState("0");
  const [salt, setSalt] = useState(""), [codeKind, setCodeKind] = useState("bytes"), [code, setCode] = useState("");
  const [result, setResult] = useState(null), [error, setError] = useState(""), [busy, setBusy] = useState(false);
  const view = useRef(null);
  useEffect(() => {
    const controller = new AbortController(); view.current = { controller, pending: false };
    if (!active) controller.abort(); setBusy(false);
    return () => { controller.abort(); view.current?.controller.abort(); };
  }, [active]);
  const edit = (setter, value) => {
    view.current?.controller.abort(); view.current = { controller: new AbortController(), pending: false };
    if (!active) view.current.controller.abort(); setBusy(false); setResult(null); setError(""); setter(value);
  };
  const run = async () => {
    const current = view.current;
    if (!active || !current || current.pending || current.controller.signal.aborted) return;
    current.pending = true; setBusy(true); setResult(null); setError("");
    const request = kind === "create" ? { kind, deployer, nonce } : { kind, deployer, salt, init_code: { kind: codeKind, value: code } };
    try { const next = await predictDeploymentAddress(request, { signal: current.controller.signal }); if (!current.controller.signal.aborted) setResult(next); }
    catch (cause) { if (!current.controller.signal.aborted) setError(cause.message); }
    finally { if (!current.controller.signal.aborted) { current.pending = false; setBusy(false); } }
  };
  const onEnter = event => {
    if (event.key !== "Enter" || event.shiftKey || event.nativeEvent?.isComposing || event.keyCode === 229) return;
    event.preventDefault(); void run();
  };
  return <ToolLayout form={<FormPanel footer={<>
    {error && <Alert type="error" showIcon title={error} />}
    <Button type="primary" block disabled={!active} loading={busy} onClick={run}>{zh ? "预测部署地址" : "Predict deployment address"}</Button>
  </>}><FormSection title="CREATE / CREATE2">
    <Segmented aria-label="Creation scheme" value={kind} options={[{ value: "create", label: "CREATE" }, { value: "create2", label: "CREATE2" }]} onChange={next => edit(setKind, next)} />
    <Field label={zh ? "部署者 / 工厂地址" : "Deployer / factory"}><Input onKeyDown={onEnter} aria-label="Deployer" value={deployer} maxLength={42} placeholder="0x…" onChange={event => edit(setDeployer, event.target.value)} /></Field>
    {kind === "create" ? <Field label="Nonce"><Input onKeyDown={onEnter} aria-label="Deployment nonce" value={nonce} onChange={event => edit(setNonce, event.target.value)} /></Field> : <>
      <Field label="Salt (bytes32)"><Input onKeyDown={onEnter} aria-label="CREATE2 salt" value={salt} maxLength={66} placeholder="0x…" onChange={event => edit(setSalt, event.target.value)} /></Field>
      <Segmented aria-label="Init code source" value={codeKind} options={[{ value: "bytes", label: "Init code" }, { value: "hash", label: "Init code hash" }]} onChange={next => edit(setCodeKind, next)} />
      <Field label={codeKind === "bytes" ? "Init code (hex)" : "Keccak256(init code)"}><Input.TextArea onKeyDown={onEnter} aria-label="Init code or hash" rows={6} value={code} spellCheck={false} maxLength={128 * 1024 + 2} className="!font-mono !text-xs" placeholder="0x…" onChange={event => edit(setCode, event.target.value)} /></Field>
      <TechDetails summary={zh ? "CREATE2 参数说明" : "CREATE2 parameter details"}>{() => <p className="m-0 text-xs text-muted-foreground">{zh ? "Init code 是部署字节码及构造参数，不是运行时代码。使用工厂时，deployer 是实际执行 CREATE2 的工厂地址；salt 须为工厂实际使用的值。" : "Init code contains creation bytecode and constructor arguments, not runtime code. For a factory, use the address executing CREATE2 and the salt actually used by it."}</p>}</TechDetails>
    </>}
  </FormSection></FormPanel>} result={<ResultPanel title={zh ? "预测地址" : "Predicted address"} empty={!result} emptyText={zh ? "填写部署参数后计算。" : "Enter deployment parameters to calculate."}>
    {result && <DataList items={[
      { key: "address", label: result.scheme, wide: true, children: <Mono copyable>{result.address}</Mono> },
      { key: "deployer", label: zh ? "部署者" : "Deployer", wide: true, children: <Mono copyable>{result.deployer}</Mono> },
      result.nonce != null && { key: "nonce", label: "Nonce", children: <Mono>{result.nonce}</Mono> },
      result.salt && { key: "salt", label: "Salt", wide: true, children: <Mono copyable>{result.salt}</Mono> },
      result.init_code_hash && { key: "hash", label: "Init code hash", wide: true, children: <Mono copyable>{result.init_code_hash}</Mono> },
      { key: "formula", label: zh ? "公式" : "Formula", wide: true, children: <Mono>{result.formula}</Mono> },
    ]} />}
  </ResultPanel>} />;
}
