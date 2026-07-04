import { useState } from "react";
import { Alert, Button, Card, Space, message } from "antd";
import { ethers } from "ethers";
import { createJsonRpcProvider, probeProvider } from "../../../../services/evm/providerFactory";
import { createSigner } from "../../../../services/evm/signerFactory.js";
import { getWriteContract } from "../../../../services/evm/contractService.js";
import { ERC20_MIN_ABI } from "../../../../config/abis.js";
import { LOG_CATEGORY } from "../../../../config/categories.js";
import { useChainRpc } from "../../../../hooks/useChainRpc.js";
import { useSensitiveInput } from "../../../../hooks/useSensitiveInput.js";
import { useTaskLog } from "../../../../state/TaskLogContext";
import { useI18n } from "../../../../lib/i18n.jsx";
import ChainRpcSelector from "../../../shared/ChainRpcSelector.jsx";
import SensitiveField from "../../../shared/SensitiveField.jsx";
import TaskResultTable from "../../../shared/TaskResultTable";

const TEXT = {
  zh: {
    title: "ERC20 代币归集",
    warningTitle: "高风险操作",
    warningDescription:
      "归集会逐行使用私钥发起真实链上交易。结果表和日志只记录代币地址，不记录私钥。",
    mainPrivateKey: "主钱包私钥",
    tokenData: "代币地址及私钥",
    tokenDataPlaceholder: "每行格式: 代币地址,钱包私钥",
    startButton: "开始归集",
    txHash: "交易哈希",
    missingMainPrivateKey: "请输入主钱包私钥",
    missingTokenData: "请输入代币地址及对应钱包私钥",
    startLog: "开始 ERC20 归集任务",
    invalidTokenAddress: "代币地址无效",
    zeroBalance: "余额为 0",
    aggregateFailed: "归集失败",
    completedLog: "ERC20 归集任务完成",
    failedLog: "ERC20 归集任务失败",
    completedMessage: "归集任务执行完成",
  },
  en: {
    title: "ERC20 Token Aggregator",
    warningTitle: "High-Risk Operation",
    warningDescription:
      "Aggregation uses private keys line by line to send real on-chain transactions. The result table and logs only record token addresses, never private keys.",
    mainPrivateKey: "Main Wallet Private Key",
    tokenData: "Token Addresses and Private Keys",
    tokenDataPlaceholder: "Format per line: token address,wallet private key",
    startButton: "Start Aggregation",
    txHash: "Tx Hash",
    missingMainPrivateKey: "Enter the main wallet private key",
    missingTokenData: "Enter token addresses and the corresponding wallet private keys",
    startLog: "Started ERC20 aggregation task",
    invalidTokenAddress: "Invalid token address",
    zeroBalance: "Balance is 0",
    aggregateFailed: "Aggregation failed",
    completedLog: "ERC20 aggregation task completed",
    failedLog: "ERC20 aggregation task failed",
    completedMessage: "Aggregation task completed",
  },
};

export default function Erc20Aggregator() {
  const { locale } = useI18n();
  const text = TEXT[locale] || TEXT.zh;
  const chain = useChainRpc();
  const mainPrivateKey = useSensitiveInput();
  const tokenData = useSensitiveInput();
  const { addLog } = useTaskLog();
  const [loading, setLoading] = useState(false);
  const [rows, setRows] = useState([]);

  const parseTokenList = () =>
    tokenData.value
      .split("\n")
      .map((line) => line.trim())
      .filter(Boolean)
      .map((line, idx) => {
        const [tokenAddress, privateKey] = line.split(",").map((item) => item.trim());
        return { tokenAddress, privateKey, index: idx + 1 };
      });

  const handleAggregate = async () => {
    if (!mainPrivateKey.value) {
      message.error(text.missingMainPrivateKey);
      return;
    }
    if (!tokenData.value.trim()) {
      message.error(text.missingTokenData);
      return;
    }

    setLoading(true);
    setRows([]);
    addLog({
      level: "info",
      category: LOG_CATEGORY.ERC20_AGGREGATE,
      message: text.startLog,
      meta: { chainKey: chain.chainKey },
    });

    try {
      const { provider } = createJsonRpcProvider(chain.chainKey, chain.rpc, true);
      await probeProvider(provider);
      const mainWallet = createSigner(chain.chainKey, mainPrivateKey.getOnce(), chain.rpc);
      const tokenList = parseTokenList();

      const taskRows = [];
      for (const item of tokenList) {
        try {
          if (!ethers.isAddress(item.tokenAddress)) {
            taskRows.push({
              index: item.index,
              task: item.tokenAddress || "-",
              status: "failed",
              output: "",
              error: text.invalidTokenAddress,
            });
            continue;
          }
          const wallet = createSigner(chain.chainKey, item.privateKey, chain.rpc);
          const contract = getWriteContract(item.tokenAddress, ERC20_MIN_ABI, wallet);
          const [balance, decimals, symbol] = await Promise.all([
            contract.balanceOf(wallet.address),
            contract.decimals().catch(() => 18),
            contract.symbol().catch(() => "ERC20"),
          ]);
          if (balance <= 0n) {
            taskRows.push({
              index: item.index,
              task: item.tokenAddress,
              status: "failed",
              output: "",
              error: text.zeroBalance,
            });
            continue;
          }
          const tx = await contract.transfer(mainWallet.address, balance);
          await tx.wait();
          taskRows.push({
            index: item.index,
            task: item.tokenAddress,
            status: "success",
            output: `${ethers.formatUnits(balance, Number(decimals))} ${symbol}`,
            error: "",
            txHash: tx.hash,
          });
        } catch (error) {
          taskRows.push({
            index: item.index,
            task: item.tokenAddress || "-",
            status: "failed",
            output: "",
            error: error?.message || text.aggregateFailed,
          });
        }
      }

      tokenData.clear();
      setRows(taskRows);
      const failedCount = taskRows.filter((item) => item.status === "failed").length;
      addLog({
        level: failedCount ? "warning" : "success",
        category: LOG_CATEGORY.ERC20_AGGREGATE,
        message: text.completedLog,
        meta: { chainKey: chain.chainKey, total: taskRows.length, failed: failedCount },
      });
      message.success(text.completedMessage);
    } catch (error) {
      addLog({
        level: "error",
        category: LOG_CATEGORY.ERC20_AGGREGATE,
        message: text.failedLog,
        meta: { chainKey: chain.chainKey, error: error?.message || "unknown" },
      });
      message.error(error?.message || text.aggregateFailed);
    } finally {
      setLoading(false);
    }
  };

  return (
    <Card title={text.title}>
      <Space orientation="vertical" size="middle" style={{ width: "100%" }}>
        <Alert
          title={text.warningTitle}
          description={text.warningDescription}
          type="warning"
          showIcon
        />

        <ChainRpcSelector {...chain} disabled={loading} />
        <SensitiveField {...mainPrivateKey} label={text.mainPrivateKey} showWarning={false} />
        <SensitiveField
          {...tokenData}
          label={text.tokenData}
          placeholder={text.tokenDataPlaceholder}
          multiline
          showWarning={false}
        />

        <Button type="primary" onClick={handleAggregate} loading={loading}>
          {text.startButton}
        </Button>

        <TaskResultTable
          rows={rows}
          loading={loading}
          extraColumns={[
            { title: text.txHash, dataIndex: "txHash", key: "txHash", ellipsis: true },
          ]}
        />
      </Space>
    </Card>
  );
}
