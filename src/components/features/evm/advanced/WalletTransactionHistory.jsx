import { useEffect, useRef, useMemo, useState } from "react";
import {
  Alert,
  Card,
  Input,
  Select,
  Space,
  Spin,
  Table,
  Typography,
  message,
} from "antd";
import { formatNativeUnits } from "../../../../native/client.js";
import { fetchTxList } from "../../../../services/explorer/explorerApiService.js";
import { LOG_CATEGORY } from "../../../../config/categories.js";
import { useChainRpc } from "../../../../hooks/useChainRpc.js";
import { useTaskLog } from "../../../../state/TaskLogContext";
import { useI18n } from "../../../../lib/i18n.jsx";
import ConnectionCredentialControl from "../../../shared/ConnectionCredentialControl.jsx";
import { getEvmChainByKey } from "../../../../config/chainRegistry.js";
import ChainRpcSelector from "../../../shared/ChainRpcSelector.jsx";

const { Title } = Typography;

const LIMIT_OPTIONS = {
  all: { value: Infinity },
  ten: { value: 10 },
  selfdefine: { value: "custom" },
};

const TEXT = {
  zh: {
    title: "Explorer 交易历史查询",
    infoTitle: "提示",
    infoDescription: "Explorer 凭据仅在 Rust 会话中保存，重启后需重新绑定。每次最多查询 500 条。",
    limitOptions: {
      all: "最多 500 条",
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
    missingRpc: "请输入有效的 RPC URL",
    invalidCustomLimit: "请输入有效的自定义条目数量",
    startLog: "开始查询交易记录",
    successLog: "交易记录查询完成",
    failedLog: "交易记录查询失败",
    successMessage: (count) => `查询成功，共 ${count} 条`,
    failedMessage: "查询失败",
    customLimitPlaceholder: "条目数量",
    addressPlaceholder: "请输入以太坊地址 (0x...)",
    searchButton: "查询",
    loading: "查询中...",
    empty: "暂无交易记录",
  },
  en: {
    title: "Explorer Transaction History",
    infoTitle: "Tip",
    infoDescription:
      "Explorer credentials live in the Rust session; bind again after restart. Each query is limited to 500 rows.",
    limitOptions: {
      all: "Up to 500",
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
    missingRpc: "Enter a valid RPC URL",
    invalidCustomLimit: "Enter a valid custom item count",
    startLog: "Started transaction history query",
    successLog: "Transaction history query completed",
    failedLog: "Transaction history query failed",
    successMessage: (count) => `Query succeeded, ${count} records found`,
    failedMessage: "Query failed",
    customLimitPlaceholder: "Item count",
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
  const { addLog } = useTaskLog();
  const view = useRef(null);
  const [errorMessage, setErrorMessage] = useState("");
  const [operation, setOperation] = useState(null);
  const [address, setAddress] = useState("");
  const [transactions, setTransactions] = useState([]);
  const [isLoading, setIsLoading] = useState(false);
  const [transactionLimit, setTransactionLimit] = useState("ten");
  const [customLimit, setCustomLimit] = useState("");
  useEffect(() => {
    const controller = new AbortController(); view.current = controller;
    setTransactions([]); setErrorMessage(""); setOperation(null); setIsLoading(false);
    return () => controller.abort();
  }, [chain.chainKey]);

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
        title: `${locale === "zh" ? "金额" : "Amount"} (${chain.symbol})`,
        dataIndex: "value",
        key: "value",
        render: (text) => formatNativeUnits(text, 18),
      },
    ],
    [chain.chainKey, chain.symbol, locale, text]
  );

  const resolveLimit = () => {
    const customLimitValue = Number(customLimit);
    if (transactionLimit === "ten") return 10;
    if (transactionLimit === "selfdefine") return customLimitValue;
    return 500;
  };

  const validateInputs = () => {
    if (transactionLimit === "selfdefine" && (!Number.isInteger(resolveLimit()) || resolveLimit() <= 0 || resolveLimit() > 500)) {
      setErrorMessage(text.invalidCustomLimit);
      message.error(text.invalidCustomLimit);
      return false;
    }
    return true;
  };

  const fetchTransactions = async () => {
    const signal = view.current.signal;
    if (!validateInputs()) return;
    setIsLoading(true);
    setTransactions([]); setErrorMessage(""); setOperation(null);
    addLog({
      level: "info",
      category: LOG_CATEGORY.TX_HISTORY,
      message: text.startLog,
      meta: { chainKey: chain.chainKey },
    });

    try {
      const records = (await fetchTxList({
        chainKey: chain.chainKey, address, onOperation: setOperation, signal, offset: resolveLimit(),
      })).result.map((tx) => ({ ...tx, timestamp: formatDate(tx.time_stamp, text.unknown, locale) }));

      if (signal.aborted) return;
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
        meta: { chainKey: chain.chainKey, count: nextRecords.length },
      });
      message.success(text.successMessage(nextRecords.length));
    } catch (error) {
      if (signal.aborted) return;
      setErrorMessage(error?.message || "Query failed");
      setTransactions([]);
      addLog({
        level: "error",
        category: LOG_CATEGORY.TX_HISTORY,
        message: text.failedLog,
        meta: { chainKey: chain.chainKey, error: error?.message || "unknown" },
      });
      message.error(error?.message || text.failedMessage);
    } finally {
      if (!signal.aborted) setIsLoading(false);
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
          <ChainRpcSelector {...chain} disabled={isLoading} />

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

            <ConnectionCredentialControl key="explorer" family="explorer" endpoint={getEvmChainByKey(chain.chainKey).explorerApiBase || "https://api.etherscan.io/v2/api"} />
          </div>

          <Input.Search
            placeholder={text.addressPlaceholder}
            value={address}
            onChange={(e) => setAddress(e.target.value)}
            enterButton={text.searchButton}
            onSearch={fetchTransactions}
            disabled={isLoading}
          />

          {errorMessage && <Alert type="error" title={errorMessage} showIcon />}
          {operation && <Typography.Text type="secondary">{locale === "zh" ? "任务中心可查看" : "View in task center"}: #{operation.id}</Typography.Text>}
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
