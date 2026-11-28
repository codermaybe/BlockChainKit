import React from "react";
import { AlertTriangle, Moon, Sun } from "lucide-react";
import { useI18n } from "../../lib/i18n.jsx";
import { useThemeMode } from "../../lib/theme.jsx";
import { cn } from "./primitives.jsx";

export function ThemeToggle() {
  const { t } = useI18n();
  const { isDark, toggleTheme, nativeThemeError } = useThemeMode();
  const label = nativeThemeError ? `${t("theme.toggle")} · ${t("theme.nativeSyncFailed")}` : t("theme.toggle");

  return (
    <button
      type="button"
      aria-label={label}
      title={label}
      onClick={toggleTheme}
      className={cn(
        "relative flex size-8 items-center justify-center rounded-md border border-border bg-card text-muted-foreground",
        "transition-colors hover:border-primary/40 hover:text-foreground"
      )}
    >
      {isDark ? <Sun className="size-4" /> : <Moon className="size-4" />}
      {nativeThemeError && <AlertTriangle aria-hidden className="absolute -right-1 -top-1 size-3 text-amber-500" />}
    </button>
  );
}
