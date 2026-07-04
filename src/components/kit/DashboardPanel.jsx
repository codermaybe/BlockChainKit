import React from "react";
import { Activity, Boxes, Coins, Fuel, ShieldCheck, TrendingUp, Wallet } from "lucide-react";
import { Badge, Button, Panel, PanelBody, PanelHeader, StatusDot } from "./primitives.jsx";
import { useI18n } from "../../lib/i18n.jsx";

const stats = [
  { labelKey: "dash.stat.wallets", value: "4", delta: "Wallet / Tx", icon: Wallet },
  { labelKey: "dash.stat.txToday", value: "4", delta: "RPC / API", icon: Coins },
  { labelKey: "dash.stat.chains", value: "EVM + SOL", delta: "RPC", icon: Boxes },
  { labelKey: "dash.stat.gas", value: "Gas", delta: "Live", icon: Fuel },
];

export default function DashboardPanel({ onSelect }) {
  const { t } = useI18n();

  return (
    <div className="flex flex-col gap-5">
      <Panel className="relative overflow-hidden">
        <div className="grid-bg absolute inset-0 opacity-60" aria-hidden />
        <div className="relative flex flex-col gap-4 p-6 sm:flex-row sm:items-center sm:justify-between">
          <div>
            <div className="flex items-center gap-2">
              <StatusDot />
              <span className="text-xs font-medium text-muted-foreground">{t("dash.localReady")}</span>
            </div>
            <h2 className="mt-2 text-2xl font-semibold tracking-tight text-foreground">
              {t("dash.welcome")}
            </h2>
            <p className="mt-1 max-w-xl text-sm leading-relaxed text-muted-foreground">
              {t("dash.intro")}
            </p>
          </div>
          <div className="flex shrink-0 gap-2">
            <Button
              onClick={() => onSelect("wallet-basics")}
            >
              {t("dash.newWallet")}
            </Button>
            <Button
              variant="outline"
              onClick={() => onSelect("balance")}
            >
              {t("balance.query")}
            </Button>
          </div>
        </div>
      </Panel>

      <div className="grid grid-cols-2 gap-4 lg:grid-cols-4">
        {stats.map((stat) => {
          const Icon = stat.icon;
          return (
            <Panel key={stat.labelKey}>
              <PanelBody className="p-4">
                <div className="flex items-center justify-between">
                  <span className="flex size-9 items-center justify-center rounded-lg bg-accent text-accent-foreground">
                    <Icon className="size-4.5" />
                  </span>
                  <Badge tone="primary">
                    <TrendingUp className="size-3" />
                    {stat.delta}
                  </Badge>
                </div>
                <p className="mt-3 text-2xl font-semibold tracking-tight text-foreground">{stat.value}</p>
                <p className="text-xs text-muted-foreground">{t(stat.labelKey)}</p>
              </PanelBody>
            </Panel>
          );
        })}
      </div>

      <div className="grid gap-5 lg:grid-cols-3">
        <Panel className="lg:col-span-2">
          <PanelHeader icon={Activity} title={t("dash.featureTitle")} description={t("dash.featureDesc")} />
          <div className="grid gap-3 p-4 sm:grid-cols-2">
            {[
              ["wallet-basics", "dash.feature.wallet", "dash.feature.walletDesc"],
              ["balance", "dash.feature.balance", "dash.feature.balanceDesc"],
              ["contract", "dash.feature.contract", "dash.feature.contractDesc"],
              ["batch-ops", "dash.feature.batch", "dash.feature.batchDesc"],
            ].map(([id, titleKey, descKey]) => (
              <Button
                variant="outline"
                key={id}
                onClick={() => onSelect(id)}
                className="h-auto justify-start bg-muted/30 px-4 py-3 text-left"
              >
                <span>
                  <span className="block text-sm font-medium text-foreground">{t(titleKey)}</span>
                  <span className="mt-1 block text-xs text-muted-foreground">{t(descKey)}</span>
                </span>
              </Button>
            ))}
          </div>
        </Panel>

        <Panel>
          <PanelHeader icon={ShieldCheck} title={t("dash.safetyTitle")} description={t("dash.safetyDesc")} />
          <ul className="flex flex-col gap-3 p-4 text-sm text-muted-foreground">
            <li className="flex gap-2"><StatusDot />{t("dash.safe.keys")}</li>
            <li className="flex gap-2"><StatusDot />{t("dash.safe.logs")}</li>
            <li className="flex gap-2"><StatusDot />{t("dash.safe.stack")}</li>
          </ul>
        </Panel>
      </div>
    </div>
  );
}
