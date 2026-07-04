import { Input, Button, Card, Space, Typography, message } from "antd";
import { useState } from "react";
import { ethers } from "ethers";
import { LOG_CATEGORY } from "../../../../config/categories.js";
import { fetchNativeBalance } from "../../../../services/explorer/explorerApiService.js";
import { useChainRpc } from "../../../../hooks/useChainRpc.js";
import { useI18n } from "../../../../lib/i18n.jsx";
import { useAppSettings } from "../../../../state/AppSettingsContext";
import { useTaskLog } from "../../../../state/TaskLogContext";
import ChainRpcSelector from "../../../shared/ChainRpcSelector.jsx";

const { Text } = Typography;

const TEXT = {
  zh: {
    invalidWalletAddress: "请输入有效钱包地址",
    missingApiKey: "请先填写全局 Etherscan API Key",
    logStart: "开始调用浏览器 API 余额查询",
    logSuccess: "浏览器 API 余额查询成功",
    logFailed: "浏览器 API 余额查询异常",
    getSuccess: "获取成功",
    getFailed: "获取失败",
    title: "浏览器 API 查询余额",
    globalApiKey: "全局 API Key",
    globalApiKeyPlaceholder: "已自动复用全局配置",
    walletAddress: "钱包地址",
    startQuery: "开始查询",
    result: "查询结果",
  },
  en: {
    invalidWalletAddress: "Enter a valid wallet address",
    missingApiKey: "Fill in the global Etherscan API Key first",
    logStart: "Starting explorer API balance query",
    logSuccess: "Explorer API balance query successful",
    logFailed: "Explorer API balance query failed",
    getSuccess: "Fetched successfully",
    getFailed: "Fetch failed",
    title: "Explorer API Balance Query",
    globalApiKey: "Global API Key",
    globalApiKeyPlaceholder: "Automatically reuses global configuration",
    walletAddress: "Wallet Address",
    startQuery: "Start Query",
    result: "Query Result",
  },
};

export default function GetBalanceByEtherscanApi() {
  const { locale } = useI18n();
  const text = TEXT[locale] ?? TEXT.zh;
  const chain = useChainRpc();
  const settings = useAppSettings();
  const { addLog } = useTaskLog();
  const [walletAddress, setWalletAddress] = useState("");
  const [result, setResult] = useState("");
  const [loading, setLoading] = useState(false);

  const getResult = async () => {
    if (!walletAddress || !ethers.isAddress(walletAddress)) {
      message.error(text.invalidWalletAddress);
      return;
    }
    if (!settings.etherscanApiKey) {
      message.error(text.missingApiKey);
      return;
    }

    setLoading(true);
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
        apiKey: settings.etherscanApiKey,
      });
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
      addLog({
        level: "error",
        category: LOG_CATEGORY.ETHERSCAN_BALANCE,
        message: text.logFailed,
        meta: { chainKey: chain.chainKey, walletAddress, error: error?.message || "unknown" },
      });
      message.error(error?.message || text.getFailed);
    } finally {
      setLoading(false);
    }
  };

  return (
    <Card title={text.title}>
      <Space orientation="vertical" size="middle" style={{ width: "100%" }}>
        <ChainRpcSelector {...chain} />

        <div className="space-y-2">
          <Text strong>{text.globalApiKey}</Text>
          <Input.Password
            value={settings.etherscanApiKey}
            onChange={(e) => settings.setEtherscanApiKey(e.target.value)}
            placeholder={text.globalApiKeyPlaceholder}
          />
        </div>

        <div className="space-y-2">
          <Text strong>{text.walletAddress}</Text>
          <Input
            placeholder="0x..."
            value={walletAddress}
            onChange={(e) => setWalletAddress(e.target.value)}
          />
        </div>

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
