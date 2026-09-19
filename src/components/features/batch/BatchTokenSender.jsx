import { useState } from "react";
import { Alert, Input, Radio, Typography, message } from "antd";
import { ethers } from "ethers";
import { ERC20_MIN_ABI } from "../../../config/abis";
import { LOG_CATEGORY } from "../../../config/categories.js";
import { useChainRpc } from "../../../hooks/useChainRpc.js";
import { useSensitiveInput } from "../../../hooks/useSensitiveInput.js";
import { useStagedTask } from "../../../hooks/useStagedTask.js";
import { useTaskLog } from "../../../state/TaskLogContext";
import { useI18n } from "../../../lib/i18n.jsx";
import { rpcRead, sendEvmTransaction, startAccountInspection, waitForOperation } from "../../../native/client.js";
import { downloadCsv, parseLineItems } from "../../../utils/taskRunner";
import BatchTaskWorkbench from "../../shared/BatchTaskWorkbench.jsx";
import ChainRpcSelector from "../../shared/ChainRpcSelector.jsx";
import SensitiveField from "../../shared/SensitiveField.jsx";

const { Text } = Typography;

const TEXT = {
  zh: {
    title: "批量转账",
    preview: "预览任务",
    runCheck: "运行检查",
    apply: "执行转账",
    highRisk: "高风险：执行转账将真实发送链上交易，请确认运行检查已通过。",
    senderPrivateKey: "发送方私钥",
    assetType: "资产类型",
    native: "原生币",
    erc20ContractAddress: "ERC20 合约地址",
    recipientsPlaceholder: "每行格式: 地址,金额\n例如: 0xabc...,0.01",
    txHash: "交易哈希",
    input: "输入",
    status: "状态",
    result: "结果",
    error: "错误",
    missingPrivateKey: "请输入发送方私钥",
    invalidErc20Address: "请输入有效 ERC20 合约地址",
    invalidInput: "输入格式无效",
    noRecipientsForPreview: "请填写接收地址与金额",
    noRecipientsForRun: "请先输入接收任务",
    runPassed: "运行检查通过，可执行转账",
    runFailed: "运行检查失败",
    transferDone: "转账执行完成",
    transferFailed: "转账执行失败",
    noExportResult: "暂无可导出结果",
    logRunError: "批量转账 Run 检查失败",
    logApplySuccess: "批量转账 Apply 完成",
    logApplyError: "批量转账 Apply 失败",
  },
  en: {
    title: "Batch Transfer",
    preview: "Preview tasks",
    runCheck: "Run check",
    apply: "Transfer",
    highRisk: "High risk: transfers will send real on-chain transactions. Confirm the run check has passed.",
    senderPrivateKey: "Sender private key",
    assetType: "Asset type",
    native: "Native",
    erc20ContractAddress: "ERC20 contract address",
    recipientsPlaceholder: "Format per line: address,amount\nExample: 0xabc...,0.01",
    txHash: "Transaction hash",
    input: "Input",
    status: "Status",
    result: "Result",
    error: "Error",
    missingPrivateKey: "Enter the sender private key",
    invalidErc20Address: "Enter a valid ERC20 contract address",
    invalidInput: "Invalid input format",
    noRecipientsForPreview: "Enter recipient addresses and amounts",
    noRecipientsForRun: "Enter recipient tasks first",
    runPassed: "Run check passed. Ready to transfer",
    runFailed: "Run check failed",
    transferDone: "Transfer completed",
    transferFailed: "Transfer failed",
    noExportResult: "No results to export",
    logRunError: "Batch transfer run check failed",
    logApplySuccess: "Batch transfer apply completed",
    logApplyError: "Batch transfer apply failed",
  },
};

function parseRecipients(text) {
  return parseLineItems(text).map((line, index) => {
    const normalized = line.replace(/\s+/g, ",");
    const [address, amount] = normalized.split(",").map((part) => (part || "").trim());
    return { row: index + 1, address, amount, raw: line };
  });
}

export default function BatchTokenSender() {
  const { locale } = useI18n();
  const text = TEXT[locale] ?? TEXT.zh;
  const chain = useChainRpc();
  const { addLog } = useTaskLog();
  const privateKey = useSensitiveInput();

  const [assetType, setAssetType] = useState("native");
  const [tokenAddress, setTokenAddress] = useState("");
  const [recipientsText, setRecipientsText] = useState("");

  const task = useStagedTask({
    parsePreview: (input) => {
      const items = parseRecipients(input).map((item) => ({
        ...item,
        task: item.raw,
        valid:
          ethers.isAddress(item.address) &&
          !!item.amount &&
          Number(item.amount) > 0 &&
          !Number.isNaN(Number(item.amount)),
      }));
      const valid = items.filter((item) => item.valid).length;
      return { total: items.length, valid, invalid: items.length - valid, items };
    },
    runCheck: async () => {
      const currentPrivateKey = privateKey.value.trim();
      if (!currentPrivateKey) {
        throw new Error(text.missingPrivateKey);
      }
      if (assetType === "erc20" && !ethers.isAddress(tokenAddress)) {
        throw new Error(text.invalidErc20Address);
      }
      const sender = new ethers.Wallet(currentPrivateKey);
      const senderAddress = await sender.getAddress();
      const nativeOperation = await startAccountInspection({ endpoint: chain.rpc, address: senderAddress, method: "balance" });
      const nativeBalance = (await waitForOperation(nativeOperation)).result?.value || "0";

      let tokenMeta = null;
      if (assetType === "erc20") {
        const readToken = (functionName, args = []) => startAccountInspection({ endpoint: chain.rpc, method: "contract_call", to: tokenAddress, abi: JSON.stringify(ERC20_MIN_ABI), functionName, args }).then(waitForOperation);
        const [symbolResult, decimalsResult, tokenBalanceResult] = await Promise.all([
          readToken("symbol").catch(() => ({ result: { value: "ERC20" } })),
          readToken("decimals").catch(() => ({ result: { value: "18" } })),
          readToken("balanceOf", [senderAddress]).catch(() => ({ result: { value: "0" } })),
        ]);
        const symbol = symbolResult.result?.value || "ERC20";
        const decimals = Number(decimalsResult.result?.value || 18);
        const tokenBalance = tokenBalanceResult.result?.value || "0";
        tokenMeta = {
          symbol,
          decimals,
          balance: ethers.formatUnits(tokenBalance, decimals),
        };
      }

      return {
        chainId: null,
        blockNumber: null,
        senderAddress,
        nativeBalance: ethers.formatEther(nativeBalance),
        tokenMeta,
      };
    },
    buildWorker: (ctx) => {
      const { sender, symbol, decimals, signingKey, tokenAddress } = ctx;
      return async (item) => {
        if (!item.valid) {
          throw new Error(text.invalidInput);
        }
        const amount = ethers.parseUnits(item.amount, decimals);
        if (ctx.assetType === "native") {
          const chainId = Number(BigInt(await rpcRead({ endpoint: chain.rpc, method: "eth_chainId" })));
          const nonce = Number(BigInt(await rpcRead({ endpoint: chain.rpc, method: "eth_getTransactionCount", params: [sender.address, "pending"] })));
          const gasLimit = Number(BigInt(await rpcRead({ endpoint: chain.rpc, method: "eth_estimateGas", params: [{ from: sender.address, to: item.address, value: `0x${amount.toString(16)}` }] })));
          const txHash = await sendEvmTransaction({ endpoint: chain.rpc, privateKey: signingKey, chainId, nonce, gasLimit, to: item.address, value: `0x${amount.toString(16)}`, input: "0x" });
          return { text: `${item.amount} ${symbol}`, data: { txHash } };
        }
        const input = new ethers.Interface(ERC20_MIN_ABI).encodeFunctionData("transfer", [item.address, amount]);
        const chainId = Number(BigInt(await rpcRead({ endpoint: chain.rpc, method: "eth_chainId" })));
        const nonce = Number(BigInt(await rpcRead({ endpoint: chain.rpc, method: "eth_getTransactionCount", params: [sender.address, "pending"] })));
        const gasLimit = Number(BigInt(await rpcRead({ endpoint: chain.rpc, method: "eth_estimateGas", params: [{ from: sender.address, to: tokenAddress, data: input }] })));
        const txHash = await sendEvmTransaction({ endpoint: chain.rpc, privateKey: signingKey, chainId, nonce, gasLimit, to: tokenAddress, value: "0x0", input });
        return { text: `${item.amount} ${symbol}`, data: { txHash } };
      };
    },
    defaultConcurrency: 1,
  });

  const handlePreview = async () => {
    if (!parseRecipients(recipientsText).length) {
      message.warning(text.noRecipientsForPreview);
      return;
    }
    await task.preview(recipientsText);
  };

  const handleRunCheck = async () => {
    if (!task.previewData?.total) {
      message.warning(text.noRecipientsForRun);
      return;
    }
    try {
      await task.runCheck();
      message.success(text.runPassed);
    } catch (error) {
      addLog({
        level: "error",
        category: LOG_CATEGORY.BATCH_TRANSFER,
        message: text.logRunError,
        meta: { chainKey: chain.chainKey, error: error?.message || "unknown" },
      });
      message.error(error?.message || text.runFailed);
    }
  };

  const handleApply = async () => {
    try {
      const items = task.previewData?.items ?? [];
      // 私钥仅在执行瞬间取出一次，取后即从内存清除。
      const signingKey = privateKey.getOnce();
      const sender = { address: task.runCheckData?.senderAddress };

      let symbol = "ETH";
      let decimals = 18;
      if (assetType === "erc20") {
        symbol = task.runCheckData?.tokenMeta?.symbol || "ERC20";
        decimals = task.runCheckData?.tokenMeta?.decimals || 18;
      }

      const result = await task.apply(
        { items, assetType, sender, tokenAddress, symbol, decimals, signingKey },
        1
      );

      addLog({
        level: result.failed ? "warning" : "success",
        category: LOG_CATEGORY.BATCH_TRANSFER,
        message: text.logApplySuccess,
        meta: { chainKey: chain.chainKey, success: result.success, failed: result.failed },
      });
      message.success(text.transferDone);
    } catch (error) {
      addLog({
        level: "error",
        category: LOG_CATEGORY.BATCH_TRANSFER,
        message: text.logApplyError,
        meta: { chainKey: chain.chainKey, error: error?.message || "unknown" },
      });
      message.error(error?.message || text.transferFailed);
    }
  };

  const handleExport = () => {
    if (!task.rows.length) {
      message.warning(text.noExportResult);
      return;
    }
    downloadCsv("batch-transfer-results.csv", [
      ["#", text.input, text.status, text.result, text.error, text.txHash],
      ...task.rows.map((row) => [row.index, row.task, row.status, row.output, row.error, row.txHash || ""]),
    ]);
  };

  const configSlot = (
    <>
      <Alert
        type="warning"
        showIcon
        banner
        title={text.highRisk}
      />
      <ChainRpcSelector {...chain} />
      <SensitiveField {...privateKey} label={text.senderPrivateKey} showWarning={false} />
      <div className="grid grid-cols-1 gap-3 md:grid-cols-3">
        <div className="space-y-2">
          <Text strong>{text.assetType}</Text>
          <Radio.Group value={assetType} onChange={(e) => setAssetType(e.target.value)} optionType="button">
            <Radio.Button value="native">{text.native}</Radio.Button>
            <Radio.Button value="erc20">ERC20</Radio.Button>
          </Radio.Group>
        </div>
        {assetType === "erc20" && (
          <div className="space-y-2 md:col-span-2">
            <Text strong>{text.erc20ContractAddress}</Text>
            <Input value={tokenAddress} onChange={(e) => setTokenAddress(e.target.value)} />
          </div>
        )}
      </div>
      <Input.TextArea
        rows={8}
        value={recipientsText}
        onChange={(e) => setRecipientsText(e.target.value)}
        placeholder={text.recipientsPlaceholder}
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
      applyDanger
      onPreview={handlePreview}
      onRun={handleRunCheck}
      onApply={handleApply}
      onExport={handleExport}
      configSlot={configSlot}
      extraColumns={[{ title: text.txHash, dataIndex: "txHash", key: "txHash", ellipsis: true }]}
    />
  );
}
