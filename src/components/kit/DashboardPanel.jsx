import React from "react";
import { ArrowRight } from "lucide-react";
import { toolGroups } from "../../config/shellNavigation.jsx";
import { useI18n } from "../../lib/i18n.jsx";

export default function DashboardPanel({ onSelect }) {
  const { t } = useI18n();

  return (
    <div className="flex flex-col gap-5">
      <div className="flex flex-col gap-3 @3xl:flex-row @3xl:items-end @3xl:justify-between">
        <div>
          <h2 className="m-0 text-xl font-semibold tracking-tight text-foreground">{t("dash.welcome")}</h2>
          <p className="m-0 mt-1 max-w-2xl text-sm leading-relaxed text-muted-foreground">{t("dash.intro")}</p>
        </div>
      </div>

      <div className="grid items-start gap-5">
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
      className="group flex h-full items-start gap-3 rounded-lg border border-border bg-card p-4 text-left transition-colors hover:border-primary/40 hover:bg-accent/40"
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
