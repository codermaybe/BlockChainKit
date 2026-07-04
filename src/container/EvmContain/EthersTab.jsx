import React from "react";
import GetBalanceByEther from "../../components/features/evm/balance/GetBalanceByEther.jsx";
import GetBalanceByContract from "../../components/features/evm/balance/GetBalanceByContract.jsx";
import GetBalanceByEtherscanApi from "../../components/features/evm/balance/GetBalanceByEtherscanApi.jsx";
import UnitConverter from "../../components/features/evm/tools/UnitConverter.jsx";
import ToolTabs from "../../components/shared/ToolTabs";
import { useI18n } from "../../lib/i18n.jsx";

export default function EthersTab({ defaultActiveKey = "ethers-rpc" }) {
  const { t } = useI18n();
  const items = [
    { key: "ethers-rpc", label: t("tabs.evm.rpc"), children: <GetBalanceByEther /> },
    { key: "contract-query", label: t("tabs.evm.contractQuery"), children: <GetBalanceByContract /> },
    { key: "explorer-api", label: t("tabs.evm.explorer"), children: <GetBalanceByEtherscanApi /> },
    { key: "unit-converter", label: t("tabs.evm.unit"), children: <UnitConverter /> },
  ];

  return (
    <ToolTabs
      description={t("tabs.evm.desc")}
      items={items}
      defaultActiveKey={defaultActiveKey}
    />
  );
}
