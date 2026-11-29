import AddressInput from "./AddressInput.jsx";
import { useToolHandoff } from "../../hooks/useToolHandoff.js";
import { useEffect, useRef, useState } from "react";
import { Alert, Button } from "antd";
import { prepareDelegationRevocation, startDelegationInspection, waitForOperation } from "../../native/client.js";
import { useOperationRefresh } from "../../hooks/useOperationRefresh.js";
import { useSensitiveInput } from "../../hooks/useSensitiveInput.js";
import { useSessionIdentity } from "../../hooks/useSessionIdentity.js";
import { useI18n } from "../../lib/i18n.jsx";
import { useToolActive } from "../../state/ToolLifecycleContext.jsx";
import { OperationLink } from "../../state/TaskCenterContext.jsx";
import ChainRpcSelector from "./ChainRpcSelector.jsx";
import SessionIdentityControl from "./SessionIdentityControl.jsx";
import WriteOperationPanel from "./WriteOperationPanel.jsx";
import { DataList, Field, FormPanel, FormSection, Hint, Mono, ResultPanel, StateTag, StatusBanner, ToolLayout } from "../kit/workspace.jsx";

export default function DelegationInspectionPanel({ chain, active: requestedActive = true }) {
  const active = useToolActive(requestedActive);
  const { locale } = useI18n();
  const zh = locale === "zh";
  const [address, setAddress] = useState("");
  const [inspection, setInspection] = useState(null);
  const [revocation, setRevocation] = useState(null);
  const [busy, setBusy] = useState("");
  const [error, setError] = useState("");
  const secret = useSensitiveInput("", active);
  const clearSecret = secret.clear;
  const session = useSessionIdentity(active);
  const view = useRef(null);
  useEffect(() => {
    const controller = new AbortController();
    view.current = { controller, pending: false };
    setBusy("");
    if (!active) controller.abort();
    return () => { controller.abort(); view.current?.controller.abort(); };
  }, [chain.chainKey, chain.rpc, active]);
  useEffect(() => { setInspection(null); setRevocation(null); setError(""); clearSecret(); }, [chain.chainKey, chain.rpc, clearSecret]);
  useOperationRefresh(inspection, active, setInspection, cause => setError(cause.message));
  const observation = inspection?.result?.delegation;
  const delegated = observation?.state.kind === "delegated";
  const stateLabel = { empty: zh ? "无账户代码 / 无委托" : "Empty code / no delegation", delegated: zh ? "EIP-7702 委托" : "EIP-7702 delegation", other_code: zh ? "普通合约代码" : "Other contract code" };
  const invalidate = () => {
    view.current?.controller.abort();
    view.current = { controller: new AbortController(), pending: false };
    setBusy(""); setError(""); setInspection(null); setRevocation(null); clearSecret();
  };
  const run = async (kind, action) => {
    const current = view.current;
    if (!active || !current || current.controller.signal.aborted || current.pending || session.forgetting) return;
    current.pending = true;
    setBusy(kind); setError("");
    const signal = current.controller.signal;
    try { await action(signal); }
    catch (cause) {
      if (!signal.aborted) {
        if (kind === "inspect" && cause.operation) setInspection(cause.operation);
        setError(cause.message || "Native Core request failed");
      }
    } finally { current.pending = false; if (!signal.aborted) setBusy(""); }
  };
  const inspect = (nextAddress = address) => run("inspect", async signal => {
    setInspection(null); setRevocation(null);
    const operation = await startDelegationInspection({ endpoint: chain.rpc, expectedNetwork: chain.chainId, address: nextAddress.trim() });
    if (signal.aborted) return;
    setInspection(operation);
    const result = await waitForOperation(operation, { signal });
    if (!signal.aborted) setInspection(result);
  });
  useToolHandoff("account-delegation", active, payload => {
    invalidate(); setAddress(payload.address);
    if (payload.run) void inspect(payload.address);
  });
  const prepare = () => run("prepare", async signal => {
    if (!delegated) return;
    setRevocation(null);
    const identity = await session.getIdentity(secret.getOnce(), { signal });
    if (signal.aborted) return;
    if (!identity) throw new Error(zh ? "请导入被委托账户的签名私钥" : "Import the delegated account's signing identity");
    if (identity.address.toLowerCase() !== observation.account.toLowerCase()) throw new Error(zh ? "签名地址必须与被委托账户一致" : "The signer must match the delegated account");
    const operation = await prepareDelegationRevocation({ endpoint: chain.rpc, expectedNetwork: chain.chainId,
      account: observation.account, expectedDelegate: observation.state.delegate, identityRef: identity.reference }, { signal });
    if (!signal.aborted) setRevocation(operation);
  });
  return <ToolLayout form={<FormPanel footer={<>
    {error && <Alert type="error" showIcon title={error} />}
    <Button type="primary" block loading={busy === "inspect"} disabled={!!busy || session.forgetting || !address.trim()} onClick={() => inspect()}>{zh ? "查询账户委托" : "Inspect delegation"}</Button>
  </>}>
    <FormSection title={zh ? "网络" : "Network"}><ChainRpcSelector {...chain} disabled={!!busy || session.forgetting} /></FormSection>
    <FormSection title={zh ? "账户委托 / EIP-7702" : "Account delegation / EIP-7702"}>
      <Field label={zh ? "账户地址" : "Account address"} htmlFor="delegation-account"><AddressInput chainId={chain.chainId} id="delegation-account" className="font-mono" value={address} placeholder="0x…" maxLength={80} onChange={event => { invalidate(); setAddress(event.target.value); }} onPressEnter={event => { if (!event.nativeEvent?.isComposing) void inspect(); }} /></Field>
      <Hint>{zh ? "读取固定区块的账户代码，区分空代码、7702 委托与其他合约代码。" : "Reads account code at a fixed block and distinguishes empty code, 7702 delegation, and other contract code."}</Hint>
    </FormSection>
    {delegated && <FormSection title={zh ? "撤销委托" : "Revoke delegation"}>
      <SessionIdentityControl active={active} session={session} secret={secret} disabled={!!busy}
        onChangeIdentity={() => setRevocation(null)} onForget={() => run("forget", async () => { clearSecret(); setRevocation(null); await session.forgetIdentity(); })} />
      <Hint>{zh ? "由该账户自付 Gas。准备计划后还需核对并确认广播；最终状态以回执区块核验为准。" : "The account pays its own gas. Review the prepared plan before broadcasting; the receipt block determines the final delegation state."}</Hint>
      <Button loading={busy === "prepare"} disabled={!!busy || session.forgetting} onClick={prepare}>{zh ? "准备撤销计划" : "Prepare revocation"}</Button>
    </FormSection>}
  </FormPanel>} result={<div className="flex flex-col gap-4">
    <ResultPanel title={zh ? "委托状态" : "Delegation state"} empty={!inspection} emptyText={zh ? "输入地址后查询" : "Enter an address to inspect"}>
      {inspection && !observation && !inspection.error && <StatusBanner title={zh ? "正在查询委托" : "Inspecting delegation"} actions={<OperationLink id={inspection.id} />} />}
      {inspection?.error && <Alert type="error" showIcon title={inspection.error.message} />}
      {observation && <div className="flex flex-col gap-4">
        <div className="flex items-center justify-between gap-2"><StateTag tone={delegated ? "warning" : "info"}>{stateLabel[observation.state.kind]}</StateTag><OperationLink id={inspection.id} /></div>
        <DataList items={[
          { key: "account", label: zh ? "账户" : "Account", wide: true, children: <Mono copyable>{observation.account}</Mono> },
          delegated && { key: "delegate", label: zh ? "委托目标" : "Delegate", wide: true, children: <Mono copyable>{observation.state.delegate}</Mono> },
          observation.state.kind === "other_code" && { key: "size", label: zh ? "代码长度" : "Code length", children: `${observation.state.code_size} bytes` },
          { key: "block", label: zh ? "观察区块" : "Observed block", children: <Mono copyable>{observation.block.number}</Mono> },
          { key: "blockHash", label: zh ? "区块哈希" : "Block hash", wide: true, children: <Mono copyable>{observation.block.hash}</Mono> },
        ]} />
      </div>}
    </ResultPanel>
    {revocation && !secret.value && <ResultPanel title={zh ? "撤销计划与回执" : "Revocation plan and receipt"}>
      <WriteOperationPanel active={active} key={revocation.id} operation={revocation} onChange={next => setRevocation(previous => previous?.id === next.id ? next : previous)} />
    </ResultPanel>}
  </div>} />;
}
