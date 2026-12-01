import { lazy, Suspense, useEffect, useState } from "react";
import { Select } from "antd";
import { ToolActivityProvider } from "../../../state/ToolLifecycleContext.jsx";
import ToolTabs from "../../shared/ToolTabs.jsx";
import { useI18n } from "../../../lib/i18n.jsx";
import { useToolNavigation } from "../../../state/ToolNavigationContext.jsx";
import LocalScratchpad from "./LocalScratchpad.jsx";

const AbiCodec = lazy(() => import("../evm/tools/AbiCodec.jsx"));
const UnitConverter = lazy(() => import("../evm/tools/UnitConverter.jsx"));
const Base64Tools = lazy(() => import("./Base64Tools.jsx"));
const RawTransactionPanel = lazy(() => import("./RawTransactionPanel.jsx"));
const DeploymentAddressPanel = lazy(() => import("./DeploymentAddressPanel.jsx"));
const PowerTools = lazy(() => import("./PowerTools.jsx"));

const LOCAL_TOOLS = ["hash", "convert", "checksum", "timestamp", "base64"];
const groupFor = key => LOCAL_TOOLS.includes(key) ? "local" : key;

function LocalTools({ selected, onChange, zh }) {
  const [visited, setVisited] = useState([]);
  useEffect(() => setVisited(previous => previous.includes(selected) ? previous : [...previous, selected]), [selected]);
  const keys = visited.includes(selected) ? visited : [...visited, selected];
  return <div className="tool-workspace">
    <Select aria-label={zh ? "计算工具" : "Calculation tool"} className="w-full sm:!w-64" value={selected}
      options={[
        { value: "hash", label: "Keccak / Selector" },
        { value: "convert", label: zh ? "编码互转" : "Byte conversions" },
        { value: "checksum", label: "Checksum" },
        { value: "timestamp", label: zh ? "时间戳" : "Timestamp" },
        { value: "base64", label: "Base64" },
      ]} onChange={key => { setVisited(keys); onChange(key); }} />
    {keys.map(key => <div key={key} hidden={key !== selected} className="min-h-0 flex-1">
      <ToolActivityProvider active={key === selected}>{key === "base64" ? <Base64Tools /> : <LocalScratchpad kind={key} />}</ToolActivityProvider>
    </div>)}
  </div>;
}

export default function CodecTools({ active = true, initialTab = "abi" }) {
  const { locale } = useI18n(); const zh = locale === "zh";
  const { request } = useToolNavigation();
  const [tab, setTab] = useState(groupFor(initialTab));
  const [localTool, setLocalTool] = useState(LOCAL_TOOLS.includes(initialTab) ? initialTab : "hash");
  useEffect(() => {
    if (request?.id === "abi" || request?.payload?.kind === "abi-decode") setTab("abi");
    else if (request?.payload?.kind === "raw-transaction") setTab("raw-transaction");
    else if (request?.payload?.codecTab) {
      const key = request.payload.codecTab; setTab(groupFor(key));
      if (LOCAL_TOOLS.includes(key)) setLocalTool(key);
    }
  }, [request]);
  return <Suspense fallback={<div role="status">…</div>}><ToolTabs active={active} activeKey={tab} onChange={setTab} items={[
    { key: "abi", label: zh ? "ABI 编解码" : "ABI codec", children: <AbiCodec /> },
    { key: "units", label: zh ? "单位换算" : "Units", children: <UnitConverter /> },
    { key: "local", label: zh ? "编码与计算" : "Encode / calculate", children: <LocalTools selected={localTool} onChange={setLocalTool} zh={zh} /> },
    { key: "raw-transaction", label: zh ? "交易解析" : "Raw transaction", children: <RawTransactionPanel /> },
    { key: "deployment", label: zh ? "部署地址" : "Deployment", children: <DeploymentAddressPanel /> },
    { key: "advanced", label: zh ? "高级本地工具" : "Advanced local tools", children: <PowerTools /> },
  ]} /></Suspense>;
}
