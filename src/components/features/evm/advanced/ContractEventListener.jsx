import React, { useEffect, useMemo, useRef, useState } from "react";
import { ethers } from "ethers";
import { Alert, Button, Card, Form, Input, Space, Table, Tag, message } from "antd";
import { LOG_CATEGORY } from "../../../../config/categories.js";
import { parseAbi } from "../../../../services/evm/abiService.js";
import { rpcRead } from "../../../../native/client.js";
import { useChainRpc } from "../../../../hooks/useChainRpc.js";
import { useTaskLog } from "../../../../state/TaskLogContext";
import { useI18n } from "../../../../lib/i18n.jsx";
import ChainRpcSelector from "../../../shared/ChainRpcSelector.jsx";

const TEXT = {
  zh: {
    title: "合约事件监听",
    infoTitle: "说明",
    infoDescription: "链与 RPC 复用全局配置。停止或卸载时会清理已注册 listener。",
    contractAddress: "合约地址",
    contractAddressPlaceholder: "请输入合约地址 (0x...)",
    abi: "合约 ABI（JSON）",
    abiPlaceholder: "请输入合约 ABI JSON",
    eventColumns: {
      name: "名称",
      inputs: "参数",
    },
    eventEmpty: "暂无可选事件",
    detectedTitle: "捕获事件",
    detectedColumns: {
      time: "时间",
      event: "事件",
      args: "参数",
    },
    detectedEmpty: "暂无捕获事件",
    missingContractOrAbi: "请填写合约地址和 ABI",
    invalidContractAddress: "合约地址无效",
    noEventsSelected: "请至少选择一个事件",
    capturedEventLog: (name) => `捕获事件: ${name}`,
    startedLog: "事件监听已启动",
    failedLog: "事件监听启动失败",
    startedMessage: "开始监听事件",
    failedMessage: "监听失败",
    startButton: "开始监听",
    stopButton: "停止监听",
    listening: "监听中",
    stopped: "未启动",
  },
  en: {
    title: "Contract Event Listener",
    infoTitle: "Info",
    infoDescription:
      "Chain and RPC reuse global settings. Registered listeners are cleaned up when stopped or unmounted.",
    contractAddress: "Contract Address",
    contractAddressPlaceholder: "Enter a contract address (0x...)",
    abi: "Contract ABI (JSON)",
    abiPlaceholder: "Enter contract ABI JSON",
    eventColumns: {
      name: "Name",
      inputs: "Parameters",
    },
    eventEmpty: "No selectable events",
    detectedTitle: "Captured Events",
    detectedColumns: {
      time: "Time",
      event: "Event",
      args: "Parameters",
    },
    detectedEmpty: "No captured events",
    missingContractOrAbi: "Enter the contract address and ABI",
    invalidContractAddress: "Invalid contract address",
    noEventsSelected: "Select at least one event",
    capturedEventLog: (name) => `Captured event: ${name}`,
    startedLog: "Event listener started",
    failedLog: "Failed to start event listener",
    startedMessage: "Started listening for events",
    failedMessage: "Listening failed",
    startButton: "Start Listening",
    stopButton: "Stop Listening",
    listening: "Listening",
    stopped: "Not Started",
  },
};

export default function ContractEventListener() {
  const { locale } = useI18n();
  const text = TEXT[locale] || TEXT.zh;
  const chain = useChainRpc();
  const { addLog } = useTaskLog();
  const [contractAddress, setContractAddress] = useState("");
  const [abi, setAbi] = useState("");
  const [selectedEvents, setSelectedEvents] = useState([]);
  const [detectedEvents, setDetectedEvents] = useState([]);
  const [isListening, setIsListening] = useState(false);
  const contractRef = useRef(null);
  const listenersRef = useRef([]);
  const lastBlockRef = useRef(null);

  const parsedAbi = useMemo(() => {
    if (!abi.trim()) return { abi: [], events: [] };
    try {
      return parseAbi(abi);
    } catch {
      return { abi: [], events: [] };
    }
  }, [abi]);

  const eventRows = parsedAbi.events.map((item, index) => ({
    key: item.signature || `${item.name}-${index}`,
    name: item.name,
    signature: item.signature,
    inputs: item.inputs.map((input) => `${input.type} ${input.name || ""}`.trim()).join(", "),
  }));

  const stopEventListening = () => {
    listenersRef.current.forEach((timer) => clearInterval(timer));
    listenersRef.current = [];
    contractRef.current = null;
    setIsListening(false);
  };

  useEffect(() => stopEventListening, []);

  const startEventListening = async () => {
    stopEventListening();
    if (!contractAddress || !abi) {
      message.error(text.missingContractOrAbi);
      return;
    }
    if (!ethers.isAddress(contractAddress)) {
      message.error(text.invalidContractAddress);
      return;
    }
    if (!selectedEvents.length) {
      message.warning(text.noEventsSelected);
      return;
    }

    try {
      const iface = new ethers.Interface(parsedAbi.abi);
      const selected = selectedEvents.map((rowKey) => {
        const item = eventRows.find((eventRow) => eventRow.key === rowKey);
        return item ? { item, topic: ethers.id(item.signature) } : null;
      }).filter(Boolean);
      lastBlockRef.current = null;
      const poll = async () => {
        const latest = Number(BigInt(await rpcRead({ endpoint: chain.rpc, method: "eth_blockNumber" })));
        const from = lastBlockRef.current === null ? latest : lastBlockRef.current + 1;
        if (from > latest) return;
        const logs = await rpcRead({ endpoint: chain.rpc, method: "eth_getLogs", params: [{ address: contractAddress, fromBlock: `0x${from.toString(16)}`, toBlock: `0x${latest.toString(16)}`, topics: [selected.map((entry) => entry.topic)] }] });
        lastBlockRef.current = latest;
        logs.forEach((log) => {
          const parsed = iface.parseLog(log);
          if (!parsed) return;
          const item = selected.find((entry) => entry.topic === log.topics[0])?.item;
          const eventArgs = parsed.args.map((arg) => typeof arg === "bigint" ? arg.toString() : String(arg));
          const eventInfo = {
            id: `${Date.now()}-${Math.random().toString(16).slice(2)}`,
            name: item?.name || parsed.name,
            args: eventArgs,
            timestamp: new Date().toLocaleString(locale === "zh" ? "zh-CN" : "en-US"),
          };
          setDetectedEvents((prev) => [eventInfo, ...prev].slice(0, 200));
          addLog({
            level: "info",
            category: LOG_CATEGORY.EVENT_LISTENER,
            message: text.capturedEventLog(item?.name || parsed.name),
            meta: { chainKey: chain.chainKey, contractAddress, args: eventArgs },
          });
        });
      };
      await poll();
      listenersRef.current.push(setInterval(() => void poll().catch(() => {}), 3000));

      setIsListening(true);
      addLog({
        level: "success",
        category: LOG_CATEGORY.EVENT_LISTENER,
        message: text.startedLog,
        meta: { chainKey: chain.chainKey, contractAddress, eventCount: selectedEvents.length },
      });
      message.success(text.startedMessage);
    } catch (error) {
      addLog({
        level: "error",
        category: LOG_CATEGORY.EVENT_LISTENER,
        message: text.failedLog,
        meta: { chainKey: chain.chainKey, contractAddress, error: error?.message || "unknown" },
      });
      message.error(error?.message || text.failedMessage);
    }
  };

  return (
    <Card title={text.title}>
      <Space orientation="vertical" size="middle" style={{ width: "100%" }}>
        <Alert
          showIcon
          type="info"
          title={text.infoTitle}
          description={text.infoDescription}
        />
        <ChainRpcSelector {...chain} disabled={isListening} />
        <Form layout="vertical">
          <Form.Item label={text.contractAddress}>
            <Input
              value={contractAddress}
              onChange={(e) => setContractAddress(e.target.value)}
              placeholder={text.contractAddressPlaceholder}
            />
          </Form.Item>
          <Form.Item label={text.abi}>
            <Input.TextArea
              rows={5}
              value={abi}
              onChange={(e) => setAbi(e.target.value)}
              placeholder={text.abiPlaceholder}
            />
          </Form.Item>
        </Form>
        {!!eventRows.length && (
          <Table
            rowKey="key"
            dataSource={eventRows}
            columns={[
              { title: text.eventColumns.name, dataIndex: "name", key: "name", width: 200 },
              { title: text.eventColumns.inputs, dataIndex: "inputs", key: "inputs", ellipsis: true },
            ]}
            rowSelection={{ selectedRowKeys: selectedEvents, onChange: setSelectedEvents }}
            pagination={{ pageSize: 5 }}
            size="small"
            locale={{ emptyText: text.eventEmpty }}
          />
        )}
        <Space wrap>
          <Button type="primary" onClick={startEventListening} disabled={isListening}>
            {text.startButton}
          </Button>
          <Button danger onClick={stopEventListening}>
            {text.stopButton}
          </Button>
          {isListening ? <Tag color="green">{text.listening}</Tag> : <Tag>{text.stopped}</Tag>}
        </Space>
        {!!detectedEvents.length && (
          <Card title={text.detectedTitle} size="small">
            <Table
              rowKey="id"
              size="small"
              dataSource={detectedEvents}
              pagination={{ pageSize: 6 }}
              locale={{ emptyText: text.detectedEmpty }}
              columns={[
                {
                  title: text.detectedColumns.time,
                  dataIndex: "timestamp",
                  key: "timestamp",
                  width: 180,
                },
                {
                  title: text.detectedColumns.event,
                  dataIndex: "name",
                  key: "name",
                  width: 180,
                },
                {
                  title: text.detectedColumns.args,
                  dataIndex: "args",
                  key: "args",
                  render: (args) => (args || []).join(", "),
                },
              ]}
            />
          </Card>
        )}
      </Space>
    </Card>
  );
}
