import { useCallback, useEffect, useMemo, useState } from "react";
import { Button, Card, Select, Space, Switch, Table, Tag, Typography, message } from "antd";
import { ReloadOutlined } from "@ant-design/icons";
import { EVM_CHAIN_REGISTRY } from "../../../config/chainRegistry";
import { rpcRead } from "../../../native/client.js";
import { LOG_CATEGORY } from "../../../config/categories.js";
import { useAppSettings } from "../../../state/AppSettingsContext";
import { useTaskLog } from "../../../state/TaskLogContext";
import { useI18n } from "../../../lib/i18n.jsx";

const { Text } = Typography;

const TEXT = {
  zh: {
    title: "多链 Gas 面板",
    refresh: "刷新",
    autoRefresh: "自动刷新",
    interval: "间隔",
    seconds: (value) => `${value} 秒`,
    chain: "链",
    chainId: "ChainId",
    blockNumber: "区块号",
    status: "状态",
    normal: "正常",
    rpcUnavailable: "RPC不可用",
    queryFailed: "Gas 数据查询失败",
    logStart: "开始刷新多链 Gas 数据",
    logSuccess: "多链 Gas 数据刷新完成",
    logError: "多链 Gas 刷新失败",
  },
  en: {
    title: "Multi-chain Gas Board",
    refresh: "Refresh",
    autoRefresh: "Auto refresh",
    interval: "Interval",
    seconds: (value) => `${value} sec`,
    chain: "Chain",
    chainId: "Chain ID",
    blockNumber: "Block number",
    status: "Status",
    normal: "Normal",
    rpcUnavailable: "RPC unavailable",
    queryFailed: "Gas data query failed",
    logStart: "Started refreshing multi-chain gas data",
    logSuccess: "Multi-chain gas data refresh completed",
    logError: "Multi-chain gas refresh failed",
  },
};

function toGwei(value) {
  if (!value) return "-";
  return (Number(BigInt(value)) / 1e9).toFixed(3);
}

export default function MultiChainGasBoard() {
  const { locale } = useI18n();
  const text = TEXT[locale] ?? TEXT.zh;
  const settings = useAppSettings();
  const { addLog } = useTaskLog();
  const [loading, setLoading] = useState(false);
  const [rows, setRows] = useState([]);
  const [autoRefresh, setAutoRefresh] = useState(false);
  const [intervalSec, setIntervalSec] = useState(15);

  const chainKeys = useMemo(
    () => EVM_CHAIN_REGISTRY.map((chain) => chain.key),
    []
  );

  const loadData = useCallback(async () => {
    setLoading(true);
    addLog({
      level: "info",
      category: LOG_CATEGORY.GAS_BOARD,
      message: text.logStart,
      meta: { chainCount: chainKeys.length },
    });
    try {
      const tasks = chainKeys.map(async (chainKey) => {
        const overrideRpc = settings.getEvmRpcOverride(chainKey);
        const chain = EVM_CHAIN_REGISTRY.find((item) => item.key === chainKey);
        const rpcUrl = overrideRpc || chain.defaultRpc;
        try {
          const [network, blockNumber, gasPrice, priorityFee] = await Promise.all([
            rpcRead({ endpoint: rpcUrl, method: "eth_chainId" }),
            rpcRead({ endpoint: rpcUrl, method: "eth_blockNumber" }),
            rpcRead({ endpoint: rpcUrl, method: "eth_gasPrice" }),
            rpcRead({ endpoint: rpcUrl, method: "eth_maxPriorityFeePerGas" }).catch(() => null),
          ]);

          return {
            key: chain.key,
            chain: chain.name,
            chainId: Number(BigInt(network)),
            blockNumber: Number(BigInt(blockNumber)),
            gasPrice: toGwei(gasPrice),
            maxFee: toGwei(gasPrice),
            priorityFee: toGwei(priorityFee),
            rpcUrl,
            status: "ok",
          };
        } catch (error) {
          return {
            key: chain.key,
            chain: chain.name,
            chainId: chain.chainId,
            blockNumber: "-",
            gasPrice: "-",
            maxFee: "-",
            priorityFee: "-",
            rpcUrl,
            status: error?.message || text.rpcUnavailable,
          };
        }
      });

      const data = await Promise.all(tasks);
      setRows(data);
      const failedCount = data.filter((item) => item.status !== "ok").length;
      addLog({
        level: failedCount > 0 ? "warning" : "success",
        category: LOG_CATEGORY.GAS_BOARD,
        message: text.logSuccess,
        meta: { failedCount, total: data.length },
      });
    } catch (error) {
      addLog({
        level: "error",
        category: LOG_CATEGORY.GAS_BOARD,
        message: text.logError,
        meta: { error: error?.message || "unknown" },
      });
      message.error(error?.message || text.queryFailed);
    } finally {
      setLoading(false);
    }
  }, [addLog, chainKeys, settings, text]);

  useEffect(() => {
    loadData();
  }, [loadData]);

  useEffect(() => {
    if (!autoRefresh) return undefined;
    const timer = setInterval(loadData, intervalSec * 1000);
    return () => clearInterval(timer);
  }, [autoRefresh, intervalSec, loadData]);

  return (
    <Card title={text.title}>
      <Space orientation="vertical" size="middle" style={{ width: "100%" }}>
        <Space wrap>
          <Button icon={<ReloadOutlined />} onClick={loadData} loading={loading}>
            {text.refresh}
          </Button>
          <Space>
            <Text>{text.autoRefresh}</Text>
            <Switch checked={autoRefresh} onChange={setAutoRefresh} />
          </Space>
          <Space>
            <Text>{text.interval}</Text>
            <Select
              style={{ width: 130 }}
              value={intervalSec}
              onChange={setIntervalSec}
              options={[
                { label: text.seconds(10), value: 10 },
                { label: text.seconds(15), value: 15 },
                { label: text.seconds(30), value: 30 },
                { label: text.seconds(60), value: 60 },
              ]}
            />
          </Space>
        </Space>

        <Table
          rowKey="key"
          dataSource={rows}
          loading={loading}
          pagination={false}
          scroll={{ x: "max-content" }}
          columns={[
            { title: text.chain, dataIndex: "chain", key: "chain", width: 140 },
            { title: text.chainId, dataIndex: "chainId", key: "chainId", width: 100 },
            { title: text.blockNumber, dataIndex: "blockNumber", key: "blockNumber", width: 140 },
            { title: "GasPrice (Gwei)", dataIndex: "gasPrice", key: "gasPrice", width: 150 },
            { title: "MaxFee (Gwei)", dataIndex: "maxFee", key: "maxFee", width: 150 },
            {
              title: "PriorityFee (Gwei)",
              dataIndex: "priorityFee",
              key: "priorityFee",
              width: 170,
            },
            {
              title: text.status,
              dataIndex: "status",
              key: "status",
              render: (status) =>
                status === "ok" ? (
                  <Tag color="success">{text.normal}</Tag>
                ) : (
                  <Tag color="error">{status}</Tag>
                ),
            },
          ]}
        />
      </Space>
    </Card>
  );
}
