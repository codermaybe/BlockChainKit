import React from "react";
import { Moon, Sun } from "lucide-react";
import { useI18n } from "../../lib/i18n.jsx";
import { useThemeMode } from "../../lib/theme.jsx";
import { cn } from "./primitives.jsx";

export function ThemeToggle() {
  const { t } = useI18n();
  const { isDark, toggleTheme } = useThemeMode();

  return (
    <button
      type="button"
      aria-label={t("theme.toggle")}
      title={t("theme.toggle")}
      onClick={toggleTheme}
      className={cn(
        "flex size-8 items-center justify-center rounded-md border border-border bg-card text-muted-foreground",
        "transition-colors hover:border-primary/40 hover:text-foreground"
      )}
    >
      {isDark ? <Sun className="size-4" /> : <Moon className="size-4" />}
    </button>
  );
}
