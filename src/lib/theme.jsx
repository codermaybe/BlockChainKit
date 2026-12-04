import React, { createContext, useCallback, useContext, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { ConfigProvider, theme as antdTheme } from "antd";
import { createNativeThemeSync } from "../native/appearance.js";
import palette from "./themePalette.json";

const ThemeContext = createContext(null);
const STORAGE_KEY = "chainkit-theme";

const sharedTokens = {
  borderRadius: 6,
  borderRadiusLG: 8,
  fontSize: 13,
  lineHeight: 1.5,
  controlHeight: 32,
  motion: false,
  boxShadow: "none",
  boxShadowSecondary: "none",
  boxShadowTertiary: "none",
  // AntD 6 Popover/Tooltip filters are independent of the box-shadow tokens.
  dropShadowPopover: "none",
  fontFamily: '"PingFang SC", "Microsoft YaHei", "Noto Sans SC", "Segoe UI", sans-serif',
  fontFamilyCode: '"JetBrains Mono", "SFMono-Regular", Consolas, monospace',
};

function createAntdTheme(mode) {
  const colors = palette[mode];
  return {
    algorithm: mode === "dark" ? antdTheme.darkAlgorithm : antdTheme.defaultAlgorithm,
    token: {
      ...sharedTokens,
      colorPrimary: colors.primary,
      colorInfo: colors.primary,
      colorSuccess: colors.success,
      colorWarning: colors.warning,
      colorError: colors.destructive,
      colorBgBase: colors.background,
      colorBgLayout: colors.background,
      colorBgContainer: colors.card,
      colorBgElevated: colors.card,
      colorTextBase: colors.foreground,
      colorText: colors.foreground,
      colorTextSecondary: colors["muted-foreground"],
      colorTextTertiary: colors["muted-foreground"],
      colorBorder: colors.border,
      colorBorderSecondary: colors.border,
      colorFillAlter: colors.muted,
      colorLink: colors.primary,
    },
    components: {
      Button: { defaultShadow: "none", primaryShadow: "none", dangerShadow: "none", primaryColor: colors["primary-foreground"] },
      Input: { activeShadow: "none", errorActiveShadow: "none", warningActiveShadow: "none" },
      InputNumber: { activeShadow: "none", errorActiveShadow: "none", warningActiveShadow: "none" },
      Select: { activeOutlineColor: "transparent" },
    },
  };
}

// Stable configurations serve both the application and AntD's static holders.
const themes = { light: createAntdTheme("light"), dark: createAntdTheme("dark") };

export function ThemeProvider({ children }) {
  const [theme, setThemeState] = useState(() => {
    try { return window.localStorage.getItem(STORAGE_KEY) === "dark" ? "dark" : "light"; }
    catch { return "light"; }
  });
  const [nativeThemeError, setNativeThemeError] = useState(null);
  const sync = useRef(null);
  if (!sync.current) sync.current = createNativeThemeSync();

  useLayoutEffect(() => {
    document.documentElement.classList.toggle("dark", theme === "dark");
    document.documentElement.style.colorScheme = theme;
  }, [theme]);

  useEffect(() => {
    let active = true;
    setNativeThemeError(null);
    sync.current(theme).catch((error) => { if (active) setNativeThemeError(error); });
    return () => { active = false; };
  }, [theme]);

  const setTheme = useCallback((nextTheme) => {
    const normalized = nextTheme === "dark" ? "dark" : "light";
    setThemeState(normalized);
    try { window.localStorage.setItem(STORAGE_KEY, normalized); } catch { /* The current view still updates if preference storage is unavailable. */ }
  }, []);

  const value = useMemo(
    () => ({
      theme,
      nativeThemeError,
      isDark: theme === "dark",
      setTheme,
      toggleTheme: () => setTheme(theme === "dark" ? "light" : "dark"),
    }),
    [setTheme, theme, nativeThemeError]
  );

  useEffect(() => {
    ConfigProvider.config({
      holderRender: (node) => <ConfigProvider theme={themes[theme]} wave={{ disabled: true }}>{node}</ConfigProvider>,
    });
  }, [theme]);

  return (
    <ThemeContext.Provider value={value}>
      <ConfigProvider
        theme={themes[theme]}
        wave={{ disabled: true }}
      >
        {children}
      </ConfigProvider>
    </ThemeContext.Provider>
  );
}

export function useThemeMode() {
  const ctx = useContext(ThemeContext);
  if (!ctx) throw new Error("useThemeMode must be used within ThemeProvider");
  return ctx;
}
