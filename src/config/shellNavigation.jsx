import React from "react";
import {
  Boxes,
  Coins,
  FileCode2,
  Gauge,
  History,
  LayoutDashboard,
  Network,
  Radio,
  ScrollText,
  Send,
  Settings2,
} from "lucide-react";

import { getToolComponent } from "./toolNavigation.jsx";

export const DEFAULT_SHELL_KEY = "dashboard";

export const shellGroups = [
  {
    id: "overview",
    labelKey: "group.overview",
    items: [{ id: "dashboard", labelKey: "nav.dashboard", icon: LayoutDashboard }],
  },
  {
    id: "evm",
    labelKey: "group.evm",
    items: [
      {
        id: "transfer",
        labelKey: "nav.transfer",
        icon: Send,
        toolKey: "evm-operations",
        props: { defaultActiveKey: "wallet-transfer" },
      },
      { id: "chain-data", labelKey: "nav.chain-data", icon: Network, toolKey: "evm-operations", props: { defaultActiveKey: "base-chain-data" } },
      {
        id: "events",
        labelKey: "nav.events",
        icon: Radio,
        toolKey: "evm-observations",
        props: { defaultActiveKey: "contract-events" },
      },
      { id: "history", labelKey: "nav.history", icon: History, toolKey: "evm-observations" },
    ],
  },
  {
    id: "token",
    labelKey: "group.token",
    items: [
      { id: "balance", labelKey: "nav.balance", icon: Coins, toolKey: "eth-balance" },
      { id: "contract", labelKey: "nav.contract", icon: FileCode2, toolKey: "token-interaction" },
      { id: "solana", labelKey: "nav.solana", icon: Gauge, toolKey: "sol-balance" },
    ],
  },
  {
    id: "batch",
    labelKey: "group.batch",
    items: [{ id: "batch-ops", labelKey: "nav.batch-ops", icon: Boxes, toolKey: "batch-suite" }],
  },
  {
    id: "system",
    labelKey: "group.system",
    items: [
      { id: "logs", labelKey: "nav.logs", icon: ScrollText },
      { id: "networks", labelKey: "nav.networks", icon: Network },
      { id: "settings", labelKey: "nav.settings", icon: Settings2 },
    ],
  },
];

export const shellItems = shellGroups.flatMap((group) => group.items);

export function getShellItem(id) {
  return shellItems.find((item) => item.id === id);
}

export function getShellContent(id) {
  const item = getShellItem(id);
  const Component = item?.toolKey ? getToolComponent(item.toolKey) : null;
  return Component ? <Component {...(item.props || {})} /> : null;
}
