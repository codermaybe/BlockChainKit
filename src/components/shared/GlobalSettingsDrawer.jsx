import React, { useMemo, useState } from "react";
import { Button, Drawer, message } from "antd";
import {
  getEvmChainOptions,
  getSolanaClusterOptions,
} from "../../config/chainRegistry";
import { useAppSettings } from "../../state/AppSettingsContext";
import { useI18n } from "../../lib/i18n.jsx";
import { Field } from "../kit/workspace.jsx";

import PublicRpcEditor from "./PublicRpcEditor.jsx";
import ConnectionCredentialControl from "./ConnectionCredentialControl.jsx";
import ChainSelect from "./ChainSelect.jsx";

function Section({ title, description, children }) {
  return (
    <section className="flex flex-col gap-3 border-b border-border px-6 py-5 last:border-b-0">
      <div>
        <h3 className="m-0 text-sm font-semibold text-foreground">{title}</h3>
        {description ? <p className="m-0 mt-1 text-xs leading-relaxed text-muted-foreground">{description}</p> : null}
      </div>
      {children}
    </section>
  );
}

// Resolve and mount only the selected network, even when the registry has thousands of chains.
function RpcOverrideList({ open, family, options, getOverride, getResolved, setOverride, clearLabel }) {
  const { t } = useI18n();
  const [selected, setSelected] = useState(options[0]?.value);
  const [editing, setEditing] = useState(false);
  const chainKey = selected || options[0]?.value;
  const override = getOverride(chainKey);
  const resolved = getResolved(chainKey, override);

  return (
    <div className="flex flex-col gap-2 rounded-md border border-border p-3">
      <ChainSelect
        aria-label={family === "evm_rpc" ? t("settings.evmRpc") : t("settings.solanaRpc")}
        options={options}
        value={chainKey}
        onChange={(value) => { setSelected(value); setEditing(false); }}
        style={{ width: "100%" }}
      />
      <div className="flex min-w-0 items-center gap-2">
        <p title={resolved} className="m-0 min-w-0 flex-1 truncate font-mono text-[11px] text-muted-foreground">{resolved}</p>
        {override ? <span className="shrink-0 rounded bg-primary/12 px-1.5 py-0.5 text-[10px] font-medium leading-none text-primary">{t("settings.custom")}</span> : null}
        <button
          type="button"
          className="shrink-0 text-xs font-medium text-primary hover:underline"
          onClick={() => setEditing((value) => !value)}
        >
          {editing ? t("chainRpc.cancel") : t("chainRpc.edit")}
        </button>
      </div>
      {open && editing ? (
        <>
          <PublicRpcEditor
            key={`${chainKey}:${override}`}
            family={family}
            chainKey={chainKey}
            value={resolved}
            placeholder={t("settings.customRpc")}
            onSave={(value) => { setOverride(chainKey, value); setEditing(false); }}
          />
          {override ? (
            <button type="button" className="self-start text-xs text-muted-foreground hover:text-destructive" onClick={() => { setOverride(chainKey, ""); setEditing(false); }}>
              {clearLabel}
            </button>
          ) : null}
        </>
      ) : null}
      {open && resolved.includes("{credential}") ? <ConnectionCredentialControl key={resolved} family={family} endpoint={resolved} /> : null}
    </div>
  );
}

export default function GlobalSettingsDrawer({ open, onClose }) {
  const settings = useAppSettings();
  const { t, locale } = useI18n();
  const evmOptions = useMemo(() => getEvmChainOptions(), []);
  const solanaOptions = useMemo(() => getSolanaClusterOptions(), []);

  return (
    <Drawer
      title={t("settings.title")}
      placement="right"
      closable={{ placement: "end" }}
      size={480}
      onClose={onClose}
      open={open}
      destroyOnHidden
      styles={{ body: { padding: 0 } }}
      footer={
        <div className="flex items-center justify-between gap-2">
          <Button
            danger
            type="text"
            onClick={() => {
              settings.resetSettings();
              message.success(t("settings.resetDone"));
            }}
          >
            {t("settings.reset")}
          </Button>
          <Button type="primary" onClick={onClose}>
            {t("settings.done")}
          </Button>
        </div>
      }
    >
      <Section title={t("settings.defaults")} description={t("settings.persist")}>
        <div className="grid gap-3 sm:grid-cols-2">
          <Field label={t("settings.defaultEvm")}>
            <ChainSelect
              aria-label={t("settings.defaultEvm")}
              style={{ width: "100%" }}
              options={evmOptions}
              value={settings.preferredEvmChainKey || settings.preferredChainKey}
              onChange={settings.setPreferredEvmChainKey}
            />
          </Field>
          <Field label={t("settings.defaultSolana")}>
            <ChainSelect
              aria-label={t("settings.defaultSolana")}
              style={{ width: "100%" }}
              options={solanaOptions}
              value={settings.preferredSolanaClusterKey}
              onChange={settings.setPreferredSolanaClusterKey}
            />
          </Field>
        </div>
      </Section>

      <Section title={t("settings.evmRpc")} description={t("settings.rpcDesc")}>
        <p className="m-0 text-xs text-muted-foreground">{locale === "zh" ? "当前目录支持18位原生币EVM网络；不保证节点在线。" : "This catalog supports EVM networks with 18-decimal native currencies; nodes are not guaranteed online."}</p>
        <RpcOverrideList
          open={open}
          family="evm_rpc"
          options={evmOptions}
          getOverride={settings.getEvmRpcOverride}
          getResolved={settings.getResolvedEvmRpc}
          setOverride={settings.setEvmRpcOverride}
          clearLabel={t("settings.clearEvm")}
        />
      </Section>

      <Section title={t("settings.solanaRpc")}>
        <RpcOverrideList
          open={open}
          family="solana_rpc"
          options={solanaOptions}
          getOverride={settings.getSolanaRpcOverride}
          getResolved={settings.getResolvedSolanaRpc}
          setOverride={settings.setSolanaRpcOverride}
          clearLabel={t("settings.clearSolana")}
        />
      </Section>

      <Section title={t("settings.apiKey")} description={t("settings.apiKeyDesc")}>
        {open && <ConnectionCredentialControl key="explorer" family="explorer" endpoint="https://api.etherscan.io/v2/api" />}
      </Section>
    </Drawer>
  );
}
