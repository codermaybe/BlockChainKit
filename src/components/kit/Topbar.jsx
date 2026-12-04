import React, { useId, useRef, useState } from "react";
import { Popover } from "antd";
import { EVM_CHAIN_OPTIONS, SOLANA_CLUSTER_OPTIONS } from "../../config/chainRegistry.js";
import { useAppSettings } from "../../state/AppSettingsContext.jsx";
import { BookUser, ChevronRight, Menu, Network, ScrollText, Search, Settings2 } from "lucide-react";
import { LanguageToggle } from "./LanguageToggle.jsx";
import { ThemeToggle } from "./ThemeToggle.jsx";
import { useI18n } from "../../lib/i18n.jsx";
import ChainSelect from "../shared/ChainSelect.jsx";
import { cn, toolbarControl } from "./primitives.jsx";

const iconButton = cn(toolbarControl, "size-8 shrink-0");

export default function Topbar({ group, title, networkName, onMenu, onLogs, onSettings, onSearch, onAddressBook }) {
  const { t } = useI18n();
  const settings = useAppSettings();
  const [networkOpen, setNetworkOpen] = useState(false);
  const networkPanelId = useId();
  const networkTrigger = useRef(null);
  const networkPanel = useRef(null);
  const closeNetwork = () => {
    setNetworkOpen(false);
    networkTrigger.current?.focus();
  };

  return (
    <header className="flex min-h-11 shrink-0 flex-wrap items-center gap-2 border-b border-border bg-background px-3 py-1.5 sm:px-4">
      <div className="flex min-w-0 basis-64 grow items-center gap-2">
        <button type="button" aria-label={t("top.sidebarToggle")} onClick={onMenu} className={cn(iconButton, "md:hidden")}>
          <Menu className="size-4" aria-hidden />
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

        <Popover trigger="click" placement="bottomRight" open={networkOpen} onOpenChange={setNetworkOpen} afterOpenChange={(open) => { if (open) networkPanel.current?.focus(); }} content={<div ref={networkPanel} id={networkPanelId} role="dialog" tabIndex={-1} aria-label={t("top.network")} className="flex w-64 max-w-full flex-col gap-3" onKeyDownCapture={(event) => {
          if (event.key === "Escape" && event.target.closest('[role="combobox"]')?.getAttribute("aria-expanded") !== "true") {
            event.stopPropagation();
            closeNetwork();
          }
        }}>
        <label className="flex flex-col gap-1 text-xs"><span>{t("settings.defaultEvm")}</span><ChainSelect aria-label={t("settings.defaultEvm")} value={settings.preferredEvmChainKey} options={EVM_CHAIN_OPTIONS} onSelect={(key) => { settings.setPreferredEvmChainKey(key); closeNetwork(); }} /></label>
        <label className="flex flex-col gap-1 text-xs"><span>{t("settings.defaultSolana")}</span><ChainSelect aria-label={t("settings.defaultSolana")} value={settings.preferredSolanaClusterKey} options={SOLANA_CLUSTER_OPTIONS} onSelect={(key) => { settings.setPreferredSolanaClusterKey(key); closeNetwork(); }} /></label>
        <button type="button" className="self-start rounded text-xs text-primary hover:underline" onClick={() => { setNetworkOpen(false); onSettings(); }}>{t("top.configureRpc")} →</button>
      </div>}><button
        type="button"
        ref={networkTrigger}
        aria-label={`${t("top.network")}: ${networkName}`}
        aria-expanded={networkOpen}
        aria-controls={networkOpen ? networkPanelId : undefined}
        aria-haspopup="dialog"
        title={t("top.network")}
        className={cn(toolbarControl, "min-w-0 max-w-40 shrink px-2.5 text-xs text-foreground")}
      >
        <Network className="size-3.5 shrink-0 text-muted-foreground" aria-hidden />
        <span className="truncate">{networkName}</span>
      </button></Popover>
      </div>

      <div className="ml-auto flex flex-wrap items-center justify-end gap-2">

      <button type="button" aria-label={t("top.search")} aria-keyshortcuts="Control+k Meta+k" title={`${t("top.search")} (Ctrl / ⌘ K)`} onClick={onSearch} className={iconButton}><Search className="size-4" aria-hidden /></button>
      <ThemeToggle />
      <LanguageToggle />
      <button type="button" aria-label={t("top.addressBook")} title={t("top.addressBook")} onClick={onAddressBook} className={iconButton}><BookUser className="size-4" aria-hidden /></button>
      <button type="button" aria-label={t("nav.logs")} title={t("nav.logs")} onClick={onLogs} className={iconButton}>
        <ScrollText className="size-4" aria-hidden />
      </button>
      <button type="button" aria-label={t("nav.settings")} title={t("nav.settings")} onClick={onSettings} className={iconButton}>
        <Settings2 className="size-4" aria-hidden />
      </button>
      </div>
    </header>
  );
}
