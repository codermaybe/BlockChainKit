import { useMemo, useState } from "react";
import { Tabs } from "antd";
import { ToolActivityProvider, useToolActive } from "../../state/ToolLifecycleContext.jsx";

const TAB_CLASSES = { header: "tool-tabs-header", item: "tool-tabs-tab", body: "tool-tabs-body", content: "tool-tabs-pane" };

export default function ToolTabs({ description, items = [], defaultActiveKey, activeKey, onChange, centered = false, active: requestedActive = true }) {
  const active = useToolActive(requestedActive);
  const [selected, setSelected] = useState(() => defaultActiveKey ?? items[0]?.key);
  const currentKey = activeKey ?? selected;
  const activityItems = useMemo(
    () => items.map(item => ({ ...item, children: <ToolActivityProvider active={active && item.key === currentKey}>{item.children}</ToolActivityProvider> })),
    [items, active, currentKey]
  );
  return <div className="tool-tabs flex min-h-0 flex-1 flex-col gap-1">
    {description && <p className="m-0 text-sm text-muted-foreground">{description}</p>}
    <Tabs
      destroyOnHidden={false}
      activeKey={currentKey}
      onChange={(key) => { setSelected(key); onChange?.(key); }}
      items={activityItems}
      centered={centered}
      className="tool-tabs-shell"
      classNames={TAB_CLASSES}
    />
  </div>;
}
