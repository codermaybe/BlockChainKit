import { useEffect, useRef, useState } from "react";
import { Alert, Button } from "antd";
import { startEvmDiagnostics } from "../../../../native/client.js";
import { useChainRpc } from "../../../../hooks/useChainRpc.js";
import { useI18n } from "../../../../lib/i18n.jsx";
import ChainRpcSelector from "../../../shared/ChainRpcSelector.jsx";
import ReadBatchOperationPanel from "../../../shared/ReadBatchOperationPanel.jsx";
import { FormPanel, FormSection, Hint, ResultPanel, ToolLayout } from "../../../kit/workspace.jsx";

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
  return <ToolLayout
    form={<FormPanel footer={<>
      {error&&<Alert type="error" showIcon title={error} />}
      <Button type="primary" block loading={busy} onClick={start}>{zh?"创建网络查询":"Start network queries"}</Button>
    </>}>
      <FormSection title={zh?"网络":"Network"}>
        <ChainRpcSelector {...chain} disabled={busy} />
        <Hint>{zh?"各项读取独立执行，不保证来自同一区块；费用建议不等于交易报价。":"Reads run independently and may come from different blocks. Fee suggestions are not quotes."}</Hint>
      </FormSection>
    </FormPanel>}
    result={<ResultPanel title={zh?"网络数据":"Network data"} empty={!batch} emptyText={zh?"选择网络后创建查询，结果包含最新区块、Gas 价格与优先费建议。":"Pick a network and start a query for the latest block, gas price, and priority fee."}>
      {batch&&<ReadBatchOperationPanel key={batch.operation.id} batch={batch} />}
    </ResultPanel>}
  />;
}
