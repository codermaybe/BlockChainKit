import React from "react";
import { Languages } from "lucide-react";
import { useI18n } from "../../lib/i18n.jsx";
import { cn } from "./primitives.jsx";

export function LanguageToggle() {
  const { locale, setLocale, t } = useI18n();

  return (
    <button
      type="button"
      aria-label={t("lang.label")}
      onClick={() => setLocale(locale === "zh" ? "en" : "zh")}
      className={cn(
        "flex h-9 items-center gap-1.5 rounded-lg border border-border bg-card px-2.5 text-muted-foreground",
        "transition-colors hover:border-primary/40 hover:text-primary"
      )}
    >
      <Languages className="size-4" />
      <span className="font-mono text-xs font-medium">{locale === "zh" ? "中" : "EN"}</span>
    </button>
  );
}
