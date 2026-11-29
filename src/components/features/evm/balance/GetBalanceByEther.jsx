import AddressInput from "../../../shared/AddressInput.jsx";
import { useToolHandoff } from "../../../../hooks/useToolHandoff.js";
import { useToolActive } from "../../../../state/ToolLifecycleContext.jsx";
import { useOperationRefresh } from "../../../../hooks/useOperationRefresh.js";
import { useEffect, useEffectEvent, useRef, useState } from "react";
import { Alert, Button } from "antd";
import { useChainRpc } from "../../../../hooks/useChainRpc.js";
import { useI18n } from "../../../../lib/i18n.jsx";
import { startEvmDiagnostics, startAccountInspection, waitForOperation } from "../../../../native/client.js";
import ChainRpcSelector from "../../../shared/ChainRpcSelector.jsx";
import ReadBatchOperationPanel from "../../../shared/ReadBatchOperationPanel.jsx";
import { Field, FormPanel, FormSection, ResultPanel, ToolLayout } from "../../../kit/workspace.jsx";

export default function GetBalanceByEther({ active: requestedActive = true }) {
  const active = useToolActive(requestedActive);
  const { locale }=useI18n();const zh=locale==="zh"; const chain=useChainRpc();
  const [address,setAddress]=useState("");const [batch,setBatch]=useState(null);const [queryBusy,setQueryBusy]=useState(false);const [error,setError]=useState("");const [probe,setProbe]=useState(null);
  const [probeBusy,setProbeBusy]=useState(false);const [probeError,setProbeError]=useState("");
  const busy=queryBusy||probeBusy;
  const view=useRef(null);
  const rpcView=useRef(null);
  useEffect(() => {
    const controller = new AbortController(); view.current = { controller, signal: controller.signal, pending: false }; setQueryBusy(false);
    if (!active) controller.abort();
    return () => { controller.abort(); view.current?.controller.abort(); };
  }, [chain.chainKey, chain.rpc, address, active]);
  useEffect(() => { setBatch(null); setError(""); }, [chain.chainKey, chain.rpc, address]);
  useEffect(() => {
    const controller = new AbortController(); rpcView.current = { signal: controller.signal, pending: false }; setProbeBusy(false);
    if (!active) controller.abort();
    return () => controller.abort();
  }, [chain.chainKey, chain.rpc, active]);
  useEffect(() => { setProbe(null); setProbeError(""); }, [chain.chainKey, chain.rpc]);
  useOperationRefresh(probe, active, setProbe, cause => setProbeError(cause.message));
  const query=async(checkOnly)=>{
    const current=checkOnly?rpcView.current:view.current;
    if(!active||!current||current.signal.aborted||view.current?.pending||rpcView.current?.pending)return;
    const {signal}=current;
    const setPending=checkOnly?setProbeBusy:setQueryBusy;
    const setQueryError=checkOnly?setProbeError:setError;
    current.pending=true;setPending(true);setQueryError("");if(checkOnly)setProbe(null);else setBatch(null);
    try{
      if(checkOnly){const operation=await startAccountInspection({endpoint:chain.rpc,expectedNetwork:chain.chainId,method:"chain_id"});if(signal.aborted)return;setProbe(operation);const result=await waitForOperation(operation,{signal});if(!signal.aborted)setProbe(result);}
      else{const next=await startEvmDiagnostics({endpoint:chain.rpc,expectedNetwork:chain.chainId,address});if(!signal.aborted)setBatch(next);}
    }catch(cause){if(!signal.aborted){setQueryError(cause.message);if(checkOnly&&cause.operation)setProbe(cause.operation);}}
    finally{current.pending=false;if(!signal.aborted)setPending(false);}
  };
  const requestedRead = useRef(null);
  const [readVersion, setReadVersion] = useState(0);
  useToolHandoff("account-balance", active, payload => { requestedRead.current = payload.run ? payload.address : null; setAddress(payload.address); setReadVersion(value => value + 1); });
  const queryEvent = useEffectEvent(() => query(false));
  useEffect(() => {
    if (active && requestedRead.current === address) {
      requestedRead.current = null; view.current?.controller.abort();
      const controller = new AbortController(); view.current = { controller, signal: controller.signal, pending: false };
      void queryEvent();
    }
  }, [active, address, readVersion]);
  const probeOk=probe?.state==="succeeded";
  return <ToolLayout
    form={<FormPanel footer={<>
      {error&&<Alert type="error" showIcon title={error}/>}
      {probeError&&<Alert type="error" showIcon title={probeError}/>}
      <div className="flex gap-2">
        <Button disabled={busy} onClick={()=>query(true)}>{zh?"检测 RPC":"Check RPC"}</Button>
        <Button type="primary" className="flex-1" loading={busy} onClick={()=>query(false)}>{zh?"查询余额与交易次数":"Query balance and transaction count"}</Button>
      </div>
      {probe&&<p className={`m-0 text-xs ${probeOk?"text-success":"text-muted-foreground"}`}>
        {zh?"RPC 检测":"RPC check"} #{probe.id} · {probe.state}{probe.observed_chain_id!=null?` · chainId ${probe.observed_chain_id}`:""}
      </p>}
    </>}>
      <FormSection title={zh?"网络":"Network"}>
        <ChainRpcSelector {...chain} disabled={busy}/>
      </FormSection>
      <FormSection title={zh?"账户":"Account"}>
        <Field label={zh?"目标地址":"Target address"} htmlFor="account-address">
          <AddressInput chainId={chain.chainId} id="account-address" value={address} onChange={(event)=>setAddress(event.target.value)} onPressEnter={()=>!busy&&query(false)} disabled={busy} placeholder="0x..." className="font-mono"/>
        </Field>
      </FormSection>
    </FormPanel>}
    result={<ResultPanel title={zh?"查询结果":"Result"} empty={!batch} emptyText={zh?"暂无查询结果":"No results yet"}>
      {batch&&<ReadBatchOperationPanel active={active} key={batch.operation.id} batch={batch}/>}
    </ResultPanel>}
  />;
}
