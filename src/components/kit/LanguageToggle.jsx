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
      title={t("lang.label")}
      onClick={() => setLocale(locale === "zh" ? "en" : "zh")}
      className={cn(
        "flex h-8 items-center gap-1 rounded-md border border-border bg-card px-2 text-muted-foreground",
        "transition-colors hover:border-primary/40 hover:text-foreground"
      )}
    >
      <Languages className="size-3.5" />
      <span className="text-xs font-medium">{locale === "zh" ? "中" : "EN"}</span>
    </button>
  );
}
