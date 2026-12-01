import React from "react";
import {
  Boxes,
  Binary,
  Coins,
  FileCode2,
  Gauge,
  History,
  LayoutDashboard,
  Network,
  Radio,
  ScrollText,
  Send,
  Signature,
  Settings2,
  Terminal,
} from "lucide-react";

import { getToolComponent } from "./toolNavigation.jsx";

export const DEFAULT_SHELL_KEY = "dashboard";

// Each item opens exactly one tool; descKey is a short dashboard description; the top bar owns page titles.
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
      { id: "transfer", labelKey: "nav.transfer", descKey: "page.transfer", icon: Send, toolKey: "evm-transfer" },
      { id: "chain-data", labelKey: "nav.chain-data", descKey: "page.chain-data", icon: Network, toolKey: "evm-chain-data" },
      { id: "events", labelKey: "nav.events", descKey: "page.events", icon: Radio, toolKey: "evm-events" },
      { id: "history", labelKey: "nav.history", descKey: "page.history", icon: History, toolKey: "evm-history" },
    ],
  },
  {
    id: "token",
    labelKey: "group.token",
    items: [
      { id: "balance", labelKey: "nav.balance", descKey: "page.balance", icon: Coins, toolKey: "eth-balance" },
      { id: "contract", labelKey: "nav.contract", descKey: "page.contract", icon: FileCode2, toolKey: "token-interaction" },
      { id: "solana", labelKey: "nav.solana", descKey: "page.solana", icon: Gauge, toolKey: "sol-balance" },
    ],
  },
  {
    id: "batch",
    labelKey: "group.batch",
    items: [
      { id: "batch-ops", labelKey: "nav.batch-ops", descKey: "page.batch-ops", icon: Boxes, toolKey: "batch-suite" },
      { id: "codecs", labelKey: "nav.codecs", descKey: "page.codecs", icon: Binary, toolKey: "codec-tools" },
      { id: "rpc-console", labelKey: "nav.rpc-console", descKey: "page.rpc-console", icon: Terminal, toolKey: "rpc-console" },
      { id: "signatures", labelKey: "nav.signatures", descKey: "page.signatures", icon: Signature, toolKey: "signature-tools" },
    ],
  },
  {
    id: "system",
    labelKey: "group.system",
    items: [
      { id: "logs", labelKey: "nav.logs", icon: ScrollText },
      { id: "settings", labelKey: "nav.settings", icon: Settings2 },
    ],
  },
];

export const toolGroups = shellGroups.filter((group) => group.items.some((item) => item.toolKey));

export const shellItems = shellGroups.flatMap((group) => group.items);

export function getShellItem(id) {
  const aliases = { units: "units", "abi-codec": "abi", abi: "abi", "base64-decode": "base64" };
  if (aliases[id]) return { ...shellItems.find(item => item.id === "codecs"), props: { initialTab: aliases[id] } };
  return shellItems.find((item) => item.id === id);
}

export function getShellGroup(id) {
  return shellGroups.find((group) => group.items.some((item) => item.id === id));
}

export function getShellContent(id, props) {
  const item = getShellItem(id);
  const Component = item?.toolKey ? getToolComponent(item.toolKey) : null;
  return Component ? <Component {...(item.props || {})} {...props} /> : null;
}
