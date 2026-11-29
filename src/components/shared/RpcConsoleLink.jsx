import { Button } from "antd";
import { useToolNavigation } from "../../state/ToolNavigationContext.jsx";
import { useToolActive } from "../../state/ToolLifecycleContext.jsx";
import { useI18n } from "../../lib/i18n.jsx";
export default function RpcConsoleLink({ method, params, paramsJson, operation, connection }) {
  const { navigate } = useToolNavigation();
  const active = useToolActive();
  const { locale } = useI18n();
  const target = connection || (operation?.plan_snapshot?.endpoint ? { rpcUrl: operation.plan_snapshot.endpoint.replaceAll("__bk_session_credential__", "{credential}"), chainId: operation.observed_chain_id || operation.plan_snapshot.expected_network } : null);
  if (!navigate || !method || !target?.rpcUrl || !target.chainId) return null;
  return <Button size="small" disabled={!active} onClick={() => navigate("rpc-console", { kind: "rpc-console", method, params_json: paramsJson ?? JSON.stringify(params ?? [], null, 2), connection: target })}>{locale === "zh" ? "在 RPC 控制台打开" : "Open in RPC Console"}</Button>;
}
