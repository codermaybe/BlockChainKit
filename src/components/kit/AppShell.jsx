import React, { useState } from "react";
import { Result } from "antd";
import DashboardPanel from "./DashboardPanel.jsx";
import Sidebar from "./Sidebar.jsx";
import Topbar from "./Topbar.jsx";
import GlobalSettingsDrawer from "../shared/GlobalSettingsDrawer.jsx";
import TaskLogDrawer from "../shared/TaskLogDrawer.jsx";
import { getEvmChainByKey } from "../../config/chainRegistry.js";
import { DEFAULT_SHELL_KEY, getShellContent, getShellGroup, getShellItem } from "../../config/shellNavigation.jsx";
import { useAppSettings } from "../../state/AppSettingsContext.jsx";
import { useTaskLog } from "../../state/TaskLogContext.jsx";
import { useI18n } from "../../lib/i18n.jsx";

export default function AppShell() {
  const settings = useAppSettings();
  const { errorCount } = useTaskLog();
  const { t } = useI18n();
  const [active, setActive] = useState(DEFAULT_SHELL_KEY);
  const [menuOpen, setMenuOpen] = useState(false);
  const [settingsOpen, setSettingsOpen] = useState(false);
  const [logsOpen, setLogsOpen] = useState(false);

  const current = getShellItem(active);
  const group = getShellGroup(active);
  const networkName = getEvmChainByKey(settings.preferredEvmChainKey || settings.preferredChainKey).name;

  const selectPanel = (id) => {
    setMenuOpen(false);
    if (id === "logs") return setLogsOpen(true);
    if (id === "settings") return setSettingsOpen(true);
    setActive(id);
  };

  function renderPanel() {
    if (active === "dashboard") return <DashboardPanel onSelect={selectPanel} networkName={networkName} />;

    const content = getShellContent(active);
    if (!content) return <Result status="404" title={t("ph.ready")} />;
    return (
      <>
        <div className="mb-4">
          <h1 className="m-0 text-lg font-semibold tracking-tight text-foreground">{t(current.labelKey)}</h1>
          {current.descKey ? <p className="m-0 mt-1 text-sm text-muted-foreground">{t(current.descKey)}</p> : null}
        </div>
        {content}
      </>
    );
  }

  return (
    <div className="flex h-screen overflow-hidden bg-background text-foreground">
      <Sidebar active={active} onSelect={selectPanel} open={menuOpen} onClose={() => setMenuOpen(false)} />
      <div className="flex min-w-0 flex-1 flex-col">
        <Topbar
          group={active === "dashboard" ? null : group && t(group.labelKey)}
          title={current?.labelKey ? t(current.labelKey) : t("nav.dashboard")}
          networkName={networkName}
          errorCount={errorCount}
          onMenu={() => setMenuOpen(true)}
          onLogs={() => setLogsOpen(true)}
          onSettings={() => setSettingsOpen(true)}
        />
        <main className="min-h-0 flex-1 overflow-y-auto">
          <div key={active} className="animate-shell-in @container mx-auto w-full max-w-[1480px] px-4 py-5 lg:px-6">
            {renderPanel()}
          </div>
        </main>
      </div>
      <GlobalSettingsDrawer open={settingsOpen} onClose={() => setSettingsOpen(false)} />
      <TaskLogDrawer open={logsOpen} onClose={() => setLogsOpen(false)} />
    </div>
  );
}
