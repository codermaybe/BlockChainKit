import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { I18nProvider } from "../../lib/i18n.jsx";
import { ThemeProvider } from "../../lib/theme.jsx";
import DashboardPanel from "./DashboardPanel.jsx";
import Topbar from "./Topbar.jsx";

const settings = vi.hoisted(() => ({
  preferredEvmChainKey: "eth-mainnet",
  preferredSolanaClusterKey: "sol-mainnet",
  setPreferredEvmChainKey: vi.fn(),
  setPreferredSolanaClusterKey: vi.fn(),
}));
vi.mock("../../state/AppSettingsContext.jsx", () => ({ useAppSettings: () => settings }));
vi.mock("../../native/appearance.js", () => ({ createNativeThemeSync: () => () => Promise.resolve() }));

beforeEach(() => {
  vi.clearAllMocks();
  localStorage.setItem("chainkit-locale", "en");
  localStorage.removeItem("chainkit-theme");
});
afterEach(() => {
  cleanup();
  localStorage.clear();
  document.documentElement.classList.remove("dark");
  document.documentElement.style.removeProperty("color-scheme");
  document.documentElement.removeAttribute("lang");
});
function mountTopbar(props = {}) {
  return render(<I18nProvider><ThemeProvider><Topbar title="RPC Console" networkName="Ethereum Mainnet" {...props} /></ThemeProvider></I18nProvider>);
}

it("returns focus to the network trigger when its configuration is dismissed by keyboard", async () => {
  mountTopbar();
  const trigger = screen.getByRole("button", { name: "Default network: Ethereum Mainnet" });
  trigger.focus();
  fireEvent.click(trigger);
  const panel = await screen.findByRole("dialog", { name: "Default network" });
  await waitFor(() => expect(panel).toHaveFocus());
  expect(trigger).toHaveAttribute("aria-expanded", "true");
  expect(document.getElementById(trigger.getAttribute("aria-controls"))).toBe(panel);
  fireEvent.keyDown(panel, { key: "Escape" });
  await waitFor(() => expect(screen.queryByRole("dialog", { name: "Default network" })).not.toBeInTheDocument());
  expect(trigger).toHaveFocus();
  expect(trigger).toHaveAttribute("aria-expanded", "false");
  expect(settings.setPreferredEvmChainKey).not.toHaveBeenCalled();
  expect(settings.setPreferredSolanaClusterKey).not.toHaveBeenCalled();
});

it("dismisses the network list before its parent environment dialog without changing the network", async () => {
  mountTopbar();
  const trigger = screen.getByRole("button", { name: "Default network: Ethereum Mainnet" });
  fireEvent.click(trigger);
  const panel = await screen.findByRole("dialog", { name: "Default network" });
  await waitFor(() => expect(panel).toHaveFocus());
  const chain = within(panel).getByRole("combobox", { name: "Default EVM chain" });
  fireEvent.mouseDown(chain);
  await waitFor(() => expect(chain).toHaveAttribute("aria-expanded", "true"));
  await waitFor(() => expect(chain).toHaveFocus());
  fireEvent.keyDown(chain, { key: "Escape", code: "Escape", keyCode: 27, which: 27 });
  await waitFor(() => expect(chain).toHaveAttribute("aria-expanded", "false"));
  expect(panel).toBeVisible();
  expect(trigger).toHaveAttribute("aria-expanded", "true");
  fireEvent.keyDown(chain, { key: "Escape", code: "Escape", keyCode: 27, which: 27 });
  await waitFor(() => expect(trigger).toHaveAttribute("aria-expanded", "false"));
  expect(trigger).toHaveFocus();
  expect(settings.setPreferredEvmChainKey).not.toHaveBeenCalled();
  expect(settings.setPreferredSolanaClusterKey).not.toHaveBeenCalled();
});

it("closes environment selection and restores focus after a keyboard network choice", async () => {
  mountTopbar();
  const trigger = screen.getByRole("button", { name: "Default network: Ethereum Mainnet" });
  fireEvent.click(trigger);
  const panel = await screen.findByRole("dialog", { name: "Default network" });
  const cluster = within(panel).getAllByRole("combobox")[1];
  fireEvent.mouseDown(cluster);
  fireEvent.keyDown(cluster, { key: "ArrowDown" });
  fireEvent.keyDown(cluster, { key: "Enter" });
  expect(settings.setPreferredSolanaClusterKey).toHaveBeenCalledWith("sol-devnet");
  expect(settings.setPreferredEvmChainKey).not.toHaveBeenCalled();
  await waitFor(() => expect(trigger).toHaveAttribute("aria-expanded", "false"));
  expect(trigger).toHaveFocus();
});

it("keeps localized environment and task commands available after switching language", async () => {
  const onSettings = vi.fn();
  const onLogs = vi.fn();
  mountTopbar({ onSettings, onLogs });
  fireEvent.click(screen.getByRole("button", { name: "Language" }));
  expect(screen.getByRole("button", { name: "默认网络: Ethereum Mainnet" })).toBeInTheDocument();
  fireEvent.click(screen.getByRole("button", { name: "任务中心" }));
  expect(onLogs).toHaveBeenCalledOnce();
  fireEvent.click(screen.getByRole("button", { name: "默认网络: Ethereum Mainnet" }));
  fireEvent.click(await screen.findByRole("button", { name: /配置自定义 RPC/ }));
  expect(onSettings).toHaveBeenCalledOnce();
  await waitFor(() => expect(screen.queryByRole("dialog", { name: "默认网络" })).not.toBeInTheDocument());
});

it("makes dashboard descriptions available without obscuring tool names or bypassing shell routing", () => {
  const onSelect = vi.fn();
  render(<I18nProvider><DashboardPanel onSelect={onSelect} /></I18nProvider>);
  const transfer = screen.getByRole("button", { name: "Transfer", exact: true });
  expect(transfer).toHaveAccessibleDescription("Prepare a transaction plan and review it before broadcasting.");
  fireEvent.click(transfer);
  fireEvent.click(screen.getByRole("button", { name: "Networks & credentials" }));
  fireEvent.click(screen.getByRole("button", { name: "Open task center" }));
  expect(onSelect.mock.calls).toEqual([["transfer"], ["settings"], ["logs"]]);
});
