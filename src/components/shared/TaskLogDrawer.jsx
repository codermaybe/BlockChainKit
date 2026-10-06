import React, { useState } from "react";
import { Button, Drawer, Space, Table, Tabs, Tag, Typography } from "antd";
import { useTaskLog } from "../../state/TaskLogContext";
import { useI18n } from "../../lib/i18n.jsx";
import OperationCenter from "./OperationCenter.jsx";

const { Text } = Typography;

const LEVEL_COLOR = {
  info: "blue",
  success: "green",
  warning: "orange",
  error: "red",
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
      size={800}
      open={open}
      onClose={onClose}
      destroyOnClose={false}
      extra={tab === "logs" &&
        <Space>
          <Button onClick={clearLogs}>{t("logs.clear")}</Button>
        </Space>
      }
    >
      <Tabs activeKey={tab} onChange={setTab} items={[
        { key: "operations", label: locale === "zh" ? "持久化任务" : "Durable tasks", children: <OperationCenter active={open && tab === "operations"} /> },
        { key: "logs", label: locale === "zh" ? "界面日志" : "UI logs", children: <Space orientation="vertical" style={{ width: "100%" }}>
        <Text type="secondary">{format("logs.summary", { count: logs.length })}</Text>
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
              render: (value) => formatTime(value),
            },
            {
              title: t("logs.level"),
              dataIndex: "level",
              key: "level",
              width: 90,
              render: (value) => <Tag color={LEVEL_COLOR[value] || "default"}>{value}</Tag>,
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
      </Space> },
      ]} />
    </Drawer>
  );
}
