import React, { useState } from "react";
import { Popover } from "antd";
import { EVM_CHAIN_OPTIONS, SOLANA_CLUSTER_OPTIONS } from "../../config/chainRegistry.js";
import { useAppSettings } from "../../state/AppSettingsContext.jsx";
import { BookUser, ChevronRight, Menu, Network, ScrollText, Search, Settings2 } from "lucide-react";
import { LanguageToggle } from "./LanguageToggle.jsx";
import { ThemeToggle } from "./ThemeToggle.jsx";
import { useI18n } from "../../lib/i18n.jsx";
import ChainSelect from "../shared/ChainSelect.jsx";

const iconButton =
  "flex size-8 items-center justify-center rounded-md border border-border bg-card text-muted-foreground transition-colors hover:border-primary/40 hover:text-foreground";

export default function Topbar({ group, title, networkName, onMenu, onLogs, onSettings, onSearch, onAddressBook }) {
  const { t } = useI18n();
  const settings = useAppSettings();
  const [networkOpen, setNetworkOpen] = useState(false);

  return (
    <header className="flex h-11 shrink-0 items-center gap-2 border-b border-border bg-background px-4">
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
        <h1 className="m-0 truncate text-sm font-medium text-foreground">{title}</h1>
      </div>

      <Popover trigger="click" placement="bottomRight" open={networkOpen} onOpenChange={setNetworkOpen} content={<div className="flex w-64 flex-col gap-3">
        <label className="flex flex-col gap-1 text-xs"><span>{t("settings.defaultEvm")}</span><ChainSelect aria-label={t("settings.defaultEvm")} value={settings.preferredEvmChainKey} options={EVM_CHAIN_OPTIONS} onSelect={(key) => { settings.setPreferredEvmChainKey(key); setNetworkOpen(false); }} /></label>
        <label className="flex flex-col gap-1 text-xs"><span>{t("settings.defaultSolana")}</span><ChainSelect aria-label={t("settings.defaultSolana")} value={settings.preferredSolanaClusterKey} options={SOLANA_CLUSTER_OPTIONS} onSelect={(key) => { settings.setPreferredSolanaClusterKey(key); setNetworkOpen(false); }} /></label>
        <button type="button" className="self-start text-xs text-primary hover:underline" onClick={() => { setNetworkOpen(false); onSettings(); }}>{t("top.configureRpc")} →</button>
      </div>}><button
        type="button"
        title={t("top.network")}
        className="hidden h-8 min-w-0 items-center gap-2 rounded-md border border-border bg-card px-2.5 text-[13px] text-foreground transition-colors hover:border-primary/40 sm:flex"
      >
        <Network className="size-3.5 shrink-0 text-muted-foreground" aria-hidden />
        <span className="max-w-36 truncate">{networkName}</span>
      </button></Popover>

      <button type="button" aria-label={t("top.search")} title={`${t("top.search")} (Ctrl / ⌘ K)`} onClick={onSearch} className={iconButton}><Search className="size-4" /></button>
      <ThemeToggle />
      <LanguageToggle />
      <button type="button" aria-label={t("top.addressBook")} title={t("top.addressBook")} onClick={onAddressBook} className={iconButton}><BookUser className="size-4" /></button>

        <button aria-label={t("nav.logs")} title={t("nav.logs")} onClick={onLogs} className={iconButton}>
          <ScrollText className="size-4" />
        </button>

      <button aria-label={t("nav.settings")} title={t("nav.settings")} onClick={onSettings} className={iconButton}>
        <Settings2 className="size-4" />
      </button>
    </header>
  );
}
