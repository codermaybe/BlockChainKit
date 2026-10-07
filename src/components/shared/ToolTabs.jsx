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
    <div className="flex flex-col gap-1">
      {description && (
        <p className="m-0 text-sm text-muted-foreground">{description}</p>
      )}
      <Tabs
        destroyOnHidden
        activeKey={activeKey}
        onChange={onChange}
        defaultActiveKey={defaultActiveKey}
        items={items || []}
        centered={centered}
        className="tool-tabs-shell"
      />
    </div>
  );
}
