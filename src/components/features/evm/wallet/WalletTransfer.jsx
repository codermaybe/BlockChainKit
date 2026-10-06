import { useState } from "react";
import { ethers } from "ethers";
import { Alert, Button, Card, Input, Space, Typography, message } from "antd";
import { SendOutlined } from "@ant-design/icons";
import { rpcRead, sendEvmTransaction, startAccountInspection, waitForOperation, waitForTransactionReceipt } from "../../../../native/client.js";
import { LOG_CATEGORY } from "../../../../config/categories.js";
import { useChainRpc } from "../../../../hooks/useChainRpc.js";
import { useSensitiveInput } from "../../../../hooks/useSensitiveInput.js";
import { useI18n } from "../../../../lib/i18n.jsx";
import { useTaskLog } from "../../../../state/TaskLogContext";
import ChainRpcSelector from "../../../shared/ChainRpcSelector.jsx";
import SensitiveField from "../../../shared/SensitiveField.jsx";

const { Text } = Typography;

const TEXT = {
  zh: {
    invalidPrivateKey: "请输入有效私钥",
    invalidTargetAddress: "请输入有效目标地址",
    invalidAmount: "请输入有效数量",
    logStart: "开始转账",
    insufficientBalance: "账户余额不足",
    processing: "交易处理中...",
    success: "转账成功",
    failed: "转账失败",
    title: "以太坊转账",
    riskTitle: "高风险操作",
    riskDescription: "转账会发起真实链上交易。请确认链、RPC、目标地址和金额后再执行，建议先小额测试。",
    privateKey: "私钥",
    targetPlaceholder: "目标地址 (0x...)",
    amountPlaceholder: "转账数量 (ETH)",
    transferring: "转账中...",
    submit: "发起转账",
    txHash: "交易哈希",
    pending: "交易已提交，结果待确认。请保留交易哈希并查询回执。",
  },
  en: {
    invalidPrivateKey: "Enter a valid private key",
    invalidTargetAddress: "Enter a valid recipient address",
    invalidAmount: "Enter a valid amount",
    logStart: "Starting transfer",
    insufficientBalance: "Insufficient account balance",
    processing: "Transaction processing...",
    success: "Transfer successful",
    failed: "Transfer failed",
    title: "Ethereum Transfer",
    riskTitle: "High-risk Operation",
    riskDescription:
      "This will send a real on-chain transaction. Confirm the chain, RPC, recipient address, and amount before continuing. A small test transfer is recommended.",
    privateKey: "Private Key",
    targetPlaceholder: "Recipient address (0x...)",
    amountPlaceholder: "Transfer amount (ETH)",
    transferring: "Transferring...",
    submit: "Send Transfer",
    txHash: "Transaction Hash",
    pending: "Transaction submitted; confirmation is pending. Keep the hash and check its receipt.",
  },
};

export default function WalletTransfer() {
  const { locale } = useI18n();
  const text = TEXT[locale] ?? TEXT.zh;
  const chain = useChainRpc();
  const privateKey = useSensitiveInput();
  const { addLog } = useTaskLog();
  const [targetAddress, setTargetAddress] = useState("");
  const [amount, setAmount] = useState("");
  const [isLoading, setIsLoading] = useState(false);
  const [txHash, setTxHash] = useState("");
  const [txStatus, setTxStatus] = useState("");

  const validateInputs = () => {
    if (!privateKey.value || privateKey.value.length < 64) {
      message.error(text.invalidPrivateKey);
      return false;
    }
    if (!ethers.isAddress(targetAddress)) {
      message.error(text.invalidTargetAddress);
      return false;
    }
    if (!amount || Number.isNaN(Number(amount)) || Number(amount) <= 0) {
      message.error(text.invalidAmount);
      return false;
    }
    return true;
  };

  const handleTransfer = async () => {
    if (!validateInputs()) return;

    setIsLoading(true);
    setTxHash("");
    setTxStatus("");
    addLog({
      level: "info",
      category: LOG_CATEGORY.WALLET_TRANSFER,
      message: text.logStart,
      meta: { chainKey: chain.chainKey, targetAddress, amount },
    });

    try {
      const signingKey = privateKey.getOnce();
      const wallet = new ethers.Wallet(signingKey);

      const balanceOperation = await startAccountInspection({
        endpoint: chain.rpc,
        address: wallet.address,
        method: "balance",
      });
      const balanceRecord = await waitForOperation(balanceOperation);
      const balance = BigInt(balanceRecord.result?.value || "0");
      const amountWei = ethers.parseEther(amount);
      if (balance < amountWei) {
        throw new Error(text.insufficientBalance);
      }

      const chainIdHex = await rpcRead({ endpoint: chain.rpc, method: "eth_chainId" });
      const nonceHex = await rpcRead({ endpoint: chain.rpc, method: "eth_getTransactionCount", params: [wallet.address, "pending"] });
      const gasHex = await rpcRead({ endpoint: chain.rpc, method: "eth_estimateGas", params: [{ from: wallet.address, to: targetAddress, value: `0x${amountWei.toString(16)}` }] });
      const txHash = await sendEvmTransaction({
        endpoint: chain.rpc,
        privateKey: signingKey,
        chainId: Number(BigInt(chainIdHex)),
        nonce: Number(BigInt(nonceHex)),
        gasLimit: Number(BigInt(gasHex)),
        to: targetAddress,
        value: `0x${amountWei.toString(16)}`,
        input: "0x",
      });

      setTxHash(txHash);
      setTxStatus("pending");
      message.loading({ content: text.processing, key: "tx", duration: 0 });
      const outcome = await waitForTransactionReceipt({ endpoint: chain.rpc, txHash });
      setTxStatus(outcome.status);
      message.destroy("tx");
      if (outcome.status === "failed") throw new Error(text.failed);
      if (outcome.status === "pending") {
        addLog({ level: "warning", category: LOG_CATEGORY.WALLET_TRANSFER, message: text.pending, meta: { txHash } });
        message.warning(text.pending);
        return;
      }
      message.success(text.success);
      addLog({
        level: "success",
        category: LOG_CATEGORY.WALLET_TRANSFER,
        message: text.success,
        meta: { chainKey: chain.chainKey, txHash, amount, targetAddress },
      });
    } catch (error) {
      const errorMsg = error?.message || text.failed;
      addLog({
        level: "error",
        category: LOG_CATEGORY.WALLET_TRANSFER,
        message: text.failed,
        meta: { chainKey: chain.chainKey, error: errorMsg, targetAddress, amount },
      });
      message.error(`${text.failed}: ${errorMsg}`);
    } finally {
      message.destroy("tx");
      setIsLoading(false);
    }
  };

  return (
    <Card title={text.title}>
      <Space orientation="vertical" size="middle" style={{ width: "100%" }}>
        <Alert
          type="warning"
          showIcon
          title={text.riskTitle}
          description={text.riskDescription}
        />
        <ChainRpcSelector {...chain} disabled={isLoading} />
        <SensitiveField {...privateKey} label={text.privateKey} showWarning={false} />
        <Input
          placeholder={text.targetPlaceholder}
          value={targetAddress}
          onChange={(e) => setTargetAddress(e.target.value)}
          disabled={isLoading}
          allowClear
        />
        <Input
          placeholder={text.amountPlaceholder}
          value={amount}
          onChange={(e) => setAmount(e.target.value)}
          disabled={isLoading}
          allowClear
          suffix="ETH"
        />
        <Button
          type="primary"
          icon={<SendOutlined />}
          onClick={handleTransfer}
          loading={isLoading}
          block
        >
          {isLoading ? text.transferring : text.submit}
        </Button>

        {txHash && (
          <Text type="success" copyable>
            {text.txHash}: {txHash}
          </Text>
        )}
        {txStatus && <Alert type={txStatus === "succeeded" ? "success" : txStatus === "failed" ? "error" : "warning"} title={txStatus === "succeeded" ? text.success : txStatus === "failed" ? text.failed : text.pending} />}
      </Space>
    </Card>
  );
}
