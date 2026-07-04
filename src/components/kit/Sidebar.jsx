import React from "react";
import { Hexagon, X } from "lucide-react";
import { Badge } from "./primitives.jsx";
import { shellGroups } from "../../config/shellNavigation.jsx";
import { cn } from "./primitives.jsx";
import { useI18n } from "../../lib/i18n.jsx";

export default function Sidebar({ active, onSelect, open, onClose, networkName }) {
  const { t } = useI18n();

  return (
    <>
      {open ? (
        <button
          aria-label={t("top.sidebarToggle")}
          onClick={onClose}
          className="fixed inset-0 z-30 bg-background/70 backdrop-blur-sm lg:hidden"
        />
      ) : null}

      <aside
        className={cn(
          "fixed inset-y-0 left-0 z-40 flex w-64 flex-col border-r border-sidebar-border bg-sidebar text-sidebar-foreground",
          "transition-transform duration-200 lg:static lg:translate-x-0",
          open ? "translate-x-0" : "-translate-x-full"
        )}
      >
        <div className="flex h-16 items-center justify-between gap-2 border-b border-sidebar-border px-5">
          <div className="flex items-center gap-2.5">
            <span className="glow-ring flex size-8 items-center justify-center rounded-lg bg-primary text-primary-foreground">
              <Hexagon className="size-4.5" />
            </span>
            <div className="leading-tight">
              <p className="text-sm font-semibold tracking-tight">BlockchainKit</p>
              <p className="font-mono text-[10px] text-muted-foreground">{t("brand.subtitle")}</p>
            </div>
          </div>
          <button aria-label={t("top.sidebarToggle")} onClick={onClose} className="text-muted-foreground hover:text-foreground lg:hidden">
            <X className="size-4" />
          </button>
        </div>

        <nav className="flex-1 overflow-y-auto px-3 py-4">
          {shellGroups.map((group) => (
            <div key={group.id} className="mb-5">
              <p className="px-2 pb-1.5 text-[10px] font-semibold uppercase tracking-wider text-muted-foreground/70">
                {t(group.labelKey)}
              </p>
              <ul className="flex flex-col gap-0.5">
                {group.items.map((item) => {
                  const Icon = item.icon;
                  const isActive = active === item.id;
                  return (
                    <li key={item.id}>
                      <button
                        onClick={() => onSelect(item.id)}
                        className={cn(
                          "group flex w-full items-center gap-2.5 rounded-lg px-2.5 py-2 text-sm transition-colors",
                          isActive
                            ? "bg-sidebar-accent font-medium text-sidebar-accent-foreground"
                            : "text-muted-foreground hover:bg-sidebar-accent/50 hover:text-sidebar-foreground"
                        )}
                      >
                        <span
                          className={cn(
                            "flex size-4 items-center justify-center",
                            isActive ? "text-primary" : "text-muted-foreground group-hover:text-foreground"
                          )}
                        >
                          <Icon className="size-4" />
                        </span>
                        <span className="flex-1 truncate text-left">{t(item.labelKey)}</span>
                        {item.badgeKey ? <Badge tone="primary">{t(item.badgeKey)}</Badge> : null}
                        {isActive ? <span className="h-4 w-0.5 rounded-full bg-primary" /> : null}
                      </button>
                    </li>
                  );
                })}
              </ul>
            </div>
          ))}
        </nav>

        <div className="border-t border-sidebar-border p-3">
          <div className="rounded-lg border border-sidebar-border bg-card/50 px-3 py-2.5">
            <p className="text-[11px] text-muted-foreground">{t("top.network")}</p>
            <div className="mt-1 flex min-w-0 items-center gap-2">
              <span className="size-2 shrink-0 rounded-full bg-success" />
              <span className="truncate font-mono text-xs text-foreground">{networkName}</span>
            </div>
          </div>
        </div>
      </aside>
    </>
  );
}
