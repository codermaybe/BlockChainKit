import React from "react";
import {
  Boxes,
  Coins,
  FileCode2,
  Gauge,
  History,
  KeyRound,
  LayoutDashboard,
  Network,
  Radio,
  ScrollText,
  Send,
  Settings2,
  Wallet,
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
    id: "wallet",
    labelKey: "group.wallet",
    items: [
      { id: "wallet-basics", labelKey: "nav.wallet-basics", icon: Wallet, toolKey: "wallet-basicfunction" },
      { id: "wallet-import", labelKey: "nav.wallet-import", icon: KeyRound, toolKey: "wallet-advanced" },
      {
        id: "transfer",
        labelKey: "nav.transfer",
        icon: Send,
        toolKey: "wallet-basicfunction",
        props: { defaultActiveKey: "wallet-transfer" },
      },
      {
        id: "events",
        labelKey: "nav.events",
        icon: Radio,
        toolKey: "wallet-advanced",
        props: { defaultActiveKey: "contract-events" },
        badgeKey: "badge.realtime",
      },
      { id: "history", labelKey: "nav.history", icon: History, toolKey: "wallet-advanced" },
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
