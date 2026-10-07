import React, { createContext, useCallback, useContext, useEffect, useMemo, useState } from "react";
import { ConfigProvider, theme as antdTheme } from "antd";

const ThemeContext = createContext(null);
const STORAGE_KEY = "chainkit-theme";

const sharedTokens = {
  borderRadius: 6,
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
  };
}

export function ThemeProvider({ children }) {
  const [theme, setThemeState] = useState("light");

  useEffect(() => {
    const saved = typeof window !== "undefined" ? window.localStorage.getItem(STORAGE_KEY) : null;
    const nextTheme = saved === "dark" ? "dark" : "light";
    setThemeState(nextTheme);
    document.documentElement.classList.toggle("dark", nextTheme === "dark");
  }, []);

  const setTheme = useCallback((nextTheme) => {
    const normalized = nextTheme === "dark" ? "dark" : "light";
    setThemeState(normalized);
    document.documentElement.classList.toggle("dark", normalized === "dark");
    if (typeof window !== "undefined") window.localStorage.setItem(STORAGE_KEY, normalized);
  }, []);

  const value = useMemo(
    () => ({
      theme,
      isDark: theme === "dark",
      setTheme,
      toggleTheme: () => setTheme(theme === "dark" ? "light" : "dark"),
    }),
    [setTheme, theme]
  );

  useEffect(() => {
    ConfigProvider.config({
      holderRender: (node) => <ConfigProvider theme={getAntdTheme(theme)}>{node}</ConfigProvider>,
    });
  }, [theme]);

  return (
    <ThemeContext.Provider value={value}>
      <ConfigProvider
        theme={getAntdTheme(theme)}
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
