import { useEffect, useRef, useState } from "react";
import { Alert, Button, Card, Form, Input, InputNumber, Space, Table } from "antd";
import { useAbiDescription } from "../../../../hooks/useAbiDescription.js";
import { startEvmObservation } from "../../../../native/client.js";
import { useChainRpc } from "../../../../hooks/useChainRpc.js";
import { useI18n } from "../../../../lib/i18n.jsx";
import ChainRpcSelector from "../../../shared/ChainRpcSelector.jsx";
import ObservationOperationPanel from "../../../shared/ObservationOperationPanel.jsx";

export default function ContractEventListener() {
  const { locale } = useI18n();
  const zh = locale === "zh";
  const chain = useChainRpc();
  const [address, setAddress] = useState("");
  const [abi, setAbi] = useState("");
  const [events, setEvents] = useState([]);
  const [fromBlock, setFromBlock] = useState("");
  const [maxPolls, setMaxPolls] = useState(100);
  const [pollIntervalMs, setPollIntervalMs] = useState(3000);
  const [observation, setObservation] = useState(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const view = useRef(null);
  useEffect(() => {
    const controller=new AbortController();view.current=controller;
    return () => controller.abort();
  }, [chain.chainKey, chain.rpc]);
  useEffect(() => {setBusy(false);setError("");setObservation(null);}, [chain.chainKey, chain.rpc]);
  const { description, error: abiError, loading: abiLoading } = useAbiDescription(abi);
  const rows = description.events.map((event) => ({ key: event.signature, name: event.anonymous ? `${event.name} (${zh ? "匿名事件不支持" : "anonymous events unsupported"})` : event.name, anonymous: event.anonymous, inputs: event.inputs.map((p) => `${p.type} ${p.name || ""}`).join(", ") }));
  const start = async () => {
    const signal=view.current.signal;
    setBusy(true); setError("");
    try {
      const next=await startEvmObservation({endpoint:chain.rpc,expectedNetwork:chain.chainId,address,abi,events,fromBlock,pollIntervalMs,maxPolls});
      if (!signal.aborted) setObservation(next);
    } catch (cause) { if (!signal.aborted) setError(cause.message); }
    finally { if (!signal.aborted) setBusy(false); }
  };
  return <Card title={zh ? "合约事件观察" : "Contract event observation"}>
    <Space orientation="vertical" size="middle" style={{width:"100%"}}>
      <Alert type="info" showIcon title={zh ? "观察范围与预算" : "Observation range and budget"} description={zh ? "每轮最多读取 64 个区块，最多保留 200 条事件；达到预算后结束。空起始区块从首次读取的最新区块开始。修改表单只影响新任务，历史观察可从任务中心恢复。" : "Reads up to 64 blocks per poll and retains up to 200 events. Ends at the budget. An empty start block anchors at the first observed tip. Form edits apply to new tasks; saved observations are available in the task center."} />
      <ChainRpcSelector {...chain} disabled={busy} />
      <Form layout="vertical">
        <Form.Item htmlFor="observation-address" label={zh ? "合约地址" : "Contract address"}><Input id="observation-address" value={address} onChange={(e) => setAddress(e.target.value)} /></Form.Item>
        <Form.Item htmlFor="observation-abi" label={zh ? "合约 ABI（JSON）" : "Contract ABI (JSON)"}><Input.TextArea id="observation-abi" rows={5} value={abi} onChange={(e) => { setAbi(e.target.value); setEvents([]); }} /></Form.Item>
        <Form.Item htmlFor="observation-block" label={zh ? "起始区块（十进制，可留空）" : "Start block (decimal, optional)"}><Input id="observation-block" value={fromBlock} onChange={(e) => setFromBlock(e.target.value)} /></Form.Item>
        <Space wrap>
          <Form.Item htmlFor="observation-polls" label={zh ? "轮询次数上限" : "Maximum polls"}><InputNumber id="observation-polls" min={1} max={1000} value={maxPolls} onChange={setMaxPolls} /></Form.Item>
          <Form.Item htmlFor="observation-interval" label={zh ? "轮询间隔（毫秒）" : "Poll interval (ms)"}><InputNumber id="observation-interval" min={1000} max={30000} value={pollIntervalMs} onChange={setPollIntervalMs} /></Form.Item>
        </Space>
      </Form>
      <Table rowKey="key" size="small" loading={abiLoading} dataSource={rows} columns={[{title:zh ? "事件" : "Event",dataIndex:"name"},{title:zh ? "参数" : "Parameters",dataIndex:"inputs"}]} rowSelection={{selectedRowKeys:events,onChange:setEvents,getCheckboxProps:(row) => ({disabled:row.anonymous})}} pagination={{pageSize:5}} />
      {abiError && <Alert type="error" title={abiError} />}
      {error && <Alert type="error" title={error} />}
      <Button type="primary" loading={busy} disabled={abiLoading || !!abiError || !events.length} onClick={start}>{zh ? "创建观察任务" : "Create observation"}</Button>
      {observation && <ObservationOperationPanel key={observation.operation.id} observation={observation} onContinuation={setObservation} />}
    </Space>
  </Card>;
}
