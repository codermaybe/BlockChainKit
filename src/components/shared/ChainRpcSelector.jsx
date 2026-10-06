import React from "react";
import { Select, Typography } from "antd";
import { useI18n } from "../../lib/i18n.jsx";

import PublicRpcEditor from "./PublicRpcEditor.jsx";
import ConnectionCredentialControl from "./ConnectionCredentialControl.jsx";

const { Text } = Typography;

export default function ChainRpcSelector({
  chainKey,
  rpc,
  chainOptions = [],
  onChangeChain,
  onChangeRpc,
  disabled = false,
  chainLabel,
  rpcLabel,
  family = "evm_rpc",
}) {
  const { t } = useI18n();

  return (
    <div className="grid grid-cols-1 gap-3 lg:grid-cols-3">
      <div className="space-y-2">
        <Text strong>{chainLabel || t("chainRpc.chain")}</Text>
        <Select
          style={{ width: "100%" }}
          options={chainOptions}
          value={chainKey}
          onChange={onChangeChain}
          disabled={disabled}
        />
      </div>
      <div className="space-y-2 lg:col-span-2">
        <Text strong>{rpcLabel || t("chainRpc.rpc")}</Text>
        <PublicRpcEditor key={`${chainKey}:${rpc}`} family={family} value={rpc} onSave={onChangeRpc} placeholder={t("chainRpc.placeholder")} disabled={disabled} />
        {rpc?.includes("{credential}") && <ConnectionCredentialControl key={`credential:${rpc}`} family={family} endpoint={rpc} />}
      </div>
    </div>
  );
}
