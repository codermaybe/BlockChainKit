import React, { useState } from "react";
import ToolTabs from "../../components/shared/ToolTabs";
import SolanaBalanceChecker from "../../components/features/solana/SolanaBalanceChecker.jsx";
import SolanaVanityAddress from "../../components/features/solana/SolanaVanityAddress.jsx";
import { useI18n } from "../../lib/i18n.jsx";

export default function SolanaTab({ defaultActiveKey = "sol-balance" }) {
  const { t } = useI18n();
  const [activeKey, setActiveKey] = useState(defaultActiveKey);
  const items = [
    { key: "sol-balance", label: t("tabs.solana.balance"), children: <SolanaBalanceChecker active={activeKey === "sol-balance"} /> },
    { key: "sol-vanity", label: t("tabs.solana.vanity"), children: <SolanaVanityAddress /> },
  ];

  return (
    <ToolTabs
      description={t("tabs.solana.desc")}
      activeKey={activeKey}
      onChange={setActiveKey}
      items={items}
    />
  );
}
