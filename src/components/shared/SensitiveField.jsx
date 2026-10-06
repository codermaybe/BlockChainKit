import React from "react";
import { Alert, Button, Input, Space, Typography, message } from "antd";
import { useI18n } from "../../lib/i18n.jsx";

const { Text } = Typography;

function maskValue(value) {
  if (!value) return "";
  if (value.length <= 12) return "********";
  return `${value.slice(0, 6)}...${value.slice(-6)}`;
}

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
  };

  return (
    <Space orientation="vertical" size={8} style={{ width: "100%" }}>
      {showWarning && (
        <Alert
          type="warning"
          showIcon
          title={t("sensitive.warning")}
        />
      )}
      <div className="space-y-2">
        <Text strong>{label || t("sensitive.label")}</Text>
        {multiline ? (
          <Input.TextArea {...inputProps} rows={4} />
        ) : readOnly ? (
          <Input {...inputProps} />
        ) : revealed ? (
          <Input {...inputProps} />
        ) : (
          <Input.Password {...inputProps} visibilityToggle={false} />
        )}
      </div>
      <Space wrap>
        <Button size="small" onClick={toggleReveal} disabled={disabled || !value}>
          {revealed ? t("action.hide") : t("action.show")}
        </Button>
        <Button size="small" onClick={handleCopy} disabled={disabled || !value}>
          {t("action.copy")}
        </Button>
        <Button size="small" danger onClick={clear} disabled={disabled || !value}>
          {t("action.clear")}
        </Button>
      </Space>
    </Space>
  );
}
