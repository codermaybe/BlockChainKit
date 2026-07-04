import React, { useState } from "react";
import { Result } from "antd";
import DashboardPanel from "./DashboardPanel.jsx";
import Sidebar from "./Sidebar.jsx";
import Topbar from "./Topbar.jsx";
import GlobalSettingsDrawer from "../shared/GlobalSettingsDrawer.jsx";
import TaskLogDrawer from "../shared/TaskLogDrawer.jsx";
import { getEvmChainByKey } from "../../config/chainRegistry.js";
import { DEFAULT_SHELL_KEY, getShellContent, getShellItem } from "../../config/shellNavigation.jsx";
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
  const networkName = getEvmChainByKey(settings.preferredEvmChainKey || settings.preferredChainKey).name;

  const selectPanel = (id) => {
    if (id === "logs") {
      setLogsOpen(true);
      setMenuOpen(false);
      return;
    }
    if (id === "settings" || id === "networks") {
      setSettingsOpen(true);
      setMenuOpen(false);
      return;
    }
    setActive(id);
    setMenuOpen(false);
  };

  function renderPanel() {
    if (active === "dashboard") return <DashboardPanel onSelect={selectPanel} />;

    const content = getShellContent(active);
    return content || <Result status="404" title={t("ph.ready")} />;
  }

  return (
    <div className="flex h-screen overflow-hidden bg-background text-foreground">
      <Sidebar
        active={active}
        onSelect={selectPanel}
        open={menuOpen}
        onClose={() => setMenuOpen(false)}
        networkName={networkName}
      />
      <div className="flex min-w-0 flex-1 flex-col">
        <Topbar
          title={current?.labelKey ? t(current.labelKey) : t("nav.dashboard")}
          networkName={networkName}
          errorCount={errorCount}
          onMenu={() => setMenuOpen(true)}
          onLogs={() => setLogsOpen(true)}
          onSettings={() => setSettingsOpen(true)}
        />
        <main className="min-h-0 flex-1 overflow-y-auto p-4 lg:p-6">
          <div key={active} className="animate-shell-in">
            {renderPanel()}
          </div>
        </main>
      </div>
      <GlobalSettingsDrawer open={settingsOpen} onClose={() => setSettingsOpen(false)} />
      <TaskLogDrawer open={logsOpen} onClose={() => setLogsOpen(false)} />
    </div>
  );
}
