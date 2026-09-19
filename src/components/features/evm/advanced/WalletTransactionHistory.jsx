import { useMemo, useState } from "react";
import {
  Alert,
  Card,
  Input,
  Radio,
  Select,
  Space,
  Spin,
  Table,
  Typography,
  message,
} from "antd";
import { ethers } from "ethers";
import { rpcRead } from "../../../../native/client.js";
import { fetchTxList } from "../../../../services/explorer/explorerApiService.js";
import { LOG_CATEGORY } from "../../../../config/categories.js";
import { useChainRpc } from "../../../../hooks/useChainRpc.js";
import { useAppSettings } from "../../../../state/AppSettingsContext";
import { useTaskLog } from "../../../../state/TaskLogContext";
import { useI18n } from "../../../../lib/i18n.jsx";
import ChainRpcSelector from "../../../shared/ChainRpcSelector.jsx";

const { Title } = Typography;

const LIMIT_OPTIONS = {
  all: { value: Infinity },
  ten: { value: 10 },
  selfdefine: { value: "custom" },
};

const TEXT = {
  zh: {
    title: "钱包交易记录查询",
    infoTitle: "提示",
    infoDescription: "API Key 与默认 RPC 会随全局配置保存，切换页面后可继续使用。",
    limitOptions: {
      all: "全部",
      ten: "最近十条",
      selfdefine: "自定义",
    },
    columns: {
      hash: "交易哈希",
      time: "时间",
      from: "发送者",
      to: "接收者",
      value: "金额 (ETH)",
    },
    contractCreation: "创建合约",
    unknown: "未知",
    invalidAddress: "请输入有效的以太坊地址",
    missingApiKey: "请先填写全局 Etherscan API Key",
    missingRpc: "请输入有效的 RPC URL",
    invalidCustomLimit: "请输入有效的自定义条目数量",
    startLog: "开始查询交易记录",
    successLog: "交易记录查询完成",
    failedLog: "交易记录查询失败",
    successMessage: (count) => `查询成功，共 ${count} 条`,
    failedMessage: "查询失败",
    customLimitPlaceholder: "条目数量",
    apiKeyPlaceholder: "全局 Etherscan API Key",
    addressPlaceholder: "请输入以太坊地址 (0x...)",
    searchButton: "查询",
    loading: "查询中...",
    empty: "暂无交易记录",
  },
  en: {
    title: "Wallet Transaction History",
    infoTitle: "Tip",
    infoDescription:
      "API Key and default RPC are saved with global settings and remain available after switching pages.",
    limitOptions: {
      all: "All",
      ten: "Latest 10",
      selfdefine: "Custom",
    },
    columns: {
      hash: "Tx Hash",
      time: "Time",
      from: "From",
      to: "To",
      value: "Amount (ETH)",
    },
    contractCreation: "Contract Creation",
    unknown: "Unknown",
    invalidAddress: "Enter a valid Ethereum address",
    missingApiKey: "Set the global Etherscan API Key first",
    missingRpc: "Enter a valid RPC URL",
    invalidCustomLimit: "Enter a valid custom item count",
    startLog: "Started transaction history query",
    successLog: "Transaction history query completed",
    failedLog: "Transaction history query failed",
    successMessage: (count) => `Query succeeded, ${count} records found`,
    failedMessage: "Query failed",
    customLimitPlaceholder: "Item count",
    apiKeyPlaceholder: "Global Etherscan API Key",
    addressPlaceholder: "Enter an Ethereum address (0x...)",
    searchButton: "Search",
    loading: "Searching...",
    empty: "No transaction records",
  },
};

function formatDate(timestamp, unknownText, locale) {
  try {
    const sec = typeof timestamp === "string" && timestamp.startsWith("0x")
      ? Number(BigInt(timestamp))
      : parseInt(timestamp, 10);
    if (!Number.isFinite(sec) || sec <= 0) return unknownText;
    const date = new Date(sec * 1000);
    if (Number.isNaN(date.getTime())) return unknownText;
    return date.toLocaleString(locale === "zh" ? "zh-CN" : "en-US");
  } catch {
    return unknownText;
  }
}

export default function WalletTransactionHistory() {
  const { locale } = useI18n();
  const text = TEXT[locale] || TEXT.zh;
  const chain = useChainRpc();
  const settings = useAppSettings();
  const { addLog } = useTaskLog();
  const [address, setAddress] = useState("");
  const [transactions, setTransactions] = useState([]);
  const [isLoading, setIsLoading] = useState(false);
  const [transactionLimit, setTransactionLimit] = useState("ten");
  const [customLimit, setCustomLimit] = useState("");
  const [dataSource, setDataSource] = useState("etherscan");

  const columns = useMemo(
    () => [
      {
        title: text.columns.hash,
        dataIndex: "hash",
        key: "hash",
        render: (text) =>
          chain.chainKey && text ? `${text.slice(0, 6)}...${text.slice(-6)}` : text,
      },
      {
        title: text.columns.time,
        dataIndex: "timestamp",
        key: "timestamp",
      },
      {
        title: text.columns.from,
        dataIndex: "from",
        key: "from",
        render: (text) => `${text.slice(0, 6)}...${text.slice(-6)}`,
      },
      {
        title: text.columns.to,
        dataIndex: "to",
        key: "to",
        render: (textValue) =>
          textValue ? `${textValue.slice(0, 6)}...${textValue.slice(-6)}` : text.contractCreation,
      },
      {
        title: text.columns.value,
        dataIndex: "value",
        key: "value",
        render: (text) => ethers.formatEther(text || "0"),
      },
    ],
    [chain.chainKey, text]
  );

  const resolveLimit = () => {
    const customLimitValue = parseInt(customLimit, 10);
    if (transactionLimit === "ten") return 10;
    if (transactionLimit === "selfdefine") return customLimitValue;
    return 500;
  };

  const validateInputs = () => {
    if (!ethers.isAddress(address)) {
      message.error(text.invalidAddress);
      return false;
    }
    if (dataSource === "etherscan" && !settings.etherscanApiKey) {
      message.error(text.missingApiKey);
      return false;
    }
    if (dataSource === "rpc" && !chain.rpc) {
      message.error(text.missingRpc);
      return false;
    }
    if (transactionLimit === "selfdefine" && (!resolveLimit() || resolveLimit() <= 0)) {
      message.error(text.invalidCustomLimit);
      return false;
    }
    return true;
  };

  const fetchTransactionsByRpc = async () => {
    const latestHex = await rpcRead({ endpoint: chain.rpc, method: "eth_blockNumber" });
    const latestBlock = Number(BigInt(latestHex));
    const limit = resolveLimit();
    const startBlock = Math.max(0, latestBlock - limit);
    const blocks = await Promise.all(
      Array.from({ length: latestBlock - startBlock + 1 }).map((_, i) =>
        rpcRead({
          endpoint: chain.rpc,
          method: "eth_getBlockByNumber",
          params: [`0x${(startBlock + i).toString(16)}`, true],
        })
      )
    );

    const addressLower = address.toLowerCase();
    const all = [];
    blocks.forEach((block) => {
      if (!block || !block.transactions) return;
      block.transactions.forEach((tx) => {
        const from = tx.from ? tx.from.toLowerCase() : "";
        const to = tx.to ? tx.to.toLowerCase() : "";
        if (from !== addressLower && to !== addressLower) return;
        all.push({
          hash: tx.hash,
          timestamp: formatDate(block.timestamp, text.unknown, locale),
          from: tx.from || text.unknown,
          to: tx.to || null,
          value: tx.value ? BigInt(tx.value).toString() : "0",
        });
      });
    });
    return all.slice(0, limit);
  };

  const fetchTransactions = async () => {
    if (!validateInputs()) return;
    setIsLoading(true);
    addLog({
      level: "info",
      category: LOG_CATEGORY.TX_HISTORY,
      message: text.startLog,
      meta: { dataSource, chainKey: chain.chainKey, address },
    });

    try {
      const records =
        dataSource === "etherscan"
          ? (await fetchTxList({
              chainKey: chain.chainKey,
              address,
              apiKey: settings.etherscanApiKey,
              offset: resolveLimit() || 50,
            })).result.map((tx) => ({
              ...tx,
              timestamp: formatDate(tx.timeStamp, text.unknown, locale),
            }))
          : await fetchTransactionsByRpc();

      const nextRecords =
        transactionLimit === "ten"
          ? records.slice(0, 10)
          : transactionLimit === "selfdefine"
            ? records.slice(0, resolveLimit())
            : records;

      setTransactions(nextRecords);
      addLog({
        level: "success",
        category: LOG_CATEGORY.TX_HISTORY,
        message: text.successLog,
        meta: { dataSource, chainKey: chain.chainKey, address, count: nextRecords.length },
      });
      message.success(text.successMessage(nextRecords.length));
    } catch (error) {
      setTransactions([]);
      addLog({
        level: "error",
        category: LOG_CATEGORY.TX_HISTORY,
        message: text.failedLog,
        meta: { dataSource, chainKey: chain.chainKey, address, error: error?.message || "unknown" },
      });
      message.error(error?.message || text.failedMessage);
    } finally {
      setIsLoading(false);
    }
  };

  return (
    <div className="mx-auto w-full space-y-4">
      <Title level={4} style={{ marginBottom: 0 }}>
        {text.title}
      </Title>
      <Alert
        title={text.infoTitle}
        description={text.infoDescription}
        type="info"
        showIcon
      />

      <Card>
        <Space orientation="vertical" size="middle" style={{ width: "100%" }}>
          <Radio.Group value={dataSource} onChange={(e) => setDataSource(e.target.value)}>
            <Radio value="etherscan">Etherscan API</Radio>
            <Radio value="rpc">RPC + Ethers.js</Radio>
          </Radio.Group>

          <ChainRpcSelector {...chain} />

          <div className="grid grid-cols-1 gap-3 xl:grid-cols-3">
            <Select
              value={transactionLimit}
              onChange={(value) => setTransactionLimit(value)}
              options={Object.keys(LIMIT_OPTIONS).map((key) => ({
                value: key,
                label: text.limitOptions[key],
              }))}
              disabled={isLoading}
            />

            {transactionLimit === "selfdefine" && (
              <Input
                placeholder={text.customLimitPlaceholder}
                value={customLimit}
                onChange={(e) => setCustomLimit(e.target.value)}
                type="number"
                min={1}
                disabled={isLoading}
              />
            )}

            {dataSource === "etherscan" && (
              <Input.Password
                placeholder={text.apiKeyPlaceholder}
                value={settings.etherscanApiKey}
                onChange={(e) => settings.setEtherscanApiKey(e.target.value)}
                disabled={isLoading}
              />
            )}
          </div>

          <Input.Search
            placeholder={text.addressPlaceholder}
            value={address}
            onChange={(e) => setAddress(e.target.value)}
            enterButton={text.searchButton}
            onSearch={fetchTransactions}
            disabled={isLoading}
          />

          {isLoading ? (
            <Spin tip={text.loading} style={{ display: "block", textAlign: "center" }} />
          ) : (
            <Table
              columns={columns}
              dataSource={transactions}
              rowKey="hash"
              pagination={{ pageSize: 6 }}
              locale={{ emptyText: text.empty }}
              scroll={{ x: "max-content" }}
            />
          )}
        </Space>
      </Card>
    </div>
  );
}
