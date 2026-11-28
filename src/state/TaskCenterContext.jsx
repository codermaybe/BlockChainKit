import { createContext, useContext } from "react";
import { useI18n } from "../lib/i18n.jsx";

export const TaskCenterContext = createContext(null);

export function OperationLink({ id }) {
  const open = useContext(TaskCenterContext);
  const { locale } = useI18n();
  return <button type="button" disabled={!open} onClick={() => open?.(id)} className="text-xs text-primary hover:underline disabled:text-muted-foreground">
    {locale === "zh" ? "查看任务" : "View task"} #{id}
  </button>;
}
