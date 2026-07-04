import React from "react";
import WalletTransactionHistory from "../../components/features/evm/advanced/WalletTransactionHistory.jsx";
import ContractEventListener from "../../components/features/evm/advanced/ContractEventListener.jsx";
import Erc20Aggregator from "../../components/features/evm/advanced/Erc20Aggregator.jsx";
import ToolTabs from "../../components/shared/ToolTabs";
import { useI18n } from "../../lib/i18n.jsx";

export default function WalletAdvancedTab({ defaultActiveKey = "wallet-history" }) {
  const { t } = useI18n();
  const items = [
    { key: "wallet-history", label: t("tabs.advanced.history"), children: <WalletTransactionHistory /> },
    { key: "contract-events", label: t("tabs.advanced.events"), children: <ContractEventListener /> },
    { key: "erc20-aggregator", label: t("tabs.advanced.aggregator"), children: <Erc20Aggregator /> },
  ];

  return (
    <ToolTabs
      description={t("tabs.advanced.desc")}
      items={items}
      defaultActiveKey={defaultActiveKey}
    />
  );
}
