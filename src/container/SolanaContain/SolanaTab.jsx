import React from "react";
import SolanaBalanceChecker from "../../components/features/solana/SolanaBalanceChecker.jsx";
import SolanaInspector from "../../components/features/solana/SolanaInspector.jsx";
import ToolTabs from "../../components/shared/ToolTabs.jsx";
import { useI18n } from "../../lib/i18n.jsx";

export default function SolanaTab({ active = true }) {
  const { locale } = useI18n(); const zh = locale === "zh";
  return <ToolTabs active={active} defaultActiveKey="balances" items={[
    { key: "balances", label: zh ? "余额查询" : "Balances", children: <SolanaBalanceChecker /> },
    { key: "inspect", label: zh ? "交易 / 账户检查" : "Transaction / account", children: <SolanaInspector /> },
  ]} />;
}
