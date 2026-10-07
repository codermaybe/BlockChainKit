import React, { useMemo, useState } from "react";
import { Button, Drawer, Select, message } from "antd";
import {
  getEvmChainOptions,
  getSolanaClusterOptions,
} from "../../config/chainRegistry";
import { useAppSettings } from "../../state/AppSettingsContext";
import { useI18n } from "../../lib/i18n.jsx";
import { cn } from "../kit/primitives.jsx";
import { Field } from "../kit/workspace.jsx";

import PublicRpcEditor from "./PublicRpcEditor.jsx";
import ConnectionCredentialControl from "./ConnectionCredentialControl.jsx";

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

// Every chain is listed with its active endpoint, so no separate "which chain to edit" select is needed.
function RpcOverrideList({ open, family, options, getOverride, getResolved, setOverride, clearLabel }) {
  const { t } = useI18n();
  const [editing, setEditing] = useState(null);

  return (
    <ul className="m-0 flex list-none flex-col divide-y divide-border rounded-md border border-border p-0">
      {options.map((option) => {
        const override = getOverride(option.value);
        const resolved = getResolved(option.value, override);
        const isEditing = editing === option.value;
        return (
          <li key={option.value} className={cn("flex flex-col gap-2 px-3 py-2.5", isEditing && "bg-muted/40")}>
            <div className="flex min-w-0 items-center gap-2">
              <div className="min-w-0 flex-1">
                <p className="m-0 flex items-center gap-1.5 text-[13px] font-medium text-foreground">
                  <span className="truncate">{option.label}</span>
                  {override ? <span className="shrink-0 rounded bg-primary/12 px-1.5 py-0.5 text-[10px] font-medium leading-none text-primary">{t("settings.custom")}</span> : null}
                </p>
                <p title={resolved} className="m-0 mt-0.5 truncate font-mono text-[11px] text-muted-foreground">{resolved}</p>
              </div>
              <button
                type="button"
                className="shrink-0 text-xs font-medium text-primary hover:underline"
                onClick={() => setEditing(isEditing ? null : option.value)}
              >
                {isEditing ? t("chainRpc.cancel") : t("chainRpc.edit")}
              </button>
            </div>
            {isEditing ? (
              <>
                <PublicRpcEditor
                  key={`${option.value}:${override}`}
                  family={family}
                  value={override}
                  placeholder={t("settings.customRpc")}
                  onSave={(value) => { setOverride(option.value, value); setEditing(null); }}
                />
                {override ? (
                  <button type="button" className="self-start text-xs text-muted-foreground hover:text-destructive" onClick={() => { setOverride(option.value, ""); setEditing(null); }}>
                    {clearLabel}
                  </button>
                ) : null}
              </>
            ) : null}
            {open && resolved.includes("{credential}") ? <ConnectionCredentialControl key={resolved} family={family} endpoint={resolved} /> : null}
          </li>
        );
      })}
    </ul>
  );
}

export default function GlobalSettingsDrawer({ open, onClose }) {
  const settings = useAppSettings();
  const { t } = useI18n();
  const evmOptions = useMemo(() => getEvmChainOptions(), []);
  const solanaOptions = useMemo(() => getSolanaClusterOptions(), []);

  return (
    <Drawer
      title={t("settings.title")}
      placement="right"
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
            <Select
              aria-label={t("settings.defaultEvm")}
              style={{ width: "100%" }}
              options={evmOptions}
              value={settings.preferredEvmChainKey || settings.preferredChainKey}
              onChange={settings.setPreferredEvmChainKey}
            />
          </Field>
          <Field label={t("settings.defaultSolana")}>
            <Select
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
