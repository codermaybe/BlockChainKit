import { lazy, Suspense, useEffect, useState } from "react";
import ToolTabs from "../../shared/ToolTabs.jsx";
import { useI18n } from "../../../lib/i18n.jsx";
import { useToolNavigation } from "../../../state/ToolNavigationContext.jsx";
import LocalScratchpad from "./LocalScratchpad.jsx";

const AbiCodec = lazy(() => import("../evm/tools/AbiCodec.jsx"));
const UnitConverter = lazy(() => import("../evm/tools/UnitConverter.jsx"));
const Base64Tools = lazy(() => import("./Base64Tools.jsx"));
const RawTransactionPanel = lazy(() => import("./RawTransactionPanel.jsx"));
const DeploymentAddressPanel = lazy(() => import("./DeploymentAddressPanel.jsx"));

export default function CodecTools({ active = true, initialTab = "hash" }) {
  const { locale } = useI18n(); const zh = locale === "zh";
  const { request } = useToolNavigation();
  const [tab, setTab] = useState(initialTab);
  useEffect(() => {
    if (request?.id === "abi" || request?.payload?.kind === "abi-decode") setTab("abi");
    else if (request?.payload?.kind === "raw-transaction") setTab("raw-transaction");
    else if (request?.payload?.codecTab) setTab(request.payload.codecTab);
  }, [request]);
  return <Suspense fallback={<div role="status">…</div>}><ToolTabs active={active} activeKey={tab} onChange={setTab} items={[
    { key: "hash", label: "Keccak / Selector", children: <LocalScratchpad kind="hash" /> },
    { key: "convert", label: zh ? "编码互转" : "Byte conversions", children: <LocalScratchpad kind="convert" /> },
    { key: "checksum", label: "Checksum", children: <LocalScratchpad kind="checksum" /> },
    { key: "timestamp", label: zh ? "时间戳" : "Timestamp", children: <LocalScratchpad kind="timestamp" /> },
    { key: "abi", label: zh ? "ABI 编解码" : "ABI codec", children: <AbiCodec /> },
    { key: "units", label: zh ? "单位换算" : "Units", children: <UnitConverter /> },
    { key: "base64", label: "Base64", children: <Base64Tools /> },
    { key: "raw-transaction", label: "Raw Signed Tx", children: <RawTransactionPanel /> },
    { key: "deployment", label: "CREATE / CREATE2", children: <DeploymentAddressPanel /> },
  ]} /></Suspense>;
}
