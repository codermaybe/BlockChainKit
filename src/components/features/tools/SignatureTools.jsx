import { useEffect, useRef, useState } from "react";
import { Alert, Button, Input, Segmented } from "antd";
import { inspectSignatureMessage, recoverMessageSigner, prepareMessageSignature, executeMessageSignature } from "../../../native/signatures.js";
import { cancelOperation, getOperation } from "../../../native/client.js";
import { operationStateLabel, operationStateTone } from "../../../utils/presentation.js";
import { OperationLink } from "../../../state/TaskCenterContext.jsx";
import { useSensitiveInput } from "../../../hooks/useSensitiveInput.js";
import { useSessionIdentity } from "../../../hooks/useSessionIdentity.js";
import { useToolActive } from "../../../state/ToolLifecycleContext.jsx";
import { useI18n } from "../../../lib/i18n.jsx";
import { Field, FormPanel, FormSection, Hint, Mono, ResultPanel, StateTag, StatusBanner, TechDetails, ToolLayout } from "../../kit/workspace.jsx";
import SessionIdentityControl from "../../shared/SessionIdentityControl.jsx";
import SignatureResult, { SignaturePreviewDetails } from "../../shared/SignatureResult.jsx";

const TEXT = {
  zh: { recover: "恢复 / 验签", sign: "签名", message: "消息", json: "完整 Typed Data JSON", signature: "签名 Hex", expected: "预期地址（可选）", inspect: "检查摘要", recoverAction: "恢复签名地址", prepare: "准备签名计划", confirm: "确认签名", refresh: "核对任务结果", empty: "输入完整消息以检查摘要、恢复地址或准备签名。", review: "签名预览", identity: "签名身份", missing: "请导入会话签名身份", risk: "签名可用于资产授权或合约执行；核对消息、签名域与发送身份后再确认。", expired: "确认已失效，请重新准备签名计划。", sender: "签名地址", record: "任务", numeric: "大整数请使用带引号的十进制字符串。要求标准域字段顺序；暂不支持递归类型。", failed: "本地签名处理失败" },
  en: { recover: "Recover / verify", sign: "Sign", message: "Message", json: "Complete typed data JSON", signature: "Signature hex", expected: "Expected address (optional)", inspect: "Inspect digest", recoverAction: "Recover signer", prepare: "Prepare signature plan", confirm: "Confirm signature", refresh: "Check operation result", empty: "Enter the complete message to inspect, recover a signer or prepare a signature.", review: "Signature review", identity: "Signing identity", missing: "Import a session signing identity", risk: "A signature can authorize asset transfers or contract actions. Review the message, domain and signing identity before confirming.", expired: "Confirmation expired. Prepare a new signature plan.", sender: "Signing address", record: "Operation", numeric: "Quote large integers as decimal strings. Domain fields must use standard order; recursive types are unsupported.", failed: "Local signature request failed" },
};
const TEMPLATE = '{\n  "types": {\n    "EIP712Domain": [{"name":"name","type":"string"},{"name":"chainId","type":"uint256"},{"name":"verifyingContract","type":"address"}],\n    "Message": [{"name":"contents","type":"string"}]\n  },\n  "primaryType": "Message",\n  "domain": {"name":"Example","chainId":"1","verifyingContract":"0x0000000000000000000000000000000000000000"},\n  "message": {"contents":"Hello"}\n}';

export default function SignatureTools({ active: requestedActive = true }) {
  const active = useToolActive(requestedActive);
  const { locale } = useI18n(); const text = TEXT[locale] || TEXT.en;
  const [mode, setMode] = useState("recover"); const [scheme, setScheme] = useState("personal");
  const [encoding, setEncoding] = useState("utf8"); const [message, setMessage] = useState("");
  const [json, setJson] = useState(TEMPLATE); const [signature, setSignature] = useState(""); const [expected, setExpected] = useState("");
  const [authorizationChain, setAuthorizationChain] = useState("1"); const [delegate, setDelegate] = useState(""); const [authorizationNonce, setAuthorizationNonce] = useState("0");
  const [preview, setPreview] = useState(null); const [result, setResult] = useState(null); const [operation, setOperation] = useState(null);
  const [valid, setValid] = useState(false); const [busy, setBusy] = useState(false); const [error, setError] = useState("");
  const secret = useSensitiveInput("", active); const session = useSessionIdentity(active);
  const view = useRef(null); const pending = useRef(false); const claim = useRef(null); const current = useRef(null); current.current = operation;
  const intent = scheme === "personal" ? { kind: "personal", encoding, message } : scheme === "authorization" ? { kind: "authorization", chain_id: authorizationChain, address: delegate, nonce: authorizationNonce } : { kind: "typed_data", json };
  useEffect(() => {
    const controller = new AbortController(); view.current = controller; pending.current = false; setBusy(false); setValid(false);
    if (!active) { controller.abort(); claim.current = null; }
    else if (current.current) {
      getOperation(current.current.id).then(record => { if (!controller.signal.aborted && record) setOperation(record); }).catch(cause => { if (!controller.signal.aborted) setError(cause.message); });
    }
    return () => { controller.abort(); view.current?.abort(); };
  }, [active]);
  const invalidate = () => {
    view.current?.abort(); view.current = new AbortController(); if (!active) view.current.abort();
    pending.current = false; claim.current = null; setBusy(false); setValid(false); setOperation(null); setPreview(null); setResult(null); setError("");
  };
  const edit = (setter) => value => { invalidate(); setter(value); };
  const run = async action => {
    const signal = view.current?.signal;
    if (!active || !signal || signal.aborted || pending.current || session.forgetting) return;
    pending.current = true; setBusy(true); setError("");
    try { await action(signal); }
    catch (cause) { if (!signal.aborted) setError(cause.message || text.failed); }
    finally { if (!signal.aborted) { pending.current = false; setBusy(false); } }
  };
  const inspect = () => run(async signal => {
    const next = await inspectSignatureMessage(intent, { signal }); if (!signal.aborted) { setPreview(next); setResult(null); }
  });
  const recover = () => run(async signal => {
    const next = await recoverMessageSigner({ intent, signature, expected_address: expected || null }, { signal });
    if (!signal.aborted) { setPreview(null); setResult(next); }
  });
  const prepare = () => run(async signal => {
    setValid(false); setOperation(null); setResult(null);
    const identity = await session.getIdentity(secret.getOnce(), { signal });
    if (signal.aborted) return; if (!identity) throw new Error(text.missing);
    const draft = JSON.stringify([intent, identity.reference]);
    if (claim.current?.draft !== draft) claim.current = { draft, requestId: globalThis.crypto.randomUUID() };
    const next = await prepareMessageSignature({ intent, identityRef: identity.reference, requestId: claim.current.requestId }, { signal });
    if (!signal.aborted) { claim.current = null; setOperation(next); setPreview(null); setValid(next.state === "prepared"); }
  });
  const confirm = () => run(async signal => {
    if (!valid || operation?.state !== "prepared") return;
    setValid(false);
    const next = await executeMessageSignature(operation, { signal }); if (!signal.aborted) setOperation(next);
  });
  const refresh = () => run(async signal => { const next = await getOperation(operation.id); if (!signal.aborted && next) setOperation(next); });
  const cancel = () => run(async signal => {
    setValid(false);
    await cancelOperation(operation.id);
    const next = await getOperation(operation.id);
    if (!signal.aborted && next) setOperation(next);
  });
  const signing = mode === "sign";
  return <ToolLayout
    form={<FormPanel footer={<>
      {error && <Alert type="error" showIcon title={error} />}
      <div className="flex flex-wrap gap-2"><Button disabled={busy || !active} onClick={inspect}>{text.inspect}</Button>
        <Button type="primary" loading={busy} disabled={session.forgetting || !active} onClick={signing ? prepare : recover}>{signing ? text.prepare : text.recoverAction}</Button></div>
    </>}>
      <FormSection><Segmented aria-label="Signature action" value={mode} options={[{ value: "recover", label: text.recover }, { value: "sign", label: text.sign }]} onChange={value => { secret.clear(); edit(setMode)(value); }} disabled={busy} />
        <Segmented aria-label="Signature standard" value={scheme} options={[{ value: "personal", label: "EIP-191" }, { value: "typed_data", label: "EIP-712" }, { value: "authorization", label: "EIP-7702 offline" }]} onChange={edit(setScheme)} disabled={busy} /></FormSection>
      {signing && <FormSection title={text.identity}><SessionIdentityControl active={active} session={session} secret={secret} disabled={busy} onChangeIdentity={invalidate}
        onForget={async () => { invalidate(); secret.clear(); await session.forgetIdentity(); }} /></FormSection>}
      <FormSection>
        {scheme === "personal" ? <>
          <Segmented aria-label="Message encoding" value={encoding} options={[{ value: "utf8", label: "UTF-8" }, { value: "hex", label: "0x Hex" }]} onChange={edit(setEncoding)} disabled={busy} />
          <Field label={text.message}><Input.TextArea aria-label={text.message} value={message} disabled={busy} onChange={event => edit(setMessage)(event.target.value)} autoSize={{ minRows: 5, maxRows: 14 }} /></Field>
        </> : scheme === "authorization" ? <>
          <Field label="Authorization chain ID"><Input aria-label="Authorization chain ID" value={authorizationChain} disabled={busy} onChange={event => edit(setAuthorizationChain)(event.target.value)} /></Field>
          <Field label="Delegate address"><Input aria-label="Delegate address" className="font-mono" value={delegate} disabled={busy} onChange={event => edit(setDelegate)(event.target.value)} /></Field>
          <Field label="Authority nonce"><Input aria-label="Authority nonce" value={authorizationNonce} disabled={busy} onChange={event => edit(setAuthorizationNonce)(event.target.value)} /></Field>
          <Alert type="warning" showIcon title="Offline authorization only. Delegation permits account execution; verify delegate, nonce and chain. Chain ID 0 permits replay on every chain. Nothing is broadcast." />
        </> : <><Field label={text.json}><Input.TextArea aria-label={text.json} value={json} disabled={busy} onChange={event => edit(setJson)(event.target.value)} autoSize={{ minRows: 10, maxRows: 20 }} /></Field><TechDetails summary={locale === "zh" ? "Typed Data 格式" : "Typed data format"}>{() => <p className="m-0 text-xs text-muted-foreground">{text.numeric}</p>}</TechDetails></>}
        {!signing && <><Field label={text.signature}><Input.TextArea aria-label={text.signature} value={signature} disabled={busy} onChange={event => edit(setSignature)(event.target.value)} autoSize={{ minRows: 2, maxRows: 4 }} /></Field>
          <Field label={text.expected}><Input aria-label={text.expected} value={expected} disabled={busy} onChange={event => edit(setExpected)(event.target.value)} /></Field></>}
      </FormSection>
    </FormPanel>}
    result={<ResultPanel title={text.review} empty={!preview && !result && !operation} emptyText={text.empty}>
      {preview && <SignaturePreviewDetails preview={preview} />}
      {result && <SignatureResult result={result} />}
      {operation && <div className="flex min-w-0 flex-col gap-3">
        {operation.state === "succeeded" ? <SignatureResult operation={operation} /> : <>
          <div className="text-xs">{text.sender}: <Mono copyable>{operation.plan_snapshot.sender}</Mono></div>
          <SignaturePreviewDetails preview={operation.plan_snapshot.preview} confirming={operation.state === "prepared" && valid} />
        </>}
        <StatusBanner tone={operationStateTone(operation.state)}
          title={<span className="inline-flex items-center gap-2"><StateTag tone={operationStateTone(operation.state)}>{operationStateLabel(operation.state, locale)}</StateTag><OperationLink id={operation.id} /></span>}
          meta={<>
            {operation.error?.message && <span className="text-destructive">{operation.error.message}</span>}
            {operation.state === "prepared" && (valid ? <Hint tone="warning">{text.risk}</Hint> : text.expired)}
          </>}
          actions={operation.state !== "succeeded" && <>
            {operation.state === "prepared" && valid && <Button danger type="primary" disabled={!active} loading={busy} onClick={confirm}>{text.confirm}</Button>}
            {!valid && <Button disabled={busy || !active} onClick={refresh}>{text.refresh}</Button>}
            {operation.state === "prepared" && <Button disabled={busy || !active} onClick={cancel}>{locale === "zh" ? "取消签名计划" : "Cancel signature plan"}</Button>}
          </>} />
      </div>}
    </ResultPanel>}
  />;
}
