import { Select, Table, message, Button, Tooltip, Card, Space, Typography } from "antd";
import { useState, useEffect, useCallback, useRef } from "react";
import { ReloadOutlined, QuestionCircleOutlined } from "@ant-design/icons";
import { rpcRead } from "../../../../native/client.js";
import { LOG_CATEGORY } from "../../../../config/categories.js";
import { useChainRpc } from "../../../../hooks/useChainRpc.js";
import { useI18n } from "../../../../lib/i18n.jsx";
import { useTaskLog } from "../../../../state/TaskLogContext";
import ChainRpcSelector from "../../../shared/ChainRpcSelector.jsx";

const { Text } = Typography;

const TEXT = {
  zh: {
    providerNotReady: "Provider 未初始化",
    refreshFailedLog: "基础链数据刷新失败",
    getDataFailed: "获取数据失败",
    connected: "已连接 EVM RPC，chainId={chainId}",
    connectedLog: "基础数据模块 RPC 连接成功",
    initFailed: "初始化 provider 失败",
    unknownError: "未知错误",
    title: "基础链数据面板",
    connectRpc: "连接RPC",
    updateInterval: "更新间隔",
    intervalTooltip: "选择数据自动更新的时间间隔",
    intervalPlaceholder: "选择更新间隔",
    countdown: "下次更新倒计时：{countdown}秒",
    manualRefresh: "手动刷新",
    functionColumn: "功能",
    valueColumn: "值",
    unitColumn: "单位",
    seconds5: "5秒",
    seconds10: "10秒",
    seconds30: "30秒",
    minute1: "1分钟",
    stopUpdate: "停止更新",
    txUnit: "笔",
    rows: {
      "1": "链ID",
      "2": "区块号",
      "3": "区块时间戳",
      "4": "区块哈希",
      "5": "区块交易数量",
      "6": "区块gas限制",
      "7": "区块gas价格",
    },
  },
  en: {
    providerNotReady: "Provider is not initialized",
    refreshFailedLog: "Failed to refresh basic chain data",
    getDataFailed: "Failed to get data",
    connected: "Connected to EVM RPC, chainId={chainId}",
    connectedLog: "Basic data RPC connected",
    initFailed: "Failed to initialize provider",
    unknownError: "Unknown error",
    title: "Basic Chain Data",
    connectRpc: "Connect RPC",
    updateInterval: "Update Interval",
    intervalTooltip: "Choose how often data refreshes automatically",
    intervalPlaceholder: "Select refresh interval",
    countdown: "Next refresh in {countdown}s",
    manualRefresh: "Refresh",
    functionColumn: "Metric",
    valueColumn: "Value",
    unitColumn: "Unit",
    seconds5: "5s",
    seconds10: "10s",
    seconds30: "30s",
    minute1: "1 min",
    stopUpdate: "Stop refresh",
    txUnit: "tx",
    rows: {
      "1": "Chain ID",
      "2": "Block Number",
      "3": "Block Timestamp",
      "4": "Block Hash",
      "5": "Block Transaction Count",
      "6": "Block Gas Limit",
      "7": "Block Gas Price",
    },
  },
};

const EMPTY_ROWS = [
  { key: "1", value: "-", unitKey: "" },
  { key: "2", value: "-", unitKey: "" },
  { key: "3", value: "-", unitKey: "" },
  { key: "4", value: "-", unitKey: "" },
  { key: "5", value: "-", unitKey: "txUnit" },
  { key: "6", value: "-", unitKey: "gwei" },
  { key: "7", value: "-", unitKey: "gwei" },
];

export default function EthereumBasicData() {
  const { locale } = useI18n();
  const text = TEXT[locale] ?? TEXT.zh;
  const chain = useChainRpc();
  const { addLog } = useTaskLog();
  const [connected, setConnected] = useState(false);
  const [data, setData] = useState(EMPTY_ROWS);
  const [loading, setLoading] = useState(false);
  const [selectedInterval, setSelectedInterval] = useState(null);
  const [countdown, setCountdown] = useState(0);
  const textRef = useRef(text);

  useEffect(() => {
    textRef.current = text;
  }, [text]);

  const fetchData = useCallback(async () => {
    const currentText = textRef.current;
    if (!connected) {
      message.error(currentText.providerNotReady);
      return;
    }
    setLoading(true);
    try {
      const [blockNumber, block, gasPrice, network] = await Promise.all([
        rpcRead({ endpoint: chain.rpc, method: "eth_blockNumber" }),
        rpcRead({ endpoint: chain.rpc, method: "eth_getBlockByNumber", params: ["latest", true] }),
        rpcRead({ endpoint: chain.rpc, method: "eth_gasPrice" }),
        rpcRead({ endpoint: chain.rpc, method: "eth_chainId" }),
      ]);

      setData([
        { key: "1", value: Number(BigInt(network)).toString(), unitKey: "" },
        { key: "2", value: Number(BigInt(blockNumber)).toString(), unitKey: "" },
        {
          key: "3",
          value: block?.timestamp ? new Date(Number(BigInt(block.timestamp)) * 1000).toLocaleString() : "-",
          unitKey: "",
        },
        { key: "4", value: block?.hash || "-", unitKey: "" },
        {
          key: "5",
          value: block?.transactions?.length?.toString() || "0",
          unitKey: "txUnit",
        },
        {
          key: "6",
          value: block?.gasLimit ? (Number(BigInt(block.gasLimit)) / 1e9).toString() : "0",
          unitKey: "gwei",
        },
        {
          key: "7",
          value: gasPrice ? (Number(BigInt(gasPrice)) / 1e9).toString() : "0",
          unitKey: "gwei",
        },
      ]);
    } catch (error) {
      addLog({
        level: "error",
        category: LOG_CATEGORY.BASIC_CHAIN_DATA,
        message: currentText.refreshFailedLog,
        meta: { chainKey: chain.chainKey, error: error?.message || "unknown" },
      });
      message.error(`${currentText.getDataFailed}: ${error.message}`);
    } finally {
      setLoading(false);
    }
  }, [connected, chain.rpc, chain.chainKey, addLog]);

  const initProvider = useCallback(async (nextChainKey, nextRpc) => {
    const currentText = textRef.current;
    try {
      const chainId = await rpcRead({ endpoint: nextRpc, method: "eth_chainId" });
      setConnected(true);
      message.success(currentText.connected.replace("{chainId}", String(Number(BigInt(chainId)))));
      addLog({
        level: "success",
        category: LOG_CATEGORY.BASIC_CHAIN_DATA,
        message: currentText.connectedLog,
        meta: { chainKey: nextChainKey, chainId },
      });
    } catch (error) {
      setConnected(false);
      message.error(`${currentText.initFailed}: ${error?.message || currentText.unknownError}`);
    }
  }, [addLog]);

  useEffect(() => {
    initProvider(chain.chainKey, chain.rpc);
  }, [chain.chainKey, chain.rpc, initProvider]);

  useEffect(() => {
    let dataTimer;
    let countdownTimer;
    if (selectedInterval) {
      dataTimer = setInterval(fetchData, selectedInterval * 1000);
      countdownTimer = setInterval(() => {
        setCountdown((prev) => (prev <= 1 ? selectedInterval : prev - 1));
      }, 1000);
      fetchData();
    }
    return () => {
      if (dataTimer) clearInterval(dataTimer);
      if (countdownTimer) clearInterval(countdownTimer);
    };
  }, [selectedInterval, fetchData]);

  const handleRpcChange = (value) => {
    chain.onChangeRpc(value);
    setConnected(false);
  };

  return (
    <Card title={text.title}>
      <Space orientation="vertical" style={{ width: "100%" }}>
        <ChainRpcSelector {...chain} onChangeRpc={handleRpcChange} />

        <Space wrap>
          <Button onClick={() => initProvider(chain.chainKey, chain.rpc)}>{text.connectRpc}</Button>
          <span>
            {text.updateInterval}
            <Tooltip title={text.intervalTooltip}>
              <QuestionCircleOutlined style={{ marginLeft: 4, color: "var(--muted-foreground)" }} />
            </Tooltip>
            :
          </span>
          <Select
            style={{ width: 180 }}
            placeholder={text.intervalPlaceholder}
            onChange={(value) => {
              const nextInterval = value === "off" ? null : value;
              setSelectedInterval(nextInterval);
              setCountdown(nextInterval || 0);
            }}
            value={selectedInterval ?? "off"}
            options={[
              { label: text.seconds5, value: 5 },
              { label: text.seconds10, value: 10 },
              { label: text.seconds30, value: 30 },
              { label: text.minute1, value: 60 },
              { label: text.stopUpdate, value: "off" },
            ]}
          />
          {selectedInterval && (
            <Text type="secondary">{text.countdown.replace("{countdown}", countdown)}</Text>
          )}
          <Button type="primary" icon={<ReloadOutlined />} onClick={fetchData} loading={loading}>
            {text.manualRefresh}
          </Button>
        </Space>

        <Table
          dataSource={data}
          columns={[
            {
              title: text.functionColumn,
              dataIndex: "key",
              key: "description",
              width: "38%",
              render: (key) => text.rows[key] || key,
            },
            { title: text.valueColumn, dataIndex: "value", key: "value", width: "42%" },
            {
              title: text.unitColumn,
              dataIndex: "unitKey",
              key: "unit",
              width: "20%",
              render: (unitKey) => (unitKey === "txUnit" ? text.txUnit : unitKey === "gwei" ? "Gwei" : ""),
            },
          ]}
          pagination={false}
          size="small"
          loading={loading}
          rowKey="key"
        />
      </Space>
    </Card>
  );
}
