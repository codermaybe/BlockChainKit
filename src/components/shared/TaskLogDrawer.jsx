import React from "react";
import { Drawer } from "antd";
import { useI18n } from "../../lib/i18n.jsx";
import OperationCenter from "./OperationCenter.jsx";

export default function TaskLogDrawer({ open, onClose, selectionRequest }) {
  const { t } = useI18n();

  return (
    <Drawer
      title={t("logs.title")}
      placement="right"
      closable={{ placement: "end" }}
      size={820}
      open={open}
      onClose={onClose}
      destroyOnHidden={false}
      styles={{ body: { paddingTop: 8 } }}
    >
      <OperationCenter selectionRequest={selectionRequest} active={open} />
    </Drawer>
  );
}
