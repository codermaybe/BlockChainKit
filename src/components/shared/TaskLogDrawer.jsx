import React, { useState } from "react";
import { Button, Drawer, Table, Tabs } from "antd";
import { useTaskLog } from "../../state/TaskLogContext";
import { useI18n } from "../../lib/i18n.jsx";
import OperationCenter from "./OperationCenter.jsx";
import { StateTag } from "../kit/workspace.jsx";

const LEVEL_TONE = {
  info: "info",
  success: "success",
  warning: "warning",
  error: "danger",
};

function formatTime(value) {
  try {
    return new Date(value).toLocaleString();
  } catch {
    return value;
  }
}

export default function TaskLogDrawer({ open, onClose }) {
  const { logs, clearLogs } = useTaskLog();
  const { t, format, locale } = useI18n();
  const [tab, setTab] = useState("operations");

  return (
    <Drawer
      title={t("logs.title")}
      placement="right"
      size={820}
      open={open}
      onClose={onClose}
      destroyOnHidden={false}
      styles={{ body: { paddingTop: 8 } }}
      extra={tab === "logs" && <Button size="small" onClick={clearLogs}>{t("logs.clear")}</Button>}
    >
      <Tabs activeKey={tab} onChange={setTab} items={[
        { key: "operations", label: locale === "zh" ? "持久化任务" : "Durable tasks", children: <OperationCenter active={open && tab === "operations"} /> },
        { key: "logs", label: locale === "zh" ? "界面日志" : "UI logs", children: <div className="flex flex-col gap-3">
        <p className="m-0 text-xs text-muted-foreground">{format("logs.summary", { count: logs.length })}</p>
        <Table
          rowKey="id"
          dataSource={logs}
          size="small"
          pagination={{ pageSize: 10 }}
          scroll={{ x: "max-content" }}
          columns={[
            {
              title: t("logs.time"),
              dataIndex: "createdAt",
              key: "createdAt",
              width: 180,
              render: (value) => <span className="whitespace-nowrap text-xs text-muted-foreground">{formatTime(value)}</span>,
            },
            {
              title: t("logs.level"),
              dataIndex: "level",
              key: "level",
              width: 90,
              render: (value) => <StateTag tone={LEVEL_TONE[value] || "muted"}>{value}</StateTag>,
            },
            {
              title: t("logs.category"),
              dataIndex: "category",
              key: "category",
              width: 140,
            },
            {
              title: t("logs.message"),
              dataIndex: "message",
              key: "message",
              ellipsis: true,
            },
          ]}
          expandable={{
            expandedRowRender: (record) => (
              <pre className="m-0 whitespace-pre-wrap rounded bg-muted p-2 text-xs text-foreground">
                {JSON.stringify(record.meta || {}, null, 2)}
              </pre>
            ),
            rowExpandable: (record) =>
              record.meta && Object.keys(record.meta).length > 0,
          }}
        />
      </div> },
      ]} />
    </Drawer>
  );
}
