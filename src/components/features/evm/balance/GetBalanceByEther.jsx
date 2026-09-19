import { useState } from "react";
import { Alert, Button, Card, Input, Space, Typography, message } from "antd";
import { LOG_CATEGORY } from "../../../../config/categories.js";
import { useChainRpc } from "../../../../hooks/useChainRpc.js";
import { useI18n } from "../../../../lib/i18n.jsx";
import { useTaskLog } from "../../../../state/TaskLogContext";
import { formatNativeUnits, inspectAccount, startAccountInspection, waitForOperation } from "../../../../native/client.js";
import ChainRpcSelector from "../../../shared/ChainRpcSelector.jsx";

const { Text } = Typography;

const TEXT = {
  zh: {
    status: {
      pending: "待检测",
      available: "可用",
      unavailable: "不可用",
    },
    invalidAddress: "无效地址",
    logStart: "开始查询地址余额",
    logSuccess: "余额查询成功",
    logFailed: "余额查询失败",
    querySuccess: "查询成功",
    queryFailed: "查询失败",
    title: "地址余额查询（EVM）",
    infoTitle: "说明",
    infoDescription: "链与 RPC 会自动复用全局配置，避免页面切换重复填写。",
    checkRpc: "检测 RPC",
    rpcStatus: "RPC 状态",
    targetAddress: "目标地址",
    queryBalance: "查询余额",
    balance: "余额",
    nonce: "交易次数",
  },
  en: {
    status: {
      pending: "Not checked",
      available: "Available",
      unavailable: "Unavailable",
    },
    invalidAddress: "Invalid address",
    logStart: "Starting address balance query",
    logSuccess: "Balance query successful",
    logFailed: "Balance query failed",
    querySuccess: "Query successful",
    queryFailed: "Query failed",
    title: "Address Balance Query (EVM)",
    infoTitle: "Info",
    infoDescription: "The chain and RPC automatically reuse the global configuration.",
    checkRpc: "Check RPC",
    rpcStatus: "RPC Status",
    targetAddress: "Target Address",
    queryBalance: "Query Balance",
    balance: "Balance",
    nonce: "Transaction Count",
  },
};

export default function GetBalanceByEther() {
  const { locale } = useI18n();
  const text = TEXT[locale] ?? TEXT.zh;
  const chain = useChainRpc();
  const { addLog } = useTaskLog();
  const [walletAddress, setWalletAddress] = useState("");
  const [balance, setBalance] = useState("-");
  const [nonce, setNonce] = useState("-");
  const [isLoading, setIsLoading] = useState(false);
  const [rpcStatus, setRpcStatus] = useState("pending");

  const checkRpcStatus = async () => {
    try {
      const operation = await startAccountInspection({
        endpoint: chain.rpc,
        expectedNetwork: String(chain.chainId),
        method: "chain_id",
      });
      await waitForOperation(operation);
      setRpcStatus("available");
      return true;
    } catch {
      setRpcStatus("unavailable");
      return false;
    }
  };

  const getBalance = async () => {
    setIsLoading(true);
    addLog({
      level: "info",
      category: LOG_CATEGORY.EVM_BALANCE,
      message: text.logStart,
      meta: { chainKey: chain.chainKey, walletAddress },
    });

    try {
      const completed = await inspectAccount({
        endpoint: chain.rpc,
        address: walletAddress,
        expectedNetwork: String(chain.chainId),
      });
      setRpcStatus("available");
      const value = formatNativeUnits(completed.balance.result?.value, 18);
      setBalance(`${value} ${chain.symbol}`);
      setNonce(BigInt(completed.nonce.result?.value || "0x0").toString());
      addLog({
        level: "success",
        category: LOG_CATEGORY.EVM_BALANCE,
        message: text.logSuccess,
        meta: {
          chainKey: chain.chainKey,
          walletAddress,
          balance: value,
          operationIds: [completed.balance.id, completed.nonce.id],
        },
      });
      message.success(text.querySuccess);
    } catch (error) {
      setRpcStatus("unavailable");
      setBalance("queryFailed");
      addLog({
        level: "error",
        category: LOG_CATEGORY.EVM_BALANCE,
        message: text.logFailed,
        meta: { chainKey: chain.chainKey, walletAddress, error: error?.message || "unknown" },
      });
      message.error(error?.message || text.queryFailed);
    } finally {
      setIsLoading(false);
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

        <ChainRpcSelector {...chain} />

        <Space wrap>
          <Button onClick={checkRpcStatus}>{text.checkRpc}</Button>
          <Text type={rpcStatus === "available" ? "success" : rpcStatus === "unavailable" ? "danger" : "secondary"}>
            {text.rpcStatus}: {text.status[rpcStatus]}
          </Text>
        </Space>

        <div className="space-y-2">
          <Text strong>{text.targetAddress}</Text>
          <Input
            value={walletAddress}
            onChange={(e) => setWalletAddress(e.target.value)}
            placeholder="0x..."
          />
        </div>

        <Space wrap>
          <Button type="primary" onClick={getBalance} loading={isLoading}>
            {text.queryBalance}
          </Button>
          <Text>{text.balance}: {balance === "queryFailed" ? text.queryFailed : balance}</Text>
          <Text>{text.nonce}: {nonce}</Text>
        </Space>
      </Space>
    </Card>
  );
}
