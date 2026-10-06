import React from "react";
import { Tabs } from "antd";

export default function ToolTabs({
  description,
  items,
  defaultActiveKey,
  activeKey,
  onChange,
  centered = false,
}) {
  return (
    <div className="space-y-2">
      {description && (
        <p className="m-0 px-1 text-sm text-muted-foreground">{description}</p>
      )}
      <Tabs
        destroyOnHidden
        activeKey={activeKey}
        onChange={onChange}
        defaultActiveKey={defaultActiveKey}
        items={items || []}
        centered={centered}
        className="tool-tabs-shell [&_.ant-tabs-tab]:px-3 [&_.ant-tabs-tab]:py-2"
      />
    </div>
  );
}
