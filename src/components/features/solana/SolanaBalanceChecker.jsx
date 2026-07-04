import { useState } from "react";
import { Input, InputNumber, Radio, Typography, message } from "antd";
import { LOG_CATEGORY } from "../../../config/categories.js";
import { useSolanaCluster } from "../../../hooks/useSolanaCluster.js";
import { useStagedTask } from "../../../hooks/useStagedTask.js";
import { useTaskLog } from "../../../state/TaskLogContext";
import { useI18n } from "../../../lib/i18n.jsx";
import { createSolanaConnection, probeSolanaConnection } from "../../../services/solana/providerFactory";
import {
  resolveMintMeta,
  resolveSolBalance,
  resolveSplBalance,
  toPublicKey,
} from "../../../services/solana/balanceService";
import { downloadCsv, parseLineItems } from "../../../utils/taskRunner";
import BatchTaskWorkbench from "../../shared/BatchTaskWorkbench.jsx";
import ChainRpcSelector from "../../shared/ChainRpcSelector.jsx";

const { Text } = Typography;

const TEXT = {
  zh: {
    title: "Solana 余额查询",
    flow: "流程：预览 → 运行检查 → 执行查询",
    network: "网络",
    assetType: "资产类型",
    concurrency: "并发数",
    splMintAddress: "SPL Mint 地址",
    mintPlaceholder: "例如: So11111111111111111111111111111111111111112",
    addressPlaceholder: "每行一个 Solana 地址",
    preview: "预览输入",
    runCheck: "运行检查",
    apply: "执行查询",
    extra: "补充信息",
    address: "地址",
    status: "状态",
    result: "结果",
    error: "错误",
    invalidSplMint: "请输入有效 SPL Mint 地址",
    invalidAddress: "地址格式无效",
    accounts: (count) => `${count} 个账户`,
    noAddressForPreview: "请至少输入一个地址",
    noAddressForRun: "请先输入地址",
    runPassed: "运行检查通过，可执行查询",
    runFailed: "运行检查失败",
    queryDone: "查询执行完成",
    queryFailed: "查询执行失败",
    noExportResult: "没有可导出的结果",
    logRunSuccess: "Solana 余额查询 Run 检查通过",
    logRunError: "Solana 余额查询 Run 检查失败",
    logApplySuccess: "Solana 批量余额 Apply 执行完成",
    logApplyError: "Solana 批量余额 Apply 执行失败",
  },
  en: {
    title: "Solana Balance Checker",
    flow: "Flow: Preview -> Run check -> Query",
    network: "Network",
    assetType: "Asset type",
    concurrency: "Concurrency",
    splMintAddress: "SPL Mint address",
    mintPlaceholder: "Example: So11111111111111111111111111111111111111112",
    addressPlaceholder: "One Solana address per line",
    preview: "Preview input",
    runCheck: "Run check",
    apply: "Query",
    extra: "Extra",
    address: "Address",
    status: "Status",
    result: "Result",
    error: "Error",
    invalidSplMint: "Enter a valid SPL Mint address",
    invalidAddress: "Invalid address format",
    accounts: (count) => `${count} account${count === 1 ? "" : "s"}`,
    noAddressForPreview: "Enter at least one address",
    noAddressForRun: "Enter addresses first",
    runPassed: "Run check passed. Ready to query",
    runFailed: "Run check failed",
    queryDone: "Query completed",
    queryFailed: "Query failed",
    noExportResult: "No results to export",
    logRunSuccess: "Solana balance run check passed",
    logRunError: "Solana balance run check failed",
    logApplySuccess: "Solana batch balance apply completed",
    logApplyError: "Solana batch balance apply failed",
  },
};

export default function SolanaBalanceChecker() {
  const { locale } = useI18n();
  const text = TEXT[locale] ?? TEXT.zh;
  const cluster = useSolanaCluster();
  const { addLog } = useTaskLog();

  const [mode, setMode] = useState("sol");
  const [mintAddress, setMintAddress] = useState("");
  const [addressesText, setAddressesText] = useState("");
  const [concurrency, setConcurrency] = useState(8);

  const task = useStagedTask({
    parsePreview: (input) => {
      const items = parseLineItems(input).map((address, idx) => ({
        task: address,
        address,
        index: idx + 1,
        valid: !!toPublicKey(address),
      }));
      const valid = items.filter((item) => item.valid).length;
      return { total: items.length, valid, invalid: items.length - valid, items };
    },
    runCheck: async () => {
      let mintPublicKey = null;
      if (mode === "spl") {
        mintPublicKey = toPublicKey(mintAddress);
        if (!mintPublicKey) {
          throw new Error(text.invalidSplMint);
        }
      }
      const { connection, rpcUrl, cluster: clusterInfo } = createSolanaConnection(
        cluster.clusterKey,
        cluster.rpc,
        true
      );
      const probe = await probeSolanaConnection(connection);
      let mintMeta = null;
      if (mode === "spl") {
        mintMeta = await resolveMintMeta(connection, mintPublicKey);
      }
      return {
        slot: probe.slot,
        blockhash: probe.blockhash,
        rpcUrl,
        cluster: clusterInfo.cluster,
        clusterName: clusterInfo.name,
        mintMeta,
      };
    },
    buildWorker: (ctx) => {
      const { connection, mintPublicKey, tokenDecimals, tokenSymbol } = ctx;
      return async (item) => {
        if (!item.valid) {
          throw new Error(text.invalidAddress);
        }
        const ownerPublicKey = toPublicKey(item.address);
        if (ctx.mode === "sol") {
          const { lamports, formatted } = await resolveSolBalance(connection, ownerPublicKey);
          return { text: `${formatted} SOL`, data: { extra: `${lamports} lamports` } };
        }
        const tokenBalance = await resolveSplBalance(connection, ownerPublicKey, mintPublicKey, tokenDecimals);
        return {
          text: `${tokenBalance.formatted} ${tokenSymbol}`,
          data: { extra: text.accounts(tokenBalance.accountCount) },
        };
      };
    },
    defaultConcurrency: 8,
  });

  const handlePreview = async () => {
    if (!parseLineItems(addressesText).length) {
      message.warning(text.noAddressForPreview);
      return;
    }
    await task.preview(addressesText);
  };

  const handleRunCheck = async () => {
    if (!task.previewData?.total) {
      message.warning(text.noAddressForRun);
      return;
    }
    try {
      await task.runCheck();
      addLog({
        level: "success",
        category: LOG_CATEGORY.SOLANA_BALANCE,
        message: text.logRunSuccess,
        meta: { clusterKey: cluster.clusterKey, mode },
      });
      message.success(text.runPassed);
    } catch (error) {
      addLog({
        level: "error",
        category: LOG_CATEGORY.SOLANA_BALANCE,
        message: text.logRunError,
        meta: { clusterKey: cluster.clusterKey, error: error?.message || "unknown" },
      });
      message.error(error?.message || text.runFailed);
    }
  };

  const handleApply = async () => {
    try {
      const items = task.previewData?.items ?? [];
      const { connection } = createSolanaConnection(cluster.clusterKey, cluster.rpc, true);

      let mintPublicKey = null;
      let tokenDecimals = 0;
      let tokenSymbol = "SPL";
      if (mode === "spl") {
        mintPublicKey = toPublicKey(mintAddress);
        if (!mintPublicKey) {
          message.error(text.invalidSplMint);
          return;
        }
        const mintMeta = await resolveMintMeta(connection, mintPublicKey);
        tokenDecimals = mintMeta.decimals;
        tokenSymbol = `SPL(${mintMeta.programType})`;
      }

      const result = await task.apply(
        { items, mode, connection, mintPublicKey, tokenDecimals, tokenSymbol },
        concurrency
      );

      addLog({
        level: result.failed ? "warning" : "success",
        category: LOG_CATEGORY.SOLANA_BALANCE,
        message: text.logApplySuccess,
        meta: { clusterKey: cluster.clusterKey, mode, success: result.success, failed: result.failed },
      });
      message.success(text.queryDone);
    } catch (error) {
      addLog({
        level: "error",
        category: LOG_CATEGORY.SOLANA_BALANCE,
        message: text.logApplyError,
        meta: { clusterKey: cluster.clusterKey, error: error?.message || "unknown" },
      });
      message.error(error?.message || text.queryFailed);
    }
  };

  const handleExport = () => {
    if (!task.rows.length) {
      message.warning(text.noExportResult);
      return;
    }
    downloadCsv("solana-balance-results.csv", [
      ["#", text.address, text.status, text.result, text.extra, text.error],
      ...task.rows.map((row) => [row.index, row.task, row.status, row.output, row.extra || "", row.error]),
    ]);
  };

  const configSlot = (
    <>
      <p className="m-0 text-xs text-muted-foreground">{text.flow}</p>
      <ChainRpcSelector
        chainKey={cluster.clusterKey}
        rpc={cluster.rpc}
        chainOptions={cluster.clusterOptions}
        onChangeChain={cluster.onChangeCluster}
        onChangeRpc={cluster.onChangeRpc}
        chainLabel={text.network}
      />
      <div className="grid grid-cols-1 gap-3 md:grid-cols-3">
        <div className="space-y-2">
          <Text strong>{text.assetType}</Text>
          <Radio.Group value={mode} onChange={(e) => setMode(e.target.value)} optionType="button">
            <Radio.Button value="sol">SOL</Radio.Button>
            <Radio.Button value="spl">SPL</Radio.Button>
          </Radio.Group>
        </div>
        <div className="space-y-2">
          <Text strong>{text.concurrency}</Text>
          <InputNumber
            className="!w-full"
            min={1}
            max={20}
            value={concurrency}
            onChange={(value) => setConcurrency(value || 1)}
          />
        </div>
        {mode === "spl" && (
          <div className="space-y-2 md:col-span-3">
            <Text strong>{text.splMintAddress}</Text>
            <Input
              value={mintAddress}
              onChange={(e) => setMintAddress(e.target.value)}
              placeholder={text.mintPlaceholder}
            />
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
      extraColumns={[{ title: text.extra, dataIndex: "extra", key: "extra", width: 160, ellipsis: true }]}
    />
  );
}
