import React from "react";
import { Alert, Input, message } from "antd";
import { useI18n } from "../../lib/i18n.jsx";

function maskValue(value) {
  if (!value) return "";
  if (value.length <= 12) return "********";
  return `${value.slice(0, 6)}...${value.slice(-6)}`;
}

// Label row carries show/copy/clear as text actions so the field stays one line tall.
export default function SensitiveField({
  label,
  value = "",
  revealed = false,
  setValue,
  toggleReveal,
  clear,
  placeholder,
  multiline = false,
  readOnly = false,
  disabled = false,
  showWarning = true,
  hint,
}) {
  const { t } = useI18n();
  const displayValue = revealed ? value : maskValue(value);

  const handleCopy = async () => {
    if (!value) {
      message.warning(t("sensitive.noContent"));
      return;
    }
    try {
      await navigator.clipboard.writeText(value);
      message.success(t("sensitive.copySuccess"));
    } catch {
      message.error(t("sensitive.copyFailed"));
    }
  };

  const inputProps = {
    value: readOnly ? displayValue : value,
    onChange: (event) => setValue?.(event.target.value),
    placeholder: placeholder || t("sensitive.placeholder"),
    readOnly,
    disabled,
    "aria-label": label || t("sensitive.label"),
    autoComplete: "off",
    spellCheck: false,
  };
  const actionsDisabled = disabled || !value;
  const action = "font-medium text-muted-foreground hover:text-foreground disabled:pointer-events-none disabled:opacity-40";

  return (
    <div className="flex flex-col gap-1.5">
      {showWarning && <Alert type="warning" showIcon title={t("sensitive.warning")} />}
      <div className="flex items-center justify-between gap-2">
        <span className="text-[13px] font-medium text-foreground">{label || t("sensitive.label")}</span>
        <span className="flex items-center gap-3 text-xs">
          <button type="button" className={action} onClick={toggleReveal} disabled={actionsDisabled}>
            {revealed ? t("action.hide") : t("action.show")}
          </button>
          <button type="button" className={action} onClick={handleCopy} disabled={actionsDisabled}>
            {t("action.copy")}
          </button>
          <button type="button" className={`${action} hover:!text-destructive`} onClick={clear} disabled={actionsDisabled}>
            {t("action.clear")}
          </button>
        </span>
      </div>
      {multiline ? (
        <Input.TextArea {...inputProps} rows={4} />
      ) : readOnly || revealed ? (
        <Input {...inputProps} />
      ) : (
        <Input.Password {...inputProps} visibilityToggle={false} />
      )}
      {hint ? <p className="m-0 text-xs leading-relaxed text-muted-foreground">{hint}</p> : null}
    </div>
  );
}
