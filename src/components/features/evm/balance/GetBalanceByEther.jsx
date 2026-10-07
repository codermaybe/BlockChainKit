import { useEffect, useRef, useState } from "react";
import { Alert, Button, Input } from "antd";
import { useChainRpc } from "../../../../hooks/useChainRpc.js";
import { useI18n } from "../../../../lib/i18n.jsx";
import { startEvmDiagnostics, startAccountInspection, waitForOperation } from "../../../../native/client.js";
import ChainRpcSelector from "../../../shared/ChainRpcSelector.jsx";
import ReadBatchOperationPanel from "../../../shared/ReadBatchOperationPanel.jsx";
import { Field, FormPanel, FormSection, ResultPanel, ToolLayout } from "../../../kit/workspace.jsx";

export default function GetBalanceByEther() {
  const { locale }=useI18n();const zh=locale==="zh"; const chain=useChainRpc();
  const [address,setAddress]=useState("");const [batch,setBatch]=useState(null);const [busy,setBusy]=useState(false);const [error,setError]=useState("");const [probe,setProbe]=useState(null);
  const view=useRef(null);
  useEffect(()=>{const controller=new AbortController();view.current=controller;setBatch(null);setProbe(null);setBusy(false);setError("");return()=>controller.abort();},[chain.chainKey,chain.rpc]);
  const query=async(checkOnly)=>{
    const signal=view.current.signal;setBusy(true);setError("");setProbe(null);if(!checkOnly)setBatch(null);
    try{
      if(checkOnly){const operation=await startAccountInspection({endpoint:chain.rpc,expectedNetwork:chain.chainId,method:"chain_id"});if(signal.aborted)return;setProbe(operation);const result=await waitForOperation(operation,{signal});if(!signal.aborted)setProbe(result);}
      else{const next=await startEvmDiagnostics({endpoint:chain.rpc,expectedNetwork:chain.chainId,address});if(!signal.aborted)setBatch(next);}
    }catch(cause){if(!signal.aborted){setError(cause.message);if(checkOnly&&cause.operation)setProbe(cause.operation);}}
    finally{if(!signal.aborted)setBusy(false);}
  };
  const probeOk=probe?.state==="succeeded";
  return <ToolLayout
    form={<FormPanel footer={<>
      {error&&<Alert type="error" showIcon title={error}/>}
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
          <Input id="account-address" value={address} onChange={(event)=>setAddress(event.target.value)} onPressEnter={()=>!busy&&query(false)} disabled={busy} placeholder="0x..." className="font-mono"/>
        </Field>
      </FormSection>
    </FormPanel>}
    result={<ResultPanel title={zh?"查询结果":"Result"} empty={!batch} emptyText={zh?"余额与交易次数分别读取，不代表同一区块的快照。完成的记录可在任务中心查看。":"Balance and transaction count are read separately, not as one block snapshot. Records stay in the task center."}>
      {batch&&<ReadBatchOperationPanel key={batch.operation.id} batch={batch}/>}
    </ResultPanel>}
  />;
}
