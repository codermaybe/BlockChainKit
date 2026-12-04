import React from "react";
import { AlertTriangle, Moon, Sun } from "lucide-react";
import { useI18n } from "../../lib/i18n.jsx";
import { useThemeMode } from "../../lib/theme.jsx";
import { cn, toolbarControl } from "./primitives.jsx";

export function ThemeToggle() {
  const { t } = useI18n();
  const { isDark, toggleTheme, nativeThemeError } = useThemeMode();
  const label = nativeThemeError ? `${t("theme.toggle")} · ${t("theme.nativeSyncFailed")}` : t("theme.toggle");

  return (
    <button
      type="button"
      aria-label={label}
      title={label}
      aria-pressed={isDark}
      onClick={toggleTheme}
      className={cn(toolbarControl, "relative size-8")}
    >
      {isDark ? <Sun className="size-4" aria-hidden /> : <Moon className="size-4" aria-hidden />}
      {nativeThemeError && <AlertTriangle aria-hidden className="absolute -right-1 -top-1 size-3 text-warning" />}
    </button>
  );
}
