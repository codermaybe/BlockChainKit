import React from "react";
import { Hexagon, X } from "lucide-react";
import { shellGroups } from "../../config/shellNavigation.jsx";
import { cn } from "./primitives.jsx";
import { useI18n } from "../../lib/i18n.jsx";

export default function Sidebar({ active, onSelect, open, onClose }) {
  const { t } = useI18n();

  return (
    <>
      {open ? (
        <button
          aria-label={t("top.sidebarToggle")}
          onClick={onClose}
          className="fixed inset-0 z-30 bg-background/75 md:hidden"
        />
      ) : null}

      <aside
        className={cn(
          "fixed inset-y-0 left-0 z-40 flex w-56 flex-col border-r border-sidebar-border bg-sidebar text-sidebar-foreground",
          "md:static md:translate-x-0",
          open ? "translate-x-0 visible" : "-translate-x-full invisible md:visible"
        )}
      >
        <div className="flex h-11 shrink-0 items-center justify-between gap-2 border-b border-sidebar-border px-4">
          <div className="flex min-w-0 items-center gap-2.5">
            <span className="flex size-7 shrink-0 items-center justify-center rounded-md bg-primary text-primary-foreground">
              <Hexagon className="size-4" />
            </span>
            <div className="min-w-0 leading-tight">
              <p className="m-0 truncate text-sm font-semibold tracking-tight">BlockchainKit</p>
              <p className="m-0 truncate text-[11px] text-muted-foreground">{t("brand.subtitle")}</p>
            </div>
          </div>
          <button aria-label={t("top.sidebarToggle")} onClick={onClose} className="text-muted-foreground hover:text-foreground md:hidden">
            <X className="size-4" />
          </button>
        </div>

        <nav className="workbench-nav flex-1 overflow-y-auto px-2.5 py-3" aria-label="Main" tabIndex={0}>
          {shellGroups.filter((group) => group.id !== "system").map((group) => (
            <div key={group.id} className="mb-4 last:mb-0">
              <p className="m-0 px-2.5 pb-1 text-[11px] font-medium text-muted-foreground/80">
                {t(group.labelKey)}
              </p>
              <ul className="m-0 flex list-none flex-col gap-px p-0">
                {group.items.map((item) => {
                  const Icon = item.icon;
                  const isActive = active === item.id;
                  return (
                    <li key={item.id}>
                      <button
                        onClick={() => onSelect(item.id)}
                        aria-current={isActive ? "page" : undefined}
                        className={cn(
                          "relative flex h-8 w-full items-center gap-2.5 rounded-md px-2.5 text-[13px] transition-colors",
                          isActive
                            ? "bg-sidebar-accent font-medium text-sidebar-accent-foreground"
                            : "text-muted-foreground hover:bg-sidebar-accent/60 hover:text-sidebar-foreground"
                        )}
                      >
                        {isActive ? <span className="absolute inset-y-1.5 left-0 w-0.5 rounded-full bg-primary" aria-hidden /> : null}
                        <Icon className={cn("size-4 shrink-0", isActive ? "text-primary" : "")} aria-hidden />
                        <span className="flex-1 truncate text-left">{t(item.labelKey)}</span>
                      </button>
                    </li>
                  );
                })}
              </ul>
            </div>
          ))}
        </nav>
      </aside>
    </>
  );
}
