import React, { useEffect, useMemo, useState } from "react";
import { Button, Divider, Drawer, Input, Select, Space, Typography, message } from "antd";
import {
  getEvmChainByKey,
  getEvmChainOptions,
  getSolanaClusterByKey,
  getSolanaClusterOptions,
} from "../../config/chainRegistry";
import { useAppSettings } from "../../state/AppSettingsContext";
import { useI18n } from "../../lib/i18n.jsx";

const { Text } = Typography;

export default function GlobalSettingsDrawer({ open, onClose }) {
  const settings = useAppSettings();
  const { t } = useI18n();
  const evmOptions = useMemo(() => getEvmChainOptions(), []);
  const solanaOptions = useMemo(() => getSolanaClusterOptions(), []);
  const [editingEvmChain, setEditingEvmChain] = useState(
    settings.preferredEvmChainKey || settings.preferredChainKey
  );
  const [editingSolanaCluster, setEditingSolanaCluster] = useState(
    settings.preferredSolanaClusterKey
  );

  useEffect(() => {
    if (!open) return;
    setEditingEvmChain(settings.preferredEvmChainKey || settings.preferredChainKey);
    setEditingSolanaCluster(settings.preferredSolanaClusterKey);
  }, [
    open,
    settings.preferredChainKey,
    settings.preferredEvmChainKey,
    settings.preferredSolanaClusterKey,
  ]);

  const evmOverrideValue = settings.getEvmRpcOverride(editingEvmChain);
  const evmResolvedRpc = settings.getResolvedEvmRpc(
    editingEvmChain,
    evmOverrideValue
  );

  const solanaOverrideValue = settings.getSolanaRpcOverride(editingSolanaCluster);
  const solanaResolvedRpc = settings.getResolvedSolanaRpc(
    editingSolanaCluster,
    solanaOverrideValue
  );

  return (
    <Drawer
      title={t("settings.title")}
      placement="right"
      size={460}
      onClose={onClose}
      open={open}
      destroyOnClose={false}
    >
      <Space orientation="vertical" size="middle" style={{ width: "100%" }}>
        <p className="m-0 text-xs text-muted-foreground">{t("settings.persist")}</p>

        <div className="space-y-2">
          <Text strong>{t("settings.defaultEvm")}</Text>
          <Select
            style={{ width: "100%" }}
            options={evmOptions}
            value={settings.preferredEvmChainKey || settings.preferredChainKey}
            onChange={(value) => {
              settings.setPreferredEvmChainKey(value);
              setEditingEvmChain(value);
            }}
          />
        </div>

        <div className="space-y-2">
          <Text strong>{t("settings.defaultSolana")}</Text>
          <Select
            style={{ width: "100%" }}
            options={solanaOptions}
            value={settings.preferredSolanaClusterKey}
            onChange={(value) => {
              settings.setPreferredSolanaClusterKey(value);
              setEditingSolanaCluster(value);
            }}
          />
        </div>

        <Divider titlePlacement="left" style={{ margin: "4px 0", fontSize: 13 }}>
          {t("settings.evmRpc")}
        </Divider>

        <div className="space-y-2">
          <Select
            style={{ width: "100%" }}
            options={evmOptions}
            value={editingEvmChain}
            onChange={setEditingEvmChain}
            placeholder={t("settings.pickEvm")}
          />
          <Input
            placeholder={t("settings.customRpc")}
            value={evmOverrideValue}
            onChange={(e) => settings.setEvmRpcOverride(editingEvmChain, e.target.value)}
          />
          <Text type="secondary" className="!text-xs">
            {t("settings.activeRpc")}: {evmResolvedRpc}
          </Text>
          <Button
            size="small"
            onClick={() => settings.setEvmRpcOverride(editingEvmChain, "")}
          >
            {t("settings.clearEvm")}
          </Button>
        </div>

        <Divider titlePlacement="left" style={{ margin: "4px 0", fontSize: 13 }}>
          {t("settings.solanaRpc")}
        </Divider>

        <div className="space-y-2">
          <Select
            style={{ width: "100%" }}
            options={solanaOptions}
            value={editingSolanaCluster}
            onChange={setEditingSolanaCluster}
            placeholder={t("settings.pickSolana")}
          />
          <Input
              placeholder={t("settings.customRpc")}
            value={solanaOverrideValue}
            onChange={(e) =>
              settings.setSolanaRpcOverride(editingSolanaCluster, e.target.value)
            }
          />
          <Text type="secondary" className="!text-xs">
            {t("settings.activeRpc")}: {solanaResolvedRpc}
          </Text>
          <Button
            size="small"
            onClick={() => settings.setSolanaRpcOverride(editingSolanaCluster, "")}
          >
            {t("settings.clearSolana")}
          </Button>
        </div>

        <Divider titlePlacement="left" style={{ margin: "4px 0", fontSize: 13 }}>
          {t("settings.apiKey")}
        </Divider>

        <div className="space-y-2">
          <Input.Password
            placeholder="Etherscan API Key"
            value={settings.etherscanApiKey}
            onChange={(e) => settings.setEtherscanApiKey(e.target.value)}
          />
        </div>

        <Divider style={{ margin: "8px 0" }} />

        <Space wrap>
          <Button
            danger
            onClick={() => {
              settings.resetSettings();
              const evmChain = getEvmChainByKey("eth-sepolia");
              const solanaCluster = getSolanaClusterByKey("sol-mainnet");
              setEditingEvmChain(evmChain.key);
              setEditingSolanaCluster(solanaCluster.key);
              message.success(t("settings.resetDone"));
            }}
          >
            {t("settings.reset")}
          </Button>
          <Button type="primary" onClick={onClose}>
            {t("settings.done")}
          </Button>
        </Space>
      </Space>
    </Drawer>
  );
}
