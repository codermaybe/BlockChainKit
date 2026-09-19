import { Input, Button, Select, message, Card, Space, Typography } from "antd";
import { useMemo, useState } from "react";
import { ethers } from "ethers";
import { LOG_CATEGORY } from "../../../../config/categories.js";
import { useChainRpc } from "../../../../hooks/useChainRpc.js";
import { useI18n } from "../../../../lib/i18n.jsx";
import { useTaskLog } from "../../../../state/TaskLogContext";
import { formatNativeUnits, startAccountInspection, waitForOperation } from "../../../../native/client.js";
import ChainRpcSelector from "../../../shared/ChainRpcSelector.jsx";

const { Text } = Typography;

const TEXT = {
  zh: {
    invalidContractAddress: "请输入有效合约地址",
    invalidTargetAddress: "请输入有效目标地址",
    selectFunction: "请选择函数",
    logStart: "开始合约余额查询",
    logSuccess: "合约余额查询成功",
    logFailed: "合约余额查询失败",
    querySuccess: "查询成功",
    queryFailed: "查询失败",
    title: "通过合约函数查询余额",
    contractAddressPlaceholder: "合约地址",
    contractAbiPlaceholder: "合约 ABI",
    targetAddressPlaceholder: "目标地址",
    functionPlaceholder: "选择函数",
    getBalance: "获取余额",
    balanceLabel: "目标地址余额",
  },
  en: {
    invalidContractAddress: "Enter a valid contract address",
    invalidTargetAddress: "Enter a valid target address",
    selectFunction: "Select a function",
    logStart: "Starting contract balance query",
    logSuccess: "Contract balance query successful",
    logFailed: "Contract balance query failed",
    querySuccess: "Query successful",
    queryFailed: "Query failed",
    title: "Query Balance by Contract Function",
    contractAddressPlaceholder: "Contract address",
    contractAbiPlaceholder: "Contract ABI",
    targetAddressPlaceholder: "Target address",
    functionPlaceholder: "Select function",
    getBalance: "Get Balance",
    balanceLabel: "Target address balance",
  },
};

export default function GetBalanceByContract() {
  const { locale } = useI18n();
  const text = TEXT[locale] ?? TEXT.zh;
  const chain = useChainRpc();
  const { addLog } = useTaskLog();

  const [contractAddress, setContractAddress] = useState("");
  const [contractAbi, setContractAbi] = useState("");
  const [balance, setBalance] = useState(null);
  const [targetAddress, setTargetAddress] = useState("");
  const [selectedFunction, setSelectedFunction] = useState(null);
  const [isFetching, setIsFetching] = useState(false);

  const abiFunctions = useMemo(() => {
    try {
      const abiJson = JSON.parse(contractAbi);
      return abiJson.filter((item) => item.type === "function").map((item) => item.name);
    } catch {
      return [];
    }
  }, [contractAbi]);

  const getBalanceFromContract = async () => {
    if (!ethers.isAddress(contractAddress)) {
      message.error(text.invalidContractAddress);
      return;
    }
    if (!ethers.isAddress(targetAddress)) {
      message.error(text.invalidTargetAddress);
      return;
    }
    if (!selectedFunction) {
      message.error(text.selectFunction);
      return;
    }

    setIsFetching(true);
    setBalance(null);
    addLog({
      level: "info",
      category: LOG_CATEGORY.CONTRACT,
      message: text.logStart,
      meta: { chainKey: chain.chainKey, contractAddress, targetAddress, selectedFunction },
    });

    try {
      const iface = new ethers.Interface(JSON.parse(contractAbi));
      const fragment = iface.getFunction(selectedFunction);
      const operation = await startAccountInspection({
        endpoint: chain.rpc,
        expectedNetwork: String(chain.chainId),
        method: "contract_call",
        to: contractAddress,
        abi: contractAbi,
        functionName: fragment.name,
        args: [targetAddress],
      });
      const completed = await waitForOperation(operation);
      const formatted = formatNativeUnits(completed.result?.value, 18);
      setBalance(formatted);
      addLog({
        level: "success",
        category: LOG_CATEGORY.CONTRACT,
        message: text.logSuccess,
        meta: { chainKey: chain.chainKey, result: formatted, operationId: completed.id },
      });
      message.success(text.querySuccess);
    } catch (error) {
      addLog({
        level: "error",
        category: LOG_CATEGORY.CONTRACT,
        message: text.logFailed,
        meta: { chainKey: chain.chainKey, error: error?.message || "unknown" },
      });
      message.error(error?.message || text.queryFailed);
    } finally {
      setIsFetching(false);
    }
  };

  return (
    <Card title={text.title}>
      <Space orientation="vertical" size="middle" style={{ width: "100%" }}>
        <ChainRpcSelector {...chain} />

        <Input
          value={contractAddress}
          onChange={(e) => setContractAddress(e.target.value)}
          placeholder={text.contractAddressPlaceholder}
        />

        <Input.TextArea
          rows={5}
          value={contractAbi}
          onChange={(e) => setContractAbi(e.target.value)}
          placeholder={text.contractAbiPlaceholder}
        />

        <Input
          value={targetAddress}
          onChange={(e) => setTargetAddress(e.target.value)}
          placeholder={text.targetAddressPlaceholder}
        />

        <Select
          style={{ width: "100%" }}
          value={selectedFunction}
          onChange={setSelectedFunction}
          placeholder={text.functionPlaceholder}
          options={abiFunctions.map((name) => ({ value: name, label: name }))}
        />

        <Button type="primary" onClick={getBalanceFromContract} loading={isFetching}>
          {text.getBalance}
        </Button>
        {balance !== null && <Text>{text.balanceLabel}: {balance} ETH</Text>}
      </Space>
    </Card>
  );
}
