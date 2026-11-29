import { useToolHandoff } from "../../hooks/useToolHandoff.js";
import React, { useMemo, useState } from "react";
import GetBalanceByEther from "../../components/features/evm/balance/GetBalanceByEther.jsx";
import GetBalanceByEtherscanApi from "../../components/features/evm/balance/GetBalanceByEtherscanApi.jsx";
import ToolTabs from "../../components/shared/ToolTabs";
import { useI18n } from "../../lib/i18n.jsx";

export default function EthersTab({ active = true, defaultActiveKey = "ethers-rpc" }) {
  const [selected, setSelected] = useState(defaultActiveKey);
  useToolHandoff("account-balance", active, () => setSelected("ethers-rpc"));
  const { t } = useI18n();
  const items = useMemo(() => [
    { key: "ethers-rpc", label: t("tabs.evm.rpc"), children: <GetBalanceByEther /> },
    { key: "explorer-api", label: t("tabs.evm.explorer"), children: <GetBalanceByEtherscanApi /> },
  ], [t]);

  return <ToolTabs active={active} items={items} activeKey={selected} onChange={setSelected} defaultActiveKey={defaultActiveKey} />;
}
