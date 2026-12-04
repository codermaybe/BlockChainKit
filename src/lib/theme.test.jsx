import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { createNativeThemeSync } from "../native/appearance.js";
import { ThemeToggle } from "../components/kit/ThemeToggle.jsx";
import { I18nProvider } from "./i18n.jsx";
import { ThemeProvider, useThemeMode } from "./theme.jsx";

vi.mock("../native/appearance.js", () => ({ createNativeThemeSync: vi.fn() }));
vi.mock("antd", () => {
  const ConfigProvider = ({ children }) => children;
  ConfigProvider.config = vi.fn();
  return { ConfigProvider, theme: { darkAlgorithm: "dark", defaultAlgorithm: "light" } };
});
let sync;
beforeEach(() => {
  vi.resetAllMocks(); localStorage.clear(); document.documentElement.classList.remove("dark");
  sync = vi.fn().mockResolvedValue(); createNativeThemeSync.mockReturnValue(sync);
  localStorage.setItem("chainkit-locale", "zh");
});
afterEach(() => {
  cleanup();
  localStorage.clear();
  document.documentElement.classList.remove("dark");
  document.documentElement.style.removeProperty("color-scheme");
});
function State() { const { theme } = useThemeMode(); return <output>{theme}</output>; }
function mount() { return render(<I18nProvider><ThemeProvider><ThemeToggle /><State /></ThemeProvider></I18nProvider>); }

it("restores the saved preference before initial native synchronization", async () => {
  localStorage.setItem("chainkit-theme", "dark"); mount();
  expect(screen.getByText("dark")).toBeInTheDocument();
  expect(screen.getByRole("button", { name: "切换主题" })).toHaveAttribute("aria-pressed", "true");
  expect(document.documentElement).toHaveClass("dark");
  expect(document.documentElement.style.colorScheme).toBe("dark");
  await waitFor(() => expect(sync).toHaveBeenCalledWith("dark"));
  expect(sync).not.toHaveBeenCalledWith("light");
  fireEvent.click(screen.getByRole("button", { name: "切换主题" }));
  await waitFor(() => expect(sync).toHaveBeenLastCalledWith("light"));
  expect(localStorage.getItem("chainkit-theme")).toBe("light");
});

it("shows a failed native synchronization at the toggle and clears it after another preference", async () => {
  sync.mockRejectedValueOnce(new Error("native unavailable")); mount();
  const toggle = await screen.findByRole("button", { name: "切换主题 · 原生窗口主题未同步" });
  expect(toggle).toHaveAttribute("title", "切换主题 · 原生窗口主题未同步");
  expect(sync).toHaveBeenCalledTimes(1);
  fireEvent.click(toggle);
  await screen.findByRole("button", { name: "切换主题" });
  expect(screen.getByText("dark")).toBeInTheDocument();
});

it("does not surface a stale native failure after a newer preference succeeds", async () => {
  let rejectPrevious;
  sync.mockReturnValueOnce(new Promise((_, reject) => { rejectPrevious = reject; }));
  mount();
  fireEvent.click(screen.getByRole("button", { name: "切换主题" }));
  await waitFor(() => expect(sync).toHaveBeenLastCalledWith("dark"));
  await act(async () => { rejectPrevious(new Error("previous preference failed")); });
  expect(screen.getByRole("button", { name: "切换主题" })).toHaveAttribute("aria-pressed", "true");
  expect(screen.queryByRole("button", { name: /原生窗口主题未同步/ })).not.toBeInTheDocument();
  expect(sync).toHaveBeenCalledTimes(2);
});
