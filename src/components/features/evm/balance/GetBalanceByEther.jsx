import { useEffect, useRef, useState } from "react";
import { Alert, Button, Card, Input, Space } from "antd";
import { useChainRpc } from "../../../../hooks/useChainRpc.js";
import { useI18n } from "../../../../lib/i18n.jsx";
import { startEvmDiagnostics, startAccountInspection, waitForOperation } from "../../../../native/client.js";
import ChainRpcSelector from "../../../shared/ChainRpcSelector.jsx";
import ReadBatchOperationPanel from "../../../shared/ReadBatchOperationPanel.jsx";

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
  return <Card title={zh?"账户余额与交易次数":"Account balance and transaction count"}><Space orientation="vertical" style={{width:"100%"}}>
    <Alert type="info" title={zh?"固定账户查询":"Frozen account queries"} description={zh?"余额与交易次数独立读取，不代表原子快照；完成或停止后的记录可在任务中心查看。":"Balance and transaction count are independent reads, not an atomic snapshot. Completed or stopped records remain available in the task center."}/>
    <ChainRpcSelector {...chain} disabled={busy}/>
    <Button disabled={busy} onClick={()=>query(true)}>{zh?"检测 RPC":"Check RPC"}</Button>
    {probe&&<Alert type={probe.state==="succeeded"?"success":"info"} title={`#${probe.id} ${probe.state} ${probe.observed_chain_id??""}`} />}
    <label htmlFor="account-address">{zh?"目标地址":"Target address"}</label><Input id="account-address" value={address} onChange={(event)=>setAddress(event.target.value)} disabled={busy} placeholder="0x..."/>
    {error&&<Alert type="error" title={error}/>}
    <Button type="primary" loading={busy} onClick={()=>query(false)}>{zh?"查询余额与交易次数":"Query balance and transaction count"}</Button>
    {batch&&<ReadBatchOperationPanel key={batch.operation.id} batch={batch}/>}
  </Space></Card>;
}
