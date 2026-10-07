import React from "react";
import { Badge as AntBadge } from "antd";
import { ChevronRight, Menu, Network, ScrollText, Settings2 } from "lucide-react";
import { LanguageToggle } from "./LanguageToggle.jsx";
import { ThemeToggle } from "./ThemeToggle.jsx";
import { useI18n } from "../../lib/i18n.jsx";

const iconButton =
  "flex size-8 items-center justify-center rounded-md border border-border bg-card text-muted-foreground transition-colors hover:border-primary/40 hover:text-foreground";

export default function Topbar({ group, title, networkName, errorCount, onMenu, onLogs, onSettings }) {
  const { t } = useI18n();

  return (
    <header className="sticky top-0 z-20 flex h-14 shrink-0 items-center gap-2 border-b border-border bg-background/85 px-4 backdrop-blur-md lg:px-6">
      <button aria-label={t("top.sidebarToggle")} onClick={onMenu} className={`${iconButton} md:hidden`}>
        <Menu className="size-4" />
      </button>

      <div className="flex min-w-0 flex-1 items-center gap-1.5 text-sm">
        {group ? (
          <>
            <span className="hidden truncate text-muted-foreground sm:inline">{group}</span>
            <ChevronRight className="hidden size-3.5 shrink-0 text-muted-foreground/60 sm:block" aria-hidden />
          </>
        ) : null}
        <span className="truncate font-medium text-foreground">{title}</span>
      </div>

      <button
        type="button"
        onClick={onSettings}
        title={t("top.network")}
        className="hidden h-8 min-w-0 items-center gap-2 rounded-md border border-border bg-card px-2.5 text-[13px] text-foreground transition-colors hover:border-primary/40 sm:flex"
      >
        <Network className="size-3.5 shrink-0 text-muted-foreground" aria-hidden />
        <span className="max-w-36 truncate">{networkName}</span>
      </button>

      <LanguageToggle />
      <ThemeToggle />

      <AntBadge count={errorCount} size="small">
        <button aria-label={t("nav.logs")} title={t("nav.logs")} onClick={onLogs} className={iconButton}>
          <ScrollText className="size-4" />
        </button>
      </AntBadge>

      <button aria-label={t("nav.settings")} title={t("nav.settings")} onClick={onSettings} className={iconButton}>
        <Settings2 className="size-4" />
      </button>
    </header>
  );
}
