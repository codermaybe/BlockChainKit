import React from "react";
import { Button, Card, Progress, Space, Statistic } from "antd";
import StageActionBar from "./StageActionBar.jsx";
import TaskResultTable from "./TaskResultTable.jsx";
import { useI18n } from "../../lib/i18n.jsx";

export default function BatchTaskWorkbench({
  task,
  configSlot,
  title,
  previewText,
  runText,
  applyText,
  applyDanger = false,
  onPreview,
  onRun,
  onApply,
  onExport,
  extraColumns = [],
  pageSize = 8,
}) {
  const { t } = useI18n();
  const total = task?.progress?.total || 0;
  const completed = task?.progress?.completed || 0;
  const percent = total ? Math.round((completed / total) * 100) : 0;

  return (
    <Card title={title || t("batch.title")}>
      <Space orientation="vertical" size="middle" style={{ width: "100%" }}>
        {configSlot}

        <StageActionBar
          stage={task?.stage}
          loadingStage={task?.loadingStage}
          onPreview={onPreview ?? task?.preview}
          onRun={onRun ?? task?.runCheck}
          onApply={onApply ?? task?.apply}
          previewText={previewText}
          runText={runText}
          applyText={applyText}
          applyDanger={applyDanger}
          runDisabled={task?.stage === "draft"}
          applyDisabled={task?.stage !== "checked"}
        />

        <Progress percent={percent} status={task?.loadingStage === "apply" ? "active" : "normal"} />

        <Space wrap>
          <Statistic title={t("batch.summary.total")} value={task?.summary?.total || 0} />
          <Statistic title={t("table.success")} value={task?.summary?.success || 0} />
          <Statistic title={t("table.failed")} value={task?.summary?.failed || 0} />
        </Space>

        <TaskResultTable
          rows={task?.rows || []}
          loading={task?.loadingStage === "apply"}
          extraColumns={extraColumns}
          pageSize={pageSize}
        />

        {onExport && (
          <Button onClick={onExport} disabled={!task?.rows?.length}>
            {t("action.export")}
          </Button>
        )}
      </Space>
    </Card>
  );
}
