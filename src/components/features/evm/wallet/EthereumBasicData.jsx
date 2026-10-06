import { useEffect, useRef, useState } from "react";
import { Alert, Button, Card, Space } from "antd";
import { startEvmDiagnostics } from "../../../../native/client.js";
import { useChainRpc } from "../../../../hooks/useChainRpc.js";
import { useI18n } from "../../../../lib/i18n.jsx";
import ChainRpcSelector from "../../../shared/ChainRpcSelector.jsx";
import ReadBatchOperationPanel from "../../../shared/ReadBatchOperationPanel.jsx";

export default function EthereumBasicData() {
  const { locale }=useI18n(); const zh=locale==="zh";
  const chain=useChainRpc();
  const [batch,setBatch]=useState(null); const [busy,setBusy]=useState(false); const [error,setError]=useState("");
  const view=useRef(null);
  useEffect(()=>{const controller=new AbortController();view.current=controller;setBatch(null);setError("");setBusy(false);return()=>controller.abort();},[chain.chainKey,chain.rpc]);
  const start=async()=>{
    const signal=view.current.signal; setBusy(true);setError("");setBatch(null);
    try {const next=await startEvmDiagnostics({endpoint:chain.rpc,expectedNetwork:chain.chainId});if(!signal.aborted)setBatch(next);}
    catch(cause){if(!signal.aborted)setError(cause.message);}
    finally{if(!signal.aborted)setBusy(false);}
  };
  return <Card title={zh?"链数据与 Gas 查询":"Chain data and gas queries"}><Space orientation="vertical" style={{width:"100%"}}>
    <Alert type="info" showIcon title={zh?"固定读取所选网络":"Frozen reads on the selected network"} description={zh?"每项先核验网络，读取最新区块、Gas 价格和优先费建议。各读取独立，不保证同一区块快照；费用建议不等于交易报价。失败保留原因和完成结果，刷新需显式创建新查询。":"Each read verifies the network and queries the latest block, gas price, or suggested priority fee. Reads are independent, not an atomic block snapshot. Fee suggestions are not transaction quotes. Failures and completed results remain inspectable; refresh explicitly starts a new query."} />
    <ChainRpcSelector {...chain} disabled={busy} />
    {error&&<Alert type="error" title={error} />}
    <Button type="primary" loading={busy} onClick={start}>{zh?"创建网络查询":"Start network queries"}</Button>
    {batch&&<ReadBatchOperationPanel key={batch.operation.id} batch={batch} />}
  </Space></Card>;
}
