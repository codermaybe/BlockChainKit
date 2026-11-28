import React, { useMemo } from "react";
import BatchBalanceChecker from "../../components/features/batch/BatchBalanceChecker.jsx";
import BatchTokenSender from "../../components/features/batch/BatchTokenSender.jsx";
import ToolTabs from "../../components/shared/ToolTabs";
import { useI18n } from "../../lib/i18n.jsx";

export default function BatchToolTab({ active = true, defaultActiveKey = "batch-balance" }) {
  const { t } = useI18n();
  const items = useMemo(() => [
    { key: "batch-balance", label: t("tabs.batch.balance"), children: <BatchBalanceChecker /> },
    { key: "batch-transfer", label: t("tabs.batch.transfer"), children: <BatchTokenSender /> },
  ], [t]);

  return <ToolTabs active={active} items={items} defaultActiveKey={defaultActiveKey} />;
}
