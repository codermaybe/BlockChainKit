import React, { createContext, useCallback, useContext, useEffect, useMemo, useRef, useState } from "react";
import { ConfigProvider, theme as antdTheme } from "antd";
import { createNativeThemeSync } from "../native/appearance.js";

const ThemeContext = createContext(null);
const STORAGE_KEY = "chainkit-theme";

const sharedTokens = {
  borderRadius: 6,
  controlHeight: 32,
  motion: false,
  boxShadow: "none",
  boxShadowSecondary: "none",
  boxShadowTertiary: "none",
  fontFamily: '"PingFang SC", "Microsoft YaHei", "Noto Sans SC", "Segoe UI", sans-serif',
  fontFamilyCode: '"JetBrains Mono", "SFMono-Regular", Consolas, monospace',
};

const lightTokens = {
  colorPrimary: "#1d8fbd",
  colorBgBase: "#f7f9fb",
  colorBgContainer: "#ffffff",
  colorTextBase: "#172033",
  colorBorder: "#dfe5ec",
  ...sharedTokens,
};

const darkTokens = {
  colorPrimary: "#7fd9ff",
  colorBgBase: "#171b27",
  colorBgContainer: "#202635",
  colorTextBase: "#f0f4f8",
  colorBorder: "rgba(255,255,255,0.1)",
  ...sharedTokens,
};

function getAntdTheme(theme) {
  return {
    algorithm: theme === "dark" ? antdTheme.darkAlgorithm : antdTheme.defaultAlgorithm,
    token: theme === "dark" ? darkTokens : lightTokens,
    components: {
      Button: { defaultShadow: "none", primaryShadow: "none", dangerShadow: "none" },
      Input: { activeShadow: "none", errorActiveShadow: "none", warningActiveShadow: "none" },
      InputNumber: { activeShadow: "none", errorActiveShadow: "none", warningActiveShadow: "none" },
      Select: { activeOutlineColor: "transparent" },
    },
  };
}

export function ThemeProvider({ children }) {
  const [theme, setThemeState] = useState(() => {
    try { return window.localStorage.getItem(STORAGE_KEY) === "dark" ? "dark" : "light"; }
    catch { return "light"; }
  });
  const [nativeThemeError, setNativeThemeError] = useState(null);
  const sync = useRef(null);
  if (!sync.current) sync.current = createNativeThemeSync();

  useEffect(() => {
    document.documentElement.classList.toggle("dark", theme === "dark");
    document.documentElement.style.colorScheme = theme;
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
      holderRender: (node) => <ConfigProvider theme={getAntdTheme(theme)} wave={{ disabled: true }}>{node}</ConfigProvider>,
    });
  }, [theme]);

  return (
    <ThemeContext.Provider value={value}>
      <ConfigProvider
        theme={getAntdTheme(theme)}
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
