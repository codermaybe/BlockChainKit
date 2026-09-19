import { useState } from "react";
import { Input, InputNumber, Radio, Typography, message } from "antd";
import { ethers } from "ethers";
import { ERC20_MIN_ABI } from "../../../config/abis";
import { EVM_CHAIN_REGISTRY } from "../../../config/chainRegistry";
import { LOG_CATEGORY } from "../../../config/categories.js";
import { useChainRpc } from "../../../hooks/useChainRpc.js";
import { useStagedTask } from "../../../hooks/useStagedTask.js";
import { useTaskLog } from "../../../state/TaskLogContext";
import { useI18n } from "../../../lib/i18n.jsx";
import { formatNativeUnits, startAccountInspection, waitForOperation } from "../../../native/client.js";
import { downloadCsv, parseLineItems } from "../../../utils/taskRunner";
import BatchTaskWorkbench from "../../shared/BatchTaskWorkbench.jsx";
import ChainRpcSelector from "../../shared/ChainRpcSelector.jsx";

const { Text } = Typography;
const ERC20_ABI_JSON = JSON.stringify(ERC20_MIN_ABI);

const TEXT = {
  zh: {
    title: "批量余额查询",
    flow: "流程：预览 → 运行检查 → 执行查询",
    assetType: "资产类型",
    native: "原生币",
    concurrency: "并发数",
    erc20Address: "ERC20 地址",
    addressPlaceholder: "每行一个钱包地址",
    preview: "预览输入",
    runCheck: "运行检查",
    apply: "执行查询",
    invalidAddress: "地址格式无效",
    noAddressForPreview: "请至少输入一个地址",
    noAddressForRun: "请先输入地址",
    invalidErc20Address: "请输入有效 ERC20 合约地址",
    runPassed: "运行检查通过，可执行查询",
    runFailed: "运行检查失败",
    queryDone: "查询执行完成",
    queryFailed: "查询执行失败",
    noExportResult: "没有可导出的结果",
    address: "地址",
    status: "状态",
    result: "结果",
    error: "错误",
    logPreview: "完成批量余额地址预览",
    logRunSuccess: "批量余额 Run 检查通过",
    logRunError: "批量余额 Run 检查失败",
    logApplySuccess: "批量余额 Apply 执行完成",
    logApplyError: "批量余额 Apply 执行失败",
  },
  en: {
    title: "Batch Balance Checker",
    flow: "Flow: Preview -> Run check -> Query",
    assetType: "Asset type",
    native: "Native",
    concurrency: "Concurrency",
    erc20Address: "ERC20 address",
    addressPlaceholder: "One wallet address per line",
    preview: "Preview input",
    runCheck: "Run check",
    apply: "Query",
    invalidAddress: "Invalid address format",
    noAddressForPreview: "Enter at least one address",
    noAddressForRun: "Enter addresses first",
    invalidErc20Address: "Enter a valid ERC20 contract address",
    runPassed: "Run check passed. Ready to query",
    runFailed: "Run check failed",
    queryDone: "Query completed",
    queryFailed: "Query failed",
    noExportResult: "No results to export",
    address: "Address",
    status: "Status",
    result: "Result",
    error: "Error",
    logPreview: "Completed batch balance address preview",
    logRunSuccess: "Batch balance run check passed",
    logRunError: "Batch balance run check failed",
    logApplySuccess: "Batch balance apply completed",
    logApplyError: "Batch balance apply failed",
  },
};

export default function BatchBalanceChecker() {
  const { locale } = useI18n();
  const text = TEXT[locale] ?? TEXT.zh;
  const chain = useChainRpc();
  const chainConfig = EVM_CHAIN_REGISTRY.find((item) => item.key === chain.chainKey);
  const { addLog } = useTaskLog();

  const [mode, setMode] = useState("native");
  const [tokenAddress, setTokenAddress] = useState("");
  const [addressesText, setAddressesText] = useState("");
  const [concurrency, setConcurrency] = useState(8);

  const readToken = async (functionName, args = []) => {
    const operation = await startAccountInspection({
      endpoint: chain.rpc,
      expectedNetwork: String(chainConfig?.chainId ?? ""),
      method: "contract_call",
      to: tokenAddress,
      abi: ERC20_ABI_JSON,
      functionName,
      args,
    });
    const completed = await waitForOperation(operation);
    return completed.result?.value;
  };

  const task = useStagedTask({
    parsePreview: (input) => {
      const items = parseLineItems(input).map((address, idx) => ({
        task: address,
        address,
        index: idx + 1,
        valid: ethers.isAddress(address),
      }));
      const valid = items.filter((item) => item.valid).length;
      return { total: items.length, valid, invalid: items.length - valid, items };
    },
    runCheck: async () => {
      if (mode === "native") {
        const operation = await startAccountInspection({
          endpoint: chain.rpc,
          expectedNetwork: String(chainConfig?.chainId ?? ""),
          method: "chain_id",
        });
        const completed = await waitForOperation(operation);
        return { chainId: completed.result?.value, blockNumber: null, rpcUrl: chain.rpc, tokenMeta: null };
      }
      const chainOperation = await startAccountInspection({
        endpoint: chain.rpc,
        expectedNetwork: String(chainConfig?.chainId ?? ""),
        method: "chain_id",
      });
      const [chainResult, symbol, decimals] = await Promise.all([
        waitForOperation(chainOperation),
        readToken("symbol").catch(() => "ERC20"),
        readToken("decimals").catch(() => "18"),
      ]);
      return {
        chainId: chainResult.result?.value,
        blockNumber: null,
        rpcUrl: chain.rpc,
        tokenMeta: { symbol, decimals: Number(decimals) },
      };
    },
    buildWorker: (ctx) => {
      const { tokenSymbol, tokenDecimals, chainSymbol } = ctx;
      return async (item) => {
        if (!item.valid) {
          throw new Error(text.invalidAddress);
        }
        if (ctx.mode === "native") {
          const operation = await startAccountInspection({
            endpoint: chain.rpc,
            expectedNetwork: String(chainConfig?.chainId ?? ""),
            address: item.address,
            method: "balance",
          });
          const completed = await waitForOperation(operation);
          return `${formatNativeUnits(completed.result?.value)} ${chainSymbol || chainConfig?.symbol || ""}`.trim();
        }
        const raw = await readToken("balanceOf", [item.address]);
        return `${ethers.formatUnits(raw || "0", tokenDecimals)} ${tokenSymbol}`;
      };
    },
    defaultConcurrency: 8,
  });

  const handlePreview = async () => {
    if (!parseLineItems(addressesText).length) {
      message.warning(text.noAddressForPreview);
      return;
    }
    const data = await task.preview(addressesText);
    addLog({
      level: "info",
      category: LOG_CATEGORY.BATCH_BALANCE,
      message: text.logPreview,
      meta: { chainKey: chain.chainKey, total: data.total, valid: data.valid },
    });
  };

  const handleRunCheck = async () => {
    if (!task.previewData?.total) {
      message.warning(text.noAddressForRun);
      return;
    }
    if (mode === "erc20" && !ethers.isAddress(tokenAddress)) {
      message.error(text.invalidErc20Address);
      return;
    }
    try {
      const data = await task.runCheck();
      addLog({
        level: "success",
        category: LOG_CATEGORY.BATCH_BALANCE,
        message: text.logRunSuccess,
        meta: { chainKey: chain.chainKey, chainId: data.chainId },
      });
      message.success(text.runPassed);
    } catch (error) {
      addLog({
        level: "error",
        category: LOG_CATEGORY.BATCH_BALANCE,
        message: text.logRunError,
        meta: { chainKey: chain.chainKey, error: error?.message || "unknown" },
      });
      message.error(error?.message || text.runFailed);
    }
  };

  const handleApply = async () => {
    try {
      const items = task.previewData?.items ?? [];
      if (mode === "native") {
        const result = await task.apply({ items, mode, chainSymbol: chainConfig?.symbol }, concurrency);
        addLog({
          level: result.failed ? "warning" : "success",
          category: LOG_CATEGORY.BATCH_BALANCE,
          message: text.logApplySuccess,
          meta: { chainKey: chain.chainKey, success: result.success, failed: result.failed },
        });
        message.success(text.queryDone);
        return;
      }
      const tokenMeta = task.runCheckData?.tokenMeta || { symbol: "ERC20", decimals: 18 };

      const result = await task.apply(
        {
          items,
          mode,
          tokenSymbol: tokenMeta.symbol,
          tokenDecimals: tokenMeta.decimals,
          chainSymbol: chainConfig?.symbol,
        },
        concurrency
      );

      addLog({
        level: result.failed ? "warning" : "success",
        category: LOG_CATEGORY.BATCH_BALANCE,
        message: text.logApplySuccess,
        meta: { chainKey: chain.chainKey, success: result.success, failed: result.failed },
      });
      message.success(text.queryDone);
    } catch (error) {
      addLog({
        level: "error",
        category: LOG_CATEGORY.BATCH_BALANCE,
        message: text.logApplyError,
        meta: { chainKey: chain.chainKey, error: error?.message || "unknown" },
      });
      message.error(error?.message || text.queryFailed);
    }
  };

  const handleExport = () => {
    if (!task.rows.length) {
      message.warning(text.noExportResult);
      return;
    }
    downloadCsv("batch-balance-results.csv", [
      ["#", text.address, text.status, text.result, text.error],
      ...task.rows.map((row) => [row.index, row.task, row.status, row.output, row.error]),
    ]);
  };

  const configSlot = (
    <>
      <p className="m-0 text-xs text-muted-foreground">{text.flow}</p>
      <ChainRpcSelector {...chain} />
      <div className="grid grid-cols-1 gap-3 md:grid-cols-3">
        <div className="space-y-2">
          <Text strong>{text.assetType}</Text>
          <Radio.Group value={mode} onChange={(e) => setMode(e.target.value)} optionType="button">
            <Radio.Button value="native">{text.native}</Radio.Button>
            <Radio.Button value="erc20">ERC20</Radio.Button>
          </Radio.Group>
        </div>
        <div className="space-y-2">
          <Text strong>{text.concurrency}</Text>
          <InputNumber
            className="!w-full"
            min={1}
            max={30}
            value={concurrency}
            onChange={(value) => setConcurrency(value || 1)}
          />
        </div>
        {mode === "erc20" && (
          <div className="space-y-2 md:col-span-3">
            <Text strong>{text.erc20Address}</Text>
            <Input value={tokenAddress} onChange={(e) => setTokenAddress(e.target.value)} />
          </div>
        )}
      </div>
      <Input.TextArea
        rows={6}
        value={addressesText}
        onChange={(e) => setAddressesText(e.target.value)}
        placeholder={text.addressPlaceholder}
      />
    </>
  );

  return (
    <BatchTaskWorkbench
      task={task}
      title={text.title}
      previewText={text.preview}
      runText={text.runCheck}
      applyText={text.apply}
      onPreview={handlePreview}
      onRun={handleRunCheck}
      onApply={handleApply}
      onExport={handleExport}
      configSlot={configSlot}
    />
  );
}
