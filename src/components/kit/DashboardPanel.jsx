import React from "react";
import { ArrowRight, Network, ScrollText, ShieldCheck } from "lucide-react";
import { Panel, PanelHeader } from "./primitives.jsx";
import { toolGroups } from "../../config/shellNavigation.jsx";
import { useI18n } from "../../lib/i18n.jsx";

export default function DashboardPanel({ onSelect, networkName }) {
  const { t } = useI18n();

  return (
    <div className="flex flex-col gap-5">
      <div className="flex flex-col gap-3 @3xl:flex-row @3xl:items-end @3xl:justify-between">
        <div>
          <h1 className="m-0 text-xl font-semibold tracking-tight text-foreground">{t("dash.welcome")}</h1>
          <p className="m-0 mt-1 max-w-2xl text-sm leading-relaxed text-muted-foreground">{t("dash.intro")}</p>
        </div>
        <div className="flex shrink-0 flex-wrap gap-2">
          <QuickAction icon={Network} label={`${t("dash.openSettings")} · ${networkName}`} onClick={() => onSelect("settings")} />
          <QuickAction icon={ScrollText} label={t("dash.openTasks")} onClick={() => onSelect("logs")} />
        </div>
      </div>

      <div className="grid items-start gap-5 @5xl:grid-cols-[minmax(0,1fr)_300px]">
        <div className="flex flex-col gap-5">
          {toolGroups.map((group) => (
            <section key={group.id}>
              <h2 className="m-0 mb-2 text-xs font-medium text-muted-foreground">{t(group.labelKey)}</h2>
              <div className="grid gap-3 @xl:grid-cols-2 @4xl:grid-cols-3">
                {group.items.map((item) => (
                  <ToolCard key={item.id} item={item} t={t} onClick={() => onSelect(item.id)} />
                ))}
              </div>
            </section>
          ))}
        </div>

        <Panel>
          <PanelHeader icon={ShieldCheck} title={t("dash.safetyTitle")} description={t("dash.safetyDesc")} />
          <ul className="m-0 flex list-none flex-col gap-3 p-4 text-[13px] leading-relaxed text-muted-foreground">
            {["dash.safe.keys", "dash.safe.logs", "dash.safe.stack"].map((key) => (
              <li key={key} className="flex gap-2.5">
                <span className="mt-2 size-1.5 shrink-0 rounded-full bg-success" aria-hidden />
                {t(key)}
              </li>
            ))}
          </ul>
        </Panel>
      </div>
    </div>
  );
}

function ToolCard({ item, t, onClick }) {
  const Icon = item.icon;
  return (
    <button
      type="button"
      onClick={onClick}
      className="group flex h-full items-start gap-3 rounded-lg border border-border bg-card p-4 text-left shadow-sm transition-colors hover:border-primary/40 hover:bg-accent/40"
    >
      <span className="flex size-8 shrink-0 items-center justify-center rounded-md bg-accent text-accent-foreground">
        <Icon className="size-4" aria-hidden />
      </span>
      <span className="min-w-0 flex-1">
        <span className="flex items-center gap-1 text-sm font-medium text-foreground">
          {t(item.labelKey)}
          <ArrowRight className="size-3.5 text-muted-foreground opacity-0 transition-opacity group-hover:opacity-100" aria-hidden />
        </span>
        <span className="mt-1 block text-xs leading-relaxed text-muted-foreground">{t(item.descKey)}</span>
      </span>
    </button>
  );
}

function QuickAction({ icon: Icon, label, onClick }) {
  return (
    <button
      type="button"
      onClick={onClick}
      className="flex h-8 max-w-full items-center gap-2 rounded-md border border-border bg-card px-3 text-[13px] text-foreground transition-colors hover:border-primary/40"
    >
      <Icon className="size-3.5 shrink-0 text-muted-foreground" aria-hidden />
      <span className="truncate">{label}</span>
    </button>
  );
}
