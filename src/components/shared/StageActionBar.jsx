import React from "react";
import { Button, Space, Tag } from "antd";
import { useI18n } from "../../lib/i18n.jsx";

const STAGE_MAP = {
  draft: { color: "default", key: "status.draft" },
  previewed: { color: "blue", key: "status.previewed" },
  checked: { color: "gold", key: "status.checked" },
  applied: { color: "green", key: "status.applied" },
};

export default function StageActionBar({
  stage = "draft",
  onPreview,
  onRun,
  onApply,
  loadingStage = "",
  previewDisabled = false,
  runDisabled = false,
  applyDisabled = false,
  applyDanger = false,
  applyText,
  runText,
  previewText,
}) {
  const { t } = useI18n();
  const stageMeta = STAGE_MAP[stage] || STAGE_MAP.draft;

  return (
    <Space wrap className="w-full justify-between">
      <Space wrap>
        <Button onClick={onPreview} loading={loadingStage === "preview"} disabled={previewDisabled}>
          {previewText || t("action.preview")}
        </Button>
        <Button onClick={onRun} loading={loadingStage === "run"} disabled={runDisabled}>
          {runText || t("action.runCheck")}
        </Button>
        <Button
          type="primary"
          danger={applyDanger}
          onClick={onApply}
          loading={loadingStage === "apply"}
          disabled={applyDisabled}
        >
          {applyText || t("action.apply")}
        </Button>
      </Space>
      <Tag color={stageMeta.color}>{t(stageMeta.key)}</Tag>
    </Space>
  );
}
