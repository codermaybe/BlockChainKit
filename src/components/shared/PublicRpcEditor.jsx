import { useEffect, useMemo, useRef, useState } from "react";
import { Alert, Button, Input, Select, Space } from "antd";
import { getEvmChainByKey, getPublicRpcCandidates, getPublicRpcCatalogInfo } from "../../config/chainRegistry.js";
import { hasEmbeddedRpcCredential } from "../../config/settingsPersistence.js";
import { getConnectionStatus } from "../../native/client.js";
import { inspectPublicRpc } from "../../native/publicRpc.js";
import { useI18n } from "../../lib/i18n.jsx";
import { useToolActive } from "../../state/ToolLifecycleContext.jsx";

const TEXT = {
  zh: { candidates: "公共 RPC 候选", choose: "选择候选 RPC（不会自动采用或测试）", tracking: "追踪", unknown: "未知", use: "采用此 RPC", save: "保存", test: "测试此RPC", testing: "测试中…", measurement: "总请求耗时", block: "区块号", note: "仅在点击时测试当前 RPC：核验网络身份并读取区块号。耗时包含 IPC，不是纯 ping，也不保证 debug 能力；不会自动选择最快节点或自动换节点。", credential: "请使用含 {credential} 的公开 RPC 模板，并单独绑定凭据", failed: "RPC 请求失败" },
  en: { candidates: "Public RPC candidates", choose: "Choose a candidate (does not apply or test it)", tracking: "Tracking", unknown: "unknown", use: "Use this RPC", save: "Save", test: "Test this RPC", testing: "Testing…", measurement: "Total request time", block: "Block number", note: "Only tests the current RPC when clicked: verifies the network and reads a block number. Time includes IPC, not a pure ping or a guarantee of debug support. No automatic fastest-node selection or failover.", credential: "Use a public RPC template with {credential} and bind credentials separately", failed: "RPC request failed" },
};

export default function PublicRpcEditor(props) {
  const active = useToolActive();
  // Until validated, a pasted endpoint may itself contain a credential.
  return active ? <RpcDraft key={`${props.family}:${props.chainKey}:${props.chainId}:${props.value}`} {...props} /> : null;
}

function RpcDraft({ value, onSave, disabled = false, family = "evm_rpc", chainKey, chainId, placeholder }) {
  const { locale } = useI18n();
  const text = TEXT[locale] || TEXT.en;
  const [draft, setDraft] = useState(value || "");
  const [candidate, setCandidate] = useState(undefined);
  const [error, setError] = useState("");
  const [result, setResult] = useState(null);
  const [busy, setBusy] = useState("");
  const current = useRef(null);
  const chain = useMemo(() => {
    if (family !== "evm_rpc" || !chainKey) return null;
    if (chainId == null) return getEvmChainByKey(chainKey);
    const id = Number(chainId);
    return Number.isSafeInteger(id) && id > 0 ? { chainId: id } : null;
  }, [family, chainKey, chainId]);
  const candidates = useMemo(() => family === "evm_rpc" && chainKey ? getPublicRpcCandidates(chainKey) : [], [family, chainKey]);
  const catalog = useMemo(() => getPublicRpcCatalogInfo(), []);
  const candidateOptions = useMemo(() => candidates.map(({ url, tracking }) => ({
    value: url,
    label: `${url} · ${text.tracking}: ${tracking ?? text.unknown}`,
  })), [candidates, text]);

  useEffect(() => {
    const view = { live: true, pending: false, revision: 0, controller: null };
    current.current = view;
    return () => { view.live = false; view.controller?.abort(); };
  }, []);

  const changeDraft = (endpoint, selectedCandidate) => {
    const view = current.current;
    if (view) { view.revision++; view.controller?.abort(); }
    setDraft(endpoint);
    setCandidate(selectedCandidate);
    setError("");
    setResult(null);
  };

  const run = async (operation) => {
    const view = current.current;
    if (!view?.live || view.pending || disabled) return;
    const revision = view.revision;
    const isCurrent = () => view.live && view.revision === revision;
    view.pending = true;
    setBusy(operation); setError(""); setResult(null);
    try {
      const endpoint = draft.trim();
      if (hasEmbeddedRpcCredential(endpoint)) {
        setDraft(""); setCandidate(undefined);
        throw new Error(text.credential);
      }
      if (operation === "test") {
        if (!endpoint || !chain) return;
        view.controller = new AbortController();
        const measurement = await inspectPublicRpc({ endpoint, chainId: chain.chainId }, { signal: view.controller.signal });
        if (isCurrent()) setResult(measurement);
      } else {
        // Native validates complete public profiles before shared settings receive them.
        const status = endpoint ? await getConnectionStatus({ family, endpoint }) : null;
        if (isCurrent()) onSave?.(status?.profile.endpoint || "");
      }
    } catch (cause) { if (isCurrent()) setError(cause?.message || text.failed); }
    finally {
      view.pending = false;
      view.controller = null;
      if (view.live) setBusy("");
    }
  };

  return <Space orientation="vertical" style={{ width: "100%" }}>
    {candidates.length > 0 && <Select
      aria-label={text.candidates}
      showSearch
      optionFilterProp="label"
      style={{ width: "100%" }}
      placeholder={text.choose}
      options={candidateOptions}
      value={candidate}
      disabled={disabled}
      onChange={(endpoint) => changeDraft(endpoint, endpoint)}
    />}
    {candidates.length > 0 && <p className="m-0 text-xs text-muted-foreground">
      {locale === "zh" ? "公共 RPC 目录来源：" : "Public RPC directory source: "}
      <a href={catalog.sourceUrl} target="_blank" rel="noreferrer" className="text-primary hover:underline">ChainList</a>
      {" · "}<a href={catalog.licenseUrl} target="_blank" rel="noreferrer" className="text-primary hover:underline">{locale === "zh" ? "上游许可 (GPL-3.0)" : "Upstream license (GPL-3.0)"}</a>
      {" · "}<a href={catalog.licensePath} target="_blank" rel="noreferrer" className="text-primary hover:underline">{locale === "zh" ? "本地许可证副本" : "Local license copy"}</a>
      {catalog.fetchedAt && <span className="block">{locale === "zh" ? "快照获取时间：" : "Snapshot fetched: "}{catalog.fetchedAt}</span>}
      <span className="block">{locale === "zh" ? "目录按原样提供，不保证节点在线、隐私或 debug 能力。" : "Catalog provided as-is, without guarantees of node availability, privacy, or debug support."}</span>
    </p>}
    <Space.Compact style={{ width: "100%" }}>
      <Input aria-label="RPC URL" value={draft} onChange={(event) => changeDraft(event.target.value, undefined)} placeholder={placeholder} disabled={disabled} onPressEnter={event => { if (!event.nativeEvent?.isComposing) void run("save"); }} />
      <Button onClick={() => void run("save")} disabled={disabled || !!busy}>{candidate ? text.use : text.save}</Button>
    </Space.Compact>
    {chain && <>
      <Button onClick={() => void run("test")} disabled={disabled || !!busy || !draft.trim()}>{busy === "test" ? text.testing : text.test}</Button>
      <p className="m-0 text-xs leading-relaxed text-muted-foreground">{text.note}</p>
    </>}
    {result && <div role="status" className="text-xs">
      <div>{text.measurement}: {result.elapsedMs} ms</div>
      <div>{text.block}: <span className="font-mono">{result.blockNumber}</span></div>
    </div>}
    {error && <Alert title={error} type="error" showIcon />}
  </Space>;
}
