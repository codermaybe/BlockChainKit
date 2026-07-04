import React from "react";
import { Table, Tag } from "antd";
import { useI18n } from "../../lib/i18n.jsx";

export default function TaskResultTable({
  rows,
  loading,
  extraColumns = [],
  pageSize = 8,
}) {
  const { t } = useI18n();
  const defaultColumns = [
    { title: "#", dataIndex: "index", key: "index", width: 70 },
    { title: t("table.task"), dataIndex: "task", key: "task", ellipsis: true, width: 240 },
    {
      title: t("table.status"),
      dataIndex: "status",
      key: "status",
      width: 110,
      render: (status) =>
        status === "success" ? (
          <Tag color="success">{t("table.success")}</Tag>
        ) : (
          <Tag color="error">{t("table.failed")}</Tag>
        ),
    },
    { title: t("table.result"), dataIndex: "output", key: "output", ellipsis: true },
    { title: t("table.error"), dataIndex: "error", key: "error", ellipsis: true },
  ];

  return (
    <Table
      rowKey={(record) => record.id || `${record.task || "task"}-${record.index || "row"}`}
      dataSource={rows}
      loading={loading}
      columns={[...defaultColumns, ...extraColumns]}
      pagination={{ pageSize }}
      size="small"
      scroll={{ x: "max-content" }}
      locale={{ emptyText: t("table.empty") }}
    />
  );
}
