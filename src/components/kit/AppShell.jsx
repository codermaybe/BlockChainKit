import { AddressBookProvider } from "../../state/AddressBookContext.jsx";
import React, { lazy, memo, Suspense, useCallback, useEffect, useMemo, useRef, useState, useTransition } from "react";
import DashboardPanel from "./DashboardPanel.jsx";
import Sidebar from "./Sidebar.jsx";
import Topbar from "./Topbar.jsx";
import { getEvmChainByKey, getSolanaClusterByKey } from "../../config/chainRegistry.js";
import { DEFAULT_SHELL_KEY, getShellContent, getShellGroup, getShellItem } from "../../config/shellNavigation.jsx";
import { useAppSettings } from "../../state/AppSettingsContext.jsx";
import { TaskCenterContext } from "../../state/TaskCenterContext.jsx";
import { ToolActivityProvider } from "../../state/ToolLifecycleContext.jsx";
import { ToolNavigationContext } from "../../state/ToolNavigationContext.jsx";
import { useI18n } from "../../lib/i18n.jsx";
import { readDebugClipboard } from "../../native/debugClipboard.js";

const AddressBookDrawer = lazy(() => import("../shared/AddressBookDrawer.jsx"));
const CommandPalette = lazy(() => import("./CommandPalette.jsx"));
const GlobalSettingsDrawer = lazy(() => import("../shared/GlobalSettingsDrawer.jsx"));
const TaskLogDrawer = lazy(() => import("../shared/TaskLogDrawer.jsx"));
const LAST_TOOL_KEY = "chainkit-active-tool";

function initialTool() {
  try {
    const id = window.localStorage.getItem(LAST_TOOL_KEY);
    if (getShellItem(id)?.toolKey) return getShellItem(id).id || id;
  } catch { /* A preference is optional; drafts never go into browser storage. */ }
  return DEFAULT_SHELL_KEY;
}

// Retain only committed pages, so an abandoned lazy import cannot block a
// later navigation as an unfinished hidden page.
const ToolPage = memo(function ToolPage({ id, active, onSelect, onVisit, navigation }) {
  useEffect(() => onVisit(id), [id, onVisit]);
  return <div className="tool-page" hidden={!active} data-tool-page={id}>
    <ToolActivityProvider active={active}>
      <ToolNavigationContext.Provider value={navigation}>
        {id === "dashboard" ? <DashboardPanel onSelect={onSelect} /> : getShellContent(id, { active })}
      </ToolNavigationContext.Provider>
    </ToolActivityProvider>
  </div>;
});

function RetainedDrawer({ open, onVisit, children }) {
  useEffect(() => onVisit(), [onVisit]);
  return <ToolActivityProvider active={open}>{children}</ToolActivityProvider>;
}

function ToolLoading() {
  return <div role="status" aria-busy="true" className="p-4 text-xs text-muted-foreground">…</div>;
}

export default function AppShell() {
  const settings = useAppSettings();
  const { t } = useI18n();
  const [active, setActive] = useState(initialTool);
  const [ready, setReady] = useState(() => active === DEFAULT_SHELL_KEY);
  const [visited, setVisited] = useState([]);
  const [pending, startTransition] = useTransition();
  const [addressBookOpen, setAddressBookOpen] = useState(false);
  const [paletteOpen, setPaletteOpen] = useState(false);
  const [paletteVisited, setPaletteVisited] = useState(false);
  const [clipboardRequest, setClipboardRequest] = useState(null);
  const clipboardSequence = useRef(0);
  const openPalette = useCallback(() => { setPaletteVisited(true); setPaletteOpen(true); }, []);
  useEffect(() => {
    const key = event => {
      if (!(event.ctrlKey || event.metaKey) || event.key.toLowerCase() !== "k" || event.isComposing || event.repeat) return;
      event.preventDefault(); openPalette();
      const sequence = ++clipboardSequence.current;
      setClipboardRequest(null);
      readDebugClipboard().then(value => {
        if (sequence === clipboardSequence.current) setClipboardRequest({ sequence, value });
      }, () => {
        if (sequence === clipboardSequence.current) setClipboardRequest({ sequence, unavailable: true });
      });
    };
    window.addEventListener("keydown", key);
    return () => window.removeEventListener("keydown", key);
  }, [openPalette]);
  const [menuOpen, setMenuOpen] = useState(false);
  const [settingsOpen, setSettingsOpen] = useState(false);
  const [settingsVisited, setSettingsVisited] = useState(false);
  const [logsOpen, setLogsOpen] = useState(false);
  const [selectionRequest, setSelectionRequest] = useState(null);
  const [navigationRequest, setNavigationRequest] = useState(() => {
    try {
      const id = window.localStorage.getItem(LAST_TOOL_KEY);
      const tab = getShellItem(id)?.props?.initialTab;
      return tab ? { id, token: "restore", payload: { codecTab: tab } } : null;
    } catch { return null; }
  });
  const [logsVisited, setLogsVisited] = useState(false);
  const visitTool = useCallback((id) => setVisited(previous => previous.includes(id) ? previous : [...previous, id]), []);
  const visitSettings = useCallback(() => setSettingsVisited(true), []);
  const visitLogs = useCallback(() => setLogsVisited(true), []);
  const openSettings = useCallback(() => startTransition(() => setSettingsOpen(true)), [startTransition]);
  const openTask = useCallback((id) => startTransition(() => {
    setSelectionRequest(id == null ? null : { id });
    setLogsOpen(true);
  }), [startTransition]);

  // Commit a normal loading view before restoring a lazy tool. Its transition
  // can then keep that view visible without first committing a fallback.
  useEffect(() => { if (!ready) startTransition(() => setReady(true)); }, [ready, startTransition]);

  useEffect(() => {
    try { window.localStorage.setItem(LAST_TOOL_KEY, active); } catch { /* Optional preference. */ }
  }, [active]);

  const current = getShellItem(active);
  const group = getShellGroup(active);
  const networkName = active === "solana" ? getSolanaClusterByKey(settings.preferredSolanaClusterKey).name : getEvmChainByKey(settings.preferredEvmChainKey || settings.preferredChainKey).name;

  const selectPanel = useCallback((id, payload) => {
    setMenuOpen(false);
    if (id === "address-book") { setAddressBookOpen(true); return; }
    if (id === "logs") return openTask();
    if (id === "settings") return openSettings();
    if (id !== "dashboard" && !getShellItem(id)?.toolKey) return;
    const item = getShellItem(id);
    startTransition(() => {
      setLogsOpen(false);
      setSettingsOpen(false);
      setNavigationRequest({ id, token: globalThis.crypto.randomUUID(), payload: { ...(item?.props?.initialTab ? { codecTab: item.props.initialTab } : {}), ...payload } });
      setActive(item?.id || id); setReady(true);
    });
  }, [openSettings, openTask, startTransition]);
  const consumeNavigation = useCallback(token => setNavigationRequest(current => current?.token === token ? null : current), []);
  // Drawers and unrelated retained pages need stable actions, not every handoff.
  const navigationActions = useMemo(() => ({ navigate: selectPanel, request: null, consume: consumeNavigation }), [selectPanel, consumeNavigation]);
  const pageNavigation = useMemo(() => ({ ...navigationActions, request: navigationRequest }), [navigationActions, navigationRequest]);
  const requestPage = navigationRequest && getShellItem(navigationRequest.id)?.id;
  const pages = visited.includes(active) ? visited : [...visited, active];

  return (
    <AddressBookProvider><ToolNavigationContext.Provider value={navigationActions}><TaskCenterContext.Provider value={openTask}><div className="flex h-screen overflow-hidden bg-background text-foreground">
      <Sidebar active={active} onSelect={selectPanel} open={menuOpen} onClose={() => setMenuOpen(false)} />
      <div className="flex min-w-0 flex-1 flex-col">
        <Topbar
          group={active === "dashboard" ? null : group && t(group.labelKey)}
          title={current?.labelKey ? t(current.labelKey) : t("nav.dashboard")}
          networkName={networkName}
          onSearch={openPalette}
          onAddressBook={() => setAddressBookOpen(true)}
          onMenu={() => setMenuOpen(true)}
          onLogs={() => openTask()}
          onSettings={openSettings}
        />
        <main className="workbench-main min-h-0 flex-1 overflow-hidden" aria-busy={pending || !ready}>
          <Suspense fallback={<ToolLoading />}>
            {ready ? pages.map(id => <ToolPage key={id} id={id} active={active === id} onSelect={selectPanel} onVisit={visitTool} navigation={id === requestPage ? pageNavigation : navigationActions} />) : <ToolLoading />}
          </Suspense>
        </main>
      </div>
      <Suspense fallback={null}>{addressBookOpen && <AddressBookDrawer open onClose={() => setAddressBookOpen(false)} />}</Suspense>
      <Suspense fallback={null}>{paletteVisited && <CommandPalette open={paletteOpen} clipboardRequest={clipboardRequest} onClose={() => { clipboardSequence.current++; setClipboardRequest(null); setPaletteOpen(false); }} onSelect={selectPanel} />}</Suspense>
      <Suspense fallback={null}>
        {(settingsOpen || settingsVisited) && <RetainedDrawer open={settingsOpen} onVisit={visitSettings}><GlobalSettingsDrawer open={settingsOpen} onClose={() => setSettingsOpen(false)} /></RetainedDrawer>}
      </Suspense>
      <Suspense fallback={null}>
        {(logsOpen || logsVisited) && <RetainedDrawer open={logsOpen} onVisit={visitLogs}><TaskLogDrawer selectionRequest={selectionRequest} open={logsOpen} onClose={() => setLogsOpen(false)} /></RetainedDrawer>}
      </Suspense>
    </div></TaskCenterContext.Provider></ToolNavigationContext.Provider></AddressBookProvider>
  );
}
