import { useEffect, useRef, useState } from "react";
import { Alert, Button, Input, Segmented, Select } from "antd";
import { readAbiFile, readDirectoryAbi, readDirectoryDeployment, scanAbiDirectory, startAbiWatch, stopAbiWatch, listenAbiDirectoryChanges } from "../../native/abiDirectory.js";
import { chooseAbiDirectory, chooseAbiFile } from "../../native/fileDialog.js";
import { useI18n } from "../../lib/i18n.jsx";
import { useToolActive } from "../../state/ToolLifecycleContext.jsx";
import { Field, TechDetails } from "../kit/workspace.jsx";

const TEXT = {
  zh: {
    directory: "ABI 目录", scan: "扫描", refresh: "刷新", directoryHint: "/path/to/out 或 /path/to/artifacts",
    contract: "合约 ABI", chooseContract: "按合约名、来源或文件路径搜索并选择", empty: "目录中没有可用 ABI",
    current: "当前 ABI", none: "尚未选择 ABI", details: "ABI 与来源", scanDetails: "扫描详情", files: "个 ABI",
    alternatives: "预设、粘贴或单文件", source: "其他 ABI 来源", manual: "预设 / 粘贴", file: "单文件",
    type: "合约类型", abi: "ABI", paste: "粘贴 ABI JSON 数组", filePath: "ABI / Artifact 文件路径", import: "导入 ABI",
    failed: "ABI 读取失败", stale: "请重新扫描目录并选择 ABI。", scanFailed: "目录扫描失败",
    skipped: { non_abi: "无 ABI 的文件", invalid: "ABI 或文件格式无效", oversized: "超过大小限制", symlinks: "跳过符号链接", ignored: "忽略的文件或目录" },
  },
  en: {
    directory: "ABI directory", scan: "Scan", refresh: "Refresh", directoryHint: "/path/to/out or /path/to/artifacts",
    contract: "Contract ABI", chooseContract: "Search and select by contract, source, or file path", empty: "No usable ABI found in this directory",
    current: "Current ABI", none: "No ABI selected", details: "ABI and source", scanDetails: "Scan details", files: "ABIs",
    alternatives: "Preset, paste, or single file", source: "Other ABI source", manual: "Preset / paste", file: "Single file",
    type: "Contract Type", abi: "ABI", paste: "Paste ABI JSON array", filePath: "ABI / artifact file path", import: "Import ABI",
    failed: "Could not read ABI", stale: "Scan the directory again and select an ABI.", scanFailed: "Could not scan directory",
    skipped: { non_abi: "Files without an ABI", invalid: "Invalid ABI or file format", oversized: "Files exceeding size limits", symlinks: "Skipped symbolic links", ignored: "Ignored files or directories" },
  },
};
const EMPTY_DOCUMENT = { abi: "", source: null, label: "" };
function abiText(value) { return typeof value === "string" ? value : JSON.stringify(value || ""); }

// Directory entries are candidates. Only a user selection adopts an ABI; every
// new file attempt first invalidates the previous call and write confirmation.
export default function ContractSourceControl({ active: requestedActive, disabled, presets, value, onApply, resetToken, chainId, onDirectory }) {
  const active = useToolActive(requestedActive);
  const { locale } = useI18n();
  const text = TEXT[locale] || TEXT.en;
  const [root, setRoot] = useState("");
  const [directory, setDirectory] = useState(null);
  const [selectedPath, setSelectedPath] = useState("");
  const [sourceMode, setSourceMode] = useState("directory");
  const [inputSource, setInputSource] = useState("manual");
  const [presetKey, setPresetKey] = useState(presets[0]?.key || "general");
  const [pasted, setPasted] = useState("");
  const [filePath, setFilePath] = useState("");
  const [busy, setBusy] = useState("");
  const [error, setError] = useState("");
  const current = useRef(null);
  const [watchError, setWatchError] = useState("");
  const callbacks = useRef(null);
  const pausedWatch = useRef(null);
  callbacks.current = { onApply, onDirectory };
  useEffect(() => {
    const view = { live: active, sequence: 0, pending: false };
    current.current = view;
    setBusy("");
    return () => { view.live = false; view.sequence++; };
  }, [active, chainId]);
  useEffect(() => {
    if (!active) { if (directory?.scan_id) pausedWatch.current = directory.scan_id; return; }
    if (inputSource !== "directory" || !directory?.scan_id) return;
    let closed = false; let watchId; let unlisten; let rescanSequence = 0;
    const scanId = directory.scan_id;
    const invalidateWatched = () => {
      if (closed) return;
      const sequence = ++rescanSequence;
      if (current.current) { current.current.sequence++; current.current.pending = false; }
      setBusy("scan"); setSelectedPath(""); callbacks.current.onApply(EMPTY_DOCUMENT);
      callbacks.current.onDirectory?.(null);
      setWatchError(locale === "zh" ? "目录已变化：已清除旧草稿，正在重新扫描；请重新选择 ABI。" : "Directory changed: old drafts cleared. Rescanning; reselect the ABI.");
      scanAbiDirectory({ root: directory.root }).then(next => {
        if (!closed && sequence === rescanSequence) { setBusy(""); setDirectory(next); callbacks.current.onDirectory?.(next); }
      }, cause => { if (!closed && sequence === rescanSequence) { setBusy(""); setDirectory(null); setError(cause.message); } });
    };
    if (pausedWatch.current === scanId) { pausedWatch.current = null; invalidateWatched(); }
    // Subscribe first, so a change immediately after watch creation is not lost.
    listenAbiDirectoryChanges(event => {
      if (event.payload.scan_id !== scanId || (watchId && event.payload.watch_id !== watchId)) return;
      if (event.payload.kind === "error") {
        rescanSequence++; if (current.current) { current.current.sequence++; current.current.pending = false; }
        callbacks.current.onApply(EMPTY_DOCUMENT); callbacks.current.onDirectory?.(null); setDirectory(null); setSelectedPath(""); setBusy("");
        setWatchError(locale === "zh" ? "目录监听已停止；请重新扫描目录。旧草稿已清除。" : "Directory watch stopped. Rescan to restart; old drafts cleared.");
        return;
      }
      invalidateWatched();
    }).then(async stop => {
      if (closed) { stop(); return; }
      unlisten = stop;
      try {
        const watched = await startAbiWatch(scanId); watchId = watched.watch_id;
        if (closed) void stopAbiWatch(watchId).catch(() => {});
      } catch (cause) { if (!closed) setWatchError(cause.message); }
    }, cause => { if (!closed) setWatchError(cause.message); });
    return () => { closed = true; unlisten?.(); if (watchId) void stopAbiWatch(watchId).catch(() => {}); };
  }, [active, directory?.scan_id, directory?.root, inputSource, locale]);

  useEffect(() => {
    if (resetToken == null) return;
    if (current.current) { current.current.sequence++; current.current.pending = false; }
    setBusy(""); setError(""); setSelectedPath(""); setSourceMode("directory");
  }, [resetToken]);

  function invalidate() {
    if (current.current) { current.current.sequence++; current.current.pending = false; }
    setBusy(""); setError("");
  }
  function clearDocument(mode) {
    setSourceMode(mode); setSelectedPath(""); onApply(EMPTY_DOCUMENT);
  }
  async function run(kind, action, accept) {
    const view = current.current;
    if (!view?.live || view.pending || disabled) return;
    view.pending = true;
    const sequence = ++view.sequence;
    setBusy(kind); setError("");
    try {
      const reply = await action(() => view.live && view.sequence === sequence);
      if (view.live && view.sequence === sequence) accept(reply);
    } catch (cause) {
      if (view.live && view.sequence === sequence) {
        setError(`${kind === "scan" ? text.scanFailed : text.failed}: ${cause.message}${kind === "directory" ? ` ${text.stale}` : ""}`);
      }
    } finally {
      if (view.live && view.sequence === sequence) { view.pending = false; setBusy(""); }
    }
  }
  function scan(path = root) {
    if (disabled || !active || current.current?.pending || !path.trim()) return;
    clearDocument("directory"); setDirectory(null); onDirectory?.(null);
    void run("scan", () => scanAbiDirectory({ root: path.trim() }), (next) => { setDirectory(next); setRoot(next.root); onDirectory?.(next); });
  }
  function browseDirectory() {
    void run("browse", async isCurrent => {
      const path = await chooseAbiDirectory(root || undefined);
      if (!path || !isCurrent()) return null;
      clearDocument("directory"); setDirectory(null); setRoot(path); onDirectory?.(null);
      return scanAbiDirectory({ root: path });
    }, next => { if (next) { clearDocument("directory"); setDirectory(next); setRoot(next.root); onDirectory?.(next); } });
  }
  function browseFile() {
    void run("browse", async isCurrent => {
      const path = await chooseAbiFile(filePath || undefined);
      if (!path || !isCurrent()) return null;
      clearDocument("file"); setFilePath(path);
      return { path, document: await readAbiFile(path) };
    }, next => { if (next) { setFilePath(next.path); clearDocument("file"); onApply(next.document); } });
  }
  function selectAbi(path) {
    const entry = directory?.entries.find((item) => item.relative_path === path);
    if (!entry || disabled || !active || current.current?.pending) return;
    clearDocument("directory");
    const directorySelection = { scanId: directory.scan_id, relativePath: entry.relative_path, expectedFileDigest: entry.file_digest };
    void run("directory", () => readDirectoryAbi(directorySelection), (document) => {
      setSelectedPath(path); onApply({ ...document, directorySelection });
    });
  }
  function selectDeployment(key) {
    const deployment = directory?.deployments?.[Number(key)];
    if (!deployment || !chainId) return;
    void run("deployment", async () => {
      const checked = await readDirectoryDeployment({ scanId: directory.scan_id, relativePath: deployment.relative_path, expectedFileDigest: deployment.file_digest, address: deployment.address, expectedNetwork: chainId });
      const entry = checked.abi_paths.length === 1 ? directory.entries.find(item => item.relative_path === checked.abi_paths[0]) : null;
      if (!entry) return { checked, document: EMPTY_DOCUMENT };
      const directorySelection = { scanId: directory.scan_id, relativePath: entry.relative_path, expectedFileDigest: entry.file_digest };
      const document = await readDirectoryAbi(directorySelection);
      return { checked, document: { ...document, directorySelection } };
    }, ({ checked, document }) => {
      setSourceMode("directory"); setSelectedPath(document.directorySelection?.relativePath || ""); onApply(document, checked.address);
    });
  }
  function sameChain(deployment) {
    try { return BigInt(deployment.chain_id) === BigInt(chainId); } catch { return false; }
  }
  function editManual(abi, label) {
    invalidate(); setSourceMode("manual"); setSelectedPath(""); onApply({ abi, source: null, label });
  }
  const selectedPreset = presets.find((preset) => preset.key === presetKey) || presets[0];
  const presetName = (preset) => locale === "en" ? preset?.nameEn || preset?.name : preset?.nameZh || preset?.name;
  const controlsDisabled = disabled || !active;
  const ioDisabled = controlsDisabled || !!busy;
  const abi = abiText(value.abi);
  const currentLabel = value.source?.contract_name || value.label || text.none;

  return <div className="flex min-w-0 flex-col gap-3">
    <Segmented aria-label={locale === "zh" ? "ABI 来源" : "ABI source"} value={inputSource} disabled={controlsDisabled} options={[
      { value: "manual", label: text.manual }, { value: "file", label: text.file }, { value: "directory", label: text.directory },
    ]} onChange={next => {
      invalidate(); setInputSource(next); clearDocument(next);
      if (next === "manual") editManual(selectedPreset?.abi ? abiText(selectedPreset.abi) : pasted, presetName(selectedPreset));
    }} />
    {inputSource === "directory" && <><Field label={text.directory} extra={directory ? `${directory.entries.length} ${text.files}` : null}>
      <div className="flex gap-2">
        <Button disabled={ioDisabled} onClick={browseDirectory}>{locale === "zh" ? "选择目录" : "Choose folder"}</Button>
        <Input aria-label={text.directory} title={root} className="min-w-0 flex-1 font-mono !text-xs" value={root} placeholder={text.directoryHint} disabled={controlsDisabled}
          onChange={(event) => { invalidate(); setRoot(event.target.value); setDirectory(null); onDirectory?.(null); clearDocument("directory"); }}
          onPressEnter={(event) => { if (!event.nativeEvent?.isComposing) scan(); }} />
        <Button disabled={ioDisabled || !root.trim()} loading={busy === "scan"} onClick={() => scan()}>{directory ? text.refresh : text.scan}</Button>
      </div>
    </Field>
    {directory && <>
      <Field label={text.contract}>
        <Select aria-label={text.contract} className="w-full" showSearch={{ optionFilterProp: "searchText" }}
          value={sourceMode === "directory" && value.directorySelection ? selectedPath || undefined : undefined} placeholder={text.chooseContract} loading={busy === "directory"} disabled={ioDisabled || !directory.entries.length}
          options={directory.entries.map((entry) => ({ value: entry.relative_path, label: `${entry.contract_name} · ${entry.relative_path}`, searchText: `${entry.contract_name} ${entry.source_name || ""} ${entry.relative_path}` }))}
          onChange={selectAbi} />
      </Field>
      {chainId != null && !!directory.deployments?.length && <Field label={locale === "zh" ? "目录部署记录" : "Directory deployments"} hint={locale === "zh" ? "从项目根目录扫描 broadcast 与 out。选择记录仅填草稿；ABI 重名时请再手动选择。" : "Scan the project root containing broadcast and out. Selection fills the draft; choose an ABI explicitly if names collide."}>
        <Select aria-label={locale === "zh" ? "目录部署记录" : "Directory deployments"} className="w-full" value={undefined} placeholder={locale === "zh" ? "按当前链选择部署地址" : "Choose a deployment on this chain"} loading={busy === "deployment"} disabled={ioDisabled}
          showSearch={{ optionFilterProp: "label" }} options={directory.deployments.map((deployment, index) => ({ value: String(index), disabled: !sameChain(deployment), label: `${deployment.contract_name} · ${deployment.address} · ${deployment.chain_id} · ${deployment.relative_path}` }))} onChange={selectDeployment} />
      </Field>}
      {!directory.entries.length && <p className="m-0 text-xs text-muted-foreground">{text.empty}</p>}
      {Object.values(directory.skipped || {}).some((count) => count > 0) && <TechDetails summary={text.scanDetails}>
        <dl className="m-0 grid grid-cols-[1fr_auto] gap-x-3 gap-y-1 text-xs">
          {Object.entries(directory.skipped).filter(([, count]) => count > 0).map(([kind, count]) => <div className="contents" key={kind}><dt>{text.skipped[kind] || kind}</dt><dd className="m-0 font-mono">{count}</dd></div>)}
        </dl>
      </TechDetails>}
    </>}
    </>}
    {inputSource !== "directory" && <>
      {inputSource === "manual" ? <>
        <Field label={text.type}>
          <Select aria-label={text.type} className="w-full" value={presetKey} disabled={controlsDisabled}
            options={presets.map((preset) => ({ value: preset.key, label: presetName(preset) }))}
            onChange={(key) => { setPresetKey(key); const preset = presets.find((item) => item.key === key); editManual(preset?.abi ? abiText(preset.abi) : pasted, presetName(preset)); }} />
        </Field>
        {!selectedPreset?.abi && <Field label={text.abi}>
          <Input.TextArea aria-label={text.abi} rows={4} className="font-mono !text-xs" placeholder={text.paste} value={abi} disabled={controlsDisabled}
            onChange={(event) => { setPasted(event.target.value); editManual(event.target.value, text.manual); }} />
        </Field>}
      </> : <Field label={text.filePath}>
        <div className="flex gap-2">
          <Button disabled={ioDisabled} onClick={browseFile}>{locale === "zh" ? "选择文件" : "Choose file"}</Button>
          <Input aria-label={text.filePath} className="min-w-0 flex-1 font-mono !text-xs" value={filePath} disabled={controlsDisabled} placeholder="/path/to/Contract.json"
            onChange={(event) => { invalidate(); setFilePath(event.target.value); clearDocument("file"); }} />
          <Button disabled={ioDisabled || !filePath.trim()} loading={busy === "file"} onClick={() => {
            clearDocument("file"); void run("file", () => readAbiFile(filePath.trim()), onApply);
          }}>{text.import}</Button>
        </div>
      </Field>}
    </>}
    {abi && <TechDetails summary={`${text.current}: ${currentLabel}`}>
      {value.source && <p className="mb-2 mt-0 break-all font-mono text-xs text-muted-foreground">{value.source.root}/{value.source.relative_path}</p>}
      <pre className="m-0 max-h-40 overflow-auto whitespace-pre-wrap break-all text-xs">{abi}</pre>
    </TechDetails>}
    {error && <Alert type="error" showIcon title={error} />}
    {watchError && inputSource === "directory" && <Alert type="info" showIcon title={watchError} />}
  </div>;
}
