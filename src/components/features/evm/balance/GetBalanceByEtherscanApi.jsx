import { Input, Button, Typography, message, Alert } from "antd";
import { useEffect, useRef, useState } from "react";
import { formatNativeUnits } from "../../../../native/client.js";
import { LOG_CATEGORY } from "../../../../config/categories.js";
import { fetchNativeBalance } from "../../../../services/explorer/explorerApiService.js";
import { useChainRpc } from "../../../../hooks/useChainRpc.js";
import { useI18n } from "../../../../lib/i18n.jsx";
import { useTaskLog } from "../../../../state/TaskLogContext";
import ConnectionCredentialControl from "../../../shared/ConnectionCredentialControl.jsx";
import { getEvmChainByKey } from "../../../../config/chainRegistry.js";
import ChainRpcSelector from "../../../shared/ChainRpcSelector.jsx";
import { Field, FormPanel, FormSection, ResultPanel, StatValue, ToolLayout } from "../../../kit/workspace.jsx";

const TEXT = {
  zh: {
    invalidWalletAddress: "请输入有效钱包地址",
    logStart: "开始调用浏览器 API 余额查询",
    logSuccess: "浏览器 API 余额查询成功",
    logFailed: "浏览器 API 余额查询异常",
    getSuccess: "获取成功",
    getFailed: "获取失败",
    network: "网络",
    globalApiKey: "Explorer API 凭据",
    walletAddress: "钱包地址",
    startQuery: "开始查询",
    result: "查询结果",
    balance: "余额",
    empty: "通过 Explorer API 读取余额，不使用 RPC 节点。需先在本次会话绑定 API 凭据。",
  },
  en: {
    invalidWalletAddress: "Enter a valid wallet address",
    logStart: "Starting explorer API balance query",
    logSuccess: "Explorer API balance query successful",
    logFailed: "Explorer API balance query failed",
    getSuccess: "Fetched successfully",
    getFailed: "Fetch failed",
    network: "Network",
    globalApiKey: "Explorer API credential",
    walletAddress: "Wallet Address",
    startQuery: "Start Query",
    result: "Query Result",
    balance: "Balance",
    empty: "Reads balance through the explorer API without an RPC node. Bind an API credential for this session first.",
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
  const [result, setResult] = useState(null);
  const [loading, setLoading] = useState(false);
  useEffect(() => {
    const controller = new AbortController(); view.current = controller;
    setResult(null); setErrorMessage(""); setOperation(null); setLoading(false);
    return () => controller.abort();
  }, [chain.chainKey, chain.rpc]);


  const getResult = async () => {
    const signal = view.current.signal;
    setLoading(true);
    setResult(null); setErrorMessage(""); setOperation(null);
    addLog({
      level: "info",
      category: LOG_CATEGORY.ETHERSCAN_BALANCE,
      message: text.logStart,
      meta: { chainKey: chain.chainKey },
    });

    try {
      const data = await fetchNativeBalance({
        chainKey: chain.chainKey,
        address: walletAddress,
        onOperation: setOperation,
        signal,
      });
      if (signal.aborted) return;
      const value = formatNativeUnits(data.result, 18);
      setResult({ value, symbol: data.chain.symbol, address: walletAddress });
      addLog({
        level: "success",
        category: LOG_CATEGORY.ETHERSCAN_BALANCE,
        message: text.logSuccess,
        meta: { chainKey: chain.chainKey, result: value },
      });
      message.success(text.getSuccess);
    } catch (error) {
      if (signal.aborted) return;
      setErrorMessage(error?.message || "Query failed");
      addLog({
        level: "error",
        category: LOG_CATEGORY.ETHERSCAN_BALANCE,
        message: text.logFailed,
        meta: { chainKey: chain.chainKey, error: error?.message || "unknown" },
      });
      message.error(error?.message || text.getFailed);
    } finally {
      if (!signal.aborted) setLoading(false);
    }
  };

  const taskRef = operation && <Typography.Text type="secondary" className="!text-xs">{locale === "zh" ? "任务中心可查看" : "View in task center"}: #{operation.id}</Typography.Text>;
  return (
    <ToolLayout
      form={<FormPanel footer={<>
        {errorMessage && <Alert type="error" title={errorMessage} showIcon />}
        <Button type="primary" block onClick={getResult} loading={loading}>{text.startQuery}</Button>
      </>}>
        <FormSection title={text.network}>
          {/* Explorer reads never touch the RPC endpoint, so it is hidden here. */}
          <ChainRpcSelector {...chain} disabled={loading} showRpc={false} />
        </FormSection>
        <FormSection title={text.globalApiKey}>
          <ConnectionCredentialControl key="explorer" family="explorer" endpoint={getEvmChainByKey(chain.chainKey).explorerApiBase || "https://api.etherscan.io/v2/api"} />
        </FormSection>
        <FormSection title={text.walletAddress}>
          <Field>
            <Input
              aria-label={text.walletAddress}
              disabled={loading}
              placeholder="0x..."
              value={walletAddress}
              onChange={(e) => setWalletAddress(e.target.value)}
              onPressEnter={() => !loading && getResult()}
              className="font-mono"
            />
          </Field>
        </FormSection>
      </FormPanel>}
      result={<ResultPanel title={text.result} extra={taskRef} empty={!result} emptyText={text.empty}>
        {result && <div className="flex flex-col gap-3">
          <StatValue label={text.balance} value={result.value} unit={result.symbol} />
          <p className="m-0 break-all font-mono text-xs text-muted-foreground">{result.address}</p>
        </div>}
      </ResultPanel>}
    />
  );
}
