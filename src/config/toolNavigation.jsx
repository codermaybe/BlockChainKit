import React from "react";
import {
  AppstoreOutlined,
  MailOutlined,
  ThunderboltOutlined,
} from "@ant-design/icons";

import EthersTab from "../container/EvmContain/EthersTab.jsx";
import EtherTokenTab from "../container/EvmContain/EtherTokenTab.jsx";
import SolanaTab from "../container/SolanaContain/SolanaTab.jsx";
import BatchToolTab from "../container/BatchContain/BatchToolTab.jsx";
import WalletTransfer from "../components/features/evm/wallet/WalletTransfer.jsx";
import EthereumBasicData from "../components/features/evm/wallet/EthereumBasicData.jsx";
import ContractEventListener from "../components/features/evm/advanced/ContractEventListener.jsx";
import WalletTransactionHistory from "../components/features/evm/advanced/WalletTransactionHistory.jsx";
import UnitConverter from "../components/features/evm/tools/UnitConverter.jsx";

export const DEFAULT_ACTIVE_KEY = "eth-balance";
export const DEFAULT_OPEN_KEYS = ["ethereum", "efficiency"];

const TOOL_SECTIONS = [
  {
    key: "ethereum",
    label: "以太坊",
    icon: MailOutlined,
    children: [
      {
        key: "group1",
        label: "简单交互",
        tools: [
          { key: "eth-balance", label: "ETH查询余额", component: EthersTab },
          { key: "token-interaction", label: "代币函数调用", component: EtherTokenTab },
        ],
      },
      {
        key: "group3",
        label: "交易与观察",
        tools: [
          { key: "evm-transfer", label: "转账", component: WalletTransfer },
          { key: "evm-chain-data", label: "链数据", component: EthereumBasicData },
          { key: "evm-events", label: "事件监听", component: ContractEventListener },
          { key: "evm-history", label: "交易历史", component: WalletTransactionHistory },
        ],
      },
    ],
  },
  {
    key: "solana",
    label: "Solana",
    icon: AppstoreOutlined,
    tools: [{ key: "sol-balance", label: "余额查询", component: SolanaTab }],
  },
  {
    key: "efficiency",
    label: "效率工具",
    icon: ThunderboltOutlined,
    tools: [
      { key: "batch-suite", label: "批量任务工作台", component: BatchToolTab },
      { key: "unit-converter", label: "单位换算", component: UnitConverter },
    ],
  },
];

const TOOL_MAP = new Map();

function registerTool(tool) {
  TOOL_MAP.set(tool.key, tool);
  return { key: tool.key, label: tool.label };
}

export const MENU_ITEMS = TOOL_SECTIONS.map((section) => {
  const Icon = section.icon;
  const tools = section.tools || [];
  const children = section.children || [];

  return {
    key: section.key,
    label: section.label,
    icon: Icon ? <Icon /> : undefined,
    children:
      tools.length > 0
        ? tools.map(registerTool)
        : children.map((group) => ({
            key: group.key,
            type: "group",
            label: group.label,
            children: group.tools.map(registerTool),
          })),
  };
});

export function getToolLabel(toolKey) {
  return TOOL_MAP.get(toolKey)?.label || "";
}

export function getToolComponent(toolKey) {
  return TOOL_MAP.get(toolKey)?.component || null;
}

export function getToolContent(toolKey) {
  const Component = getToolComponent(toolKey);
  return Component ? <Component /> : null;
}
