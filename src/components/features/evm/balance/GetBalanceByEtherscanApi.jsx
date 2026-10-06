import { Input, Button, Card, Space, Typography, message, Alert } from "antd";
import { useEffect, useRef, useState } from "react";
import { ethers } from "ethers";
import { LOG_CATEGORY } from "../../../../config/categories.js";
import { fetchNativeBalance } from "../../../../services/explorer/explorerApiService.js";
import { useChainRpc } from "../../../../hooks/useChainRpc.js";
import { useI18n } from "../../../../lib/i18n.jsx";
import { useTaskLog } from "../../../../state/TaskLogContext";
import ConnectionCredentialControl from "../../../shared/ConnectionCredentialControl.jsx";
import { getEvmChainByKey } from "../../../../config/chainRegistry.js";
import ChainRpcSelector from "../../../shared/ChainRpcSelector.jsx";

const { Text } = Typography;

const TEXT = {
  zh: {
    invalidWalletAddress: "请输入有效钱包地址",
    logStart: "开始调用浏览器 API 余额查询",
    logSuccess: "浏览器 API 余额查询成功",
    logFailed: "浏览器 API 余额查询异常",
    getSuccess: "获取成功",
    getFailed: "获取失败",
    title: "浏览器 API 查询余额",
    globalApiKey: "会话 API 凭据",
    walletAddress: "钱包地址",
    startQuery: "开始查询",
    result: "查询结果",
  },
  en: {
    invalidWalletAddress: "Enter a valid wallet address",
    logStart: "Starting explorer API balance query",
    logSuccess: "Explorer API balance query successful",
    logFailed: "Explorer API balance query failed",
    getSuccess: "Fetched successfully",
    getFailed: "Fetch failed",
    title: "Explorer API Balance Query",
    globalApiKey: "Session API credential",
    walletAddress: "Wallet Address",
    startQuery: "Start Query",
    result: "Query Result",
  },
};

export default function GetBalanceByEtherscanApi() {
  const { locale } = useI18n();
  const text = TEXT[locale] ?? TEXT.zh;
  const chain = useChainRpc();
  const { addLog } = useTaskLog();
  const view = useRef(null);
  const [errorMessage, setErrorMessage] = useState("");
  const [operation, setOperation] = useState(null);
  const [walletAddress, setWalletAddress] = useState("");
  const [result, setResult] = useState("");
  const [loading, setLoading] = useState(false);
  useEffect(() => {
    const controller = new AbortController(); view.current = controller;
    setResult(""); setErrorMessage(""); setOperation(null); setLoading(false);
    return () => controller.abort();
  }, [chain.chainKey]);


  const getResult = async () => {
    const signal = view.current.signal;
    if (!walletAddress || !ethers.isAddress(walletAddress)) {
      message.error(text.invalidWalletAddress);
      return;
    }

    setLoading(true);
    setResult(""); setErrorMessage(""); setOperation(null);
    addLog({
      level: "info",
      category: LOG_CATEGORY.ETHERSCAN_BALANCE,
      message: text.logStart,
      meta: { chainKey: chain.chainKey, walletAddress },
    });

    try {
      const data = await fetchNativeBalance({
        chainKey: chain.chainKey,
        address: walletAddress,
        onOperation: setOperation,
        signal,
      });
      if (signal.aborted) return;
      const value = ethers.formatUnits(data.result || "0", 18);
      const output = `${value} ${data.chain.symbol}`;
      setResult(output);
      addLog({
        level: "success",
        category: LOG_CATEGORY.ETHERSCAN_BALANCE,
        message: text.logSuccess,
        meta: { chainKey: chain.chainKey, walletAddress, result: value },
      });
      message.success(text.getSuccess);
    } catch (error) {
      if (signal.aborted) return;
      setErrorMessage(error?.message || "Query failed");
      addLog({
        level: "error",
        category: LOG_CATEGORY.ETHERSCAN_BALANCE,
        message: text.logFailed,
        meta: { chainKey: chain.chainKey, walletAddress, error: error?.message || "unknown" },
      });
      message.error(error?.message || text.getFailed);
    } finally {
      if (!signal.aborted) setLoading(false);
    }
  };

  return (
    <Card title={text.title}>
      <Space orientation="vertical" size="middle" style={{ width: "100%" }}>
        <ChainRpcSelector {...chain} disabled={loading} />

        <div className="space-y-2">
          <Text strong>{text.globalApiKey}</Text>
          <ConnectionCredentialControl key="explorer" family="explorer" endpoint={getEvmChainByKey(chain.chainKey).explorerApiBase || "https://api.etherscan.io/v2/api"} />
        </div>

        <div className="space-y-2">
          <Text strong>{text.walletAddress}</Text>
          <Input
            disabled={loading}
            placeholder="0x..."
            value={walletAddress}
            onChange={(e) => setWalletAddress(e.target.value)}
          />
        </div>

        {errorMessage && <Alert type="error" title={errorMessage} showIcon />}
        {operation && <Typography.Text type="secondary">{locale === "zh" ? "任务中心可查看" : "View in task center"}: #{operation.id}</Typography.Text>}
        <Space wrap>
          <Button type="primary" onClick={getResult} loading={loading}>
            {text.startQuery}
          </Button>
          <Text>{text.result}: {result || "-"}</Text>
        </Space>
      </Space>
    </Card>
  );
}
