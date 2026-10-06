import React from "react";
import WalletTransfer from "../../components/features/evm/wallet/WalletTransfer.jsx";
import EthereumBasicData from "../../components/features/evm/wallet/EthereumBasicData.jsx";
import ToolTabs from "../../components/shared/ToolTabs";
import { useI18n } from "../../lib/i18n.jsx";

export default function EvmOperationsTab({ defaultActiveKey = "wallet-transfer" }) {
  const { t } = useI18n();
  const items = [
    { key: "wallet-transfer", label: t("tabs.wallet.transfer"), children: <WalletTransfer /> },
    { key: "base-chain-data", label: t("tabs.wallet.chainData"), children: <EthereumBasicData /> },
  ];

  return (
    <ToolTabs
      description={t("tabs.operations.desc")}
      items={items}
      defaultActiveKey={defaultActiveKey}
    />
  );
}
