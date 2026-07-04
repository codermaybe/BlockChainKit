import React from "react";
import WalletCreate from "../../components/features/evm/wallet/WalletCreate.jsx";
import WalletRecover from "../../components/features/evm/wallet/WalletRecover.jsx";
import WalletTransfer from "../../components/features/evm/wallet/WalletTransfer.jsx";
import EthereumBasicData from "../../components/features/evm/wallet/EthereumBasicData.jsx";
import ToolTabs from "../../components/shared/ToolTabs";
import { useI18n } from "../../lib/i18n.jsx";

export default function WalletBasicTab({ defaultActiveKey = "wallet-create" }) {
  const { t } = useI18n();
  const items = [
    { key: "wallet-create", label: t("tabs.wallet.create"), children: <WalletCreate /> },
    { key: "wallet-transfer", label: t("tabs.wallet.transfer"), children: <WalletTransfer /> },
    { key: "wallet-recover", label: t("tabs.wallet.recover"), children: <WalletRecover /> },
    { key: "base-chain-data", label: t("tabs.wallet.chainData"), children: <EthereumBasicData /> },
  ];

  return (
    <ToolTabs
      description={t("tabs.wallet.desc")}
      items={items}
      defaultActiveKey={defaultActiveKey}
    />
  );
}
