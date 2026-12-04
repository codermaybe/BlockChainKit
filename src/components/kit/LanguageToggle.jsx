import React from "react";
import { Languages } from "lucide-react";
import { useI18n } from "../../lib/i18n.jsx";
import { cn, toolbarControl } from "./primitives.jsx";

export function LanguageToggle() {
  const { locale, setLocale, t } = useI18n();

  return (
    <button
      type="button"
      aria-label={t("lang.label")}
      aria-description={locale === "zh" ? "中文" : "English"}
      title={t("lang.label")}
      onClick={() => setLocale(locale === "zh" ? "en" : "zh")}
      className={cn(toolbarControl, "px-2")}
    >
      <Languages className="size-3.5" aria-hidden />
      <span className="text-xs font-medium">{locale === "zh" ? "中" : "EN"}</span>
    </button>
  );
}
