import { useToolActive } from "../../../../state/ToolLifecycleContext.jsx";
import { useOperationRefresh } from "../../../../hooks/useOperationRefresh.js";
import { OperationLink } from "../../../../state/TaskCenterContext.jsx";
import { Input, Button, Alert } from "antd";
import { useEffect, useRef, useState } from "react";
import { formatNativeUnits } from "../../../../native/client.js";
import { fetchNativeBalance } from "../../../../services/explorer/explorerApiService.js";
import { useChainRpc } from "../../../../hooks/useChainRpc.js";
import { useI18n } from "../../../../lib/i18n.jsx";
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
    empty: "暂无查询结果",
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
    empty: "No results yet",
  },
};

export default function GetBalanceByEtherscanApi({ active: requestedActive = true }) {
  const active = useToolActive(requestedActive);
  const { locale } = useI18n();
  const text = TEXT[locale] ?? TEXT.zh;
  const chain = useChainRpc();
  const explorerApi = getEvmChainByKey(chain.chainKey).explorerApiBase;
  const view = useRef(null);
  const pending = useRef(false);
  const [errorMessage, setErrorMessage] = useState("");
  const [operation, setOperation] = useState(null);
  const [walletAddress, setWalletAddress] = useState("");
  const [result, setResult] = useState(null);
  const [loading, setLoading] = useState(false);
  useEffect(() => {
    const controller = new AbortController(); view.current = controller; pending.current = false;
    setLoading(false);
    if (!active) controller.abort();
    return () => controller.abort();
  }, [chain.chainKey, chain.rpc, walletAddress, active]);
  useEffect(() => { setResult(null); setErrorMessage(""); setOperation(null); }, [chain.chainKey, chain.rpc, walletAddress]);


  useOperationRefresh(operation, active, (next) => {
    setOperation(next);
    if (next.state === "succeeded" && next.result?.kind === "explorer") {
      const value = JSON.parse(next.result.value);
      if (value.kind !== "balance") throw new Error("Explorer balance result missing");
      setResult({ value: formatNativeUnits(value.amount, 18), symbol: getEvmChainByKey(chain.chainKey).symbol, address: walletAddress });
      setErrorMessage("");
    } else if (next.error) setErrorMessage(next.error.message);
  }, cause => setErrorMessage(cause.message));

  const getResult = async () => {
    const signal = view.current.signal;
    if (!active || !explorerApi || pending.current || signal.aborted) return;
    pending.current = true; setLoading(true);
    setResult(null); setErrorMessage(""); setOperation(null);

    try {
      const data = await fetchNativeBalance({
        chainKey: chain.chainKey,
        address: walletAddress,
        onOperation: (next) => { if (!signal.aborted) setOperation(next); },
        signal,
      });
      if (signal.aborted) return;
      if (data.operation) setOperation(data.operation);
      const value = formatNativeUnits(data.result, 18);
      setResult({ value, symbol: data.chain.symbol, address: walletAddress });
    } catch (error) {
      if (signal.aborted) return;
      setErrorMessage(error?.message || "Query failed");
    } finally {
      if (!signal.aborted) { pending.current = false; setLoading(false); }
    }
  };

  const taskRef = operation && <OperationLink id={operation.id} />;
  return (
    <ToolLayout
      form={<FormPanel footer={<>
        {errorMessage && <Alert type="error" title={errorMessage} showIcon />}
        <Button type="primary" block onClick={getResult} loading={loading} disabled={!explorerApi}>{text.startQuery}</Button>
      </>}>
        <FormSection title={text.network}>
          {/* Explorer reads never touch the RPC endpoint, so it is hidden here. */}
          <ChainRpcSelector {...chain} disabled={loading} showRpc={false} />
        </FormSection>
        <FormSection title={text.globalApiKey}>
          {explorerApi ? <ConnectionCredentialControl key="explorer" family="explorer" endpoint={explorerApi} /> : <Alert type="info" title={locale === "zh" ? "此网络未配置 Explorer API；请使用 RPC 余额查询。" : "No Explorer API is configured for this network; use the RPC balance tool."} showIcon />}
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
