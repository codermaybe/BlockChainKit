import React from "react";
import BatchWalletGenerator from "../../components/features/batch/BatchWalletGenerator.jsx";
import BatchBalanceChecker from "../../components/features/batch/BatchBalanceChecker.jsx";
import BatchTokenSender from "../../components/features/batch/BatchTokenSender.jsx";
import MultiChainGasBoard from "../../components/features/batch/MultiChainGasBoard.jsx";
import ToolTabs from "../../components/shared/ToolTabs";
import { useI18n } from "../../lib/i18n.jsx";

export default function BatchToolTab({ defaultActiveKey = "batch-wallet" }) {
  const { t } = useI18n();
  const items = [
    { key: "batch-wallet", label: t("tabs.batch.wallet"), children: <BatchWalletGenerator /> },
    { key: "batch-balance", label: t("tabs.batch.balance"), children: <BatchBalanceChecker /> },
    { key: "batch-transfer", label: t("tabs.batch.transfer"), children: <BatchTokenSender /> },
    { key: "multi-chain-gas", label: t("tabs.batch.gas"), children: <MultiChainGasBoard /> },
  ];

  return (
    <ToolTabs
      description={t("tabs.batch.desc")}
      items={items}
      defaultActiveKey={defaultActiveKey}
    />
  );
}
