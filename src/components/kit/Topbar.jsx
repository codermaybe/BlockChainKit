import React from "react";
import { Badge as AntBadge } from "antd";
import { Menu, ScrollText, Settings2, Wallet } from "lucide-react";
import { StatusDot } from "./primitives.jsx";
import { LanguageToggle } from "./LanguageToggle.jsx";
import { ThemeToggle } from "./ThemeToggle.jsx";
import { useI18n } from "../../lib/i18n.jsx";

export default function Topbar({ title, networkName, errorCount, onMenu, onLogs, onSettings }) {
  const { t } = useI18n();

  return (
    <header className="sticky top-0 z-20 flex h-16 items-center gap-3 border-b border-border bg-background/80 px-4 backdrop-blur-md lg:px-6">
      <button
        aria-label={t("top.sidebarToggle")}
        onClick={onMenu}
        className="flex size-9 items-center justify-center rounded-lg border border-border text-muted-foreground hover:text-foreground lg:hidden"
      >
        <Menu className="size-4" />
      </button>

      <div className="flex min-w-0 flex-1 items-center gap-3">
        <h1 className="truncate text-base font-semibold text-foreground">{title}</h1>
      </div>

      <div className="hidden min-w-0 items-center gap-2 rounded-lg border border-border bg-card px-3 py-2 text-sm sm:flex">
        <StatusDot />
        <span className="max-w-36 truncate font-medium text-foreground">{networkName}</span>
      </div>

      <LanguageToggle />
      <ThemeToggle />

      <AntBadge count={errorCount} size="small">
        <button
          aria-label={t("nav.logs")}
          onClick={onLogs}
          className="flex size-9 items-center justify-center rounded-lg border border-border bg-card text-muted-foreground hover:text-foreground"
        >
          <ScrollText className="size-4" />
        </button>
      </AntBadge>

      <button
        aria-label={t("nav.settings")}
        onClick={onSettings}
        className="flex size-9 items-center justify-center rounded-lg bg-primary text-primary-foreground hover:opacity-90"
      >
        <Settings2 className="size-4" />
      </button>

      <button className="hidden items-center gap-2 rounded-lg bg-primary px-3 py-2 text-sm font-medium text-primary-foreground transition-opacity hover:opacity-90 xl:flex">
        <Wallet className="size-4" />
        <span>{t("set.localSign")}</span>
      </button>
    </header>
  );
}
