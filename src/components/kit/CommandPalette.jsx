import { useEffect, useMemo, useRef, useState } from "react";
import { Input, Modal } from "antd";
import { shellItems } from "../../config/shellNavigation.jsx";
import { useI18n } from "../../lib/i18n.jsx";

// Shape recognition suggests destinations only. Destination Native interfaces
// still validate addresses, hashes, ABI bytes and signed envelopes.
export function suggestedDestinations(text, zh) {
  const value = text.trim();
  const item = (id, label, payload) => ({ id, label, payload });
  if (/^0x[\da-fA-F]{64}$/.test(value)) return [
    item("chain-data", zh ? "查询交易与回执" : "Inspect transaction and receipt", { kind: "transaction-inspection", hash: value, run: true }),
    item("contract", zh ? "选择 ABI 分析交易 / Trace" : "Analyze transaction with ABI / trace", { kind: "transaction-debug", hash: value }),
  ];
  if (/^0x[\da-fA-F]{40}$/.test(value)) return [
    item("balance", zh ? "查询余额与 Nonce" : "Inspect balance and nonce", { kind: "account-balance", address: value, run: true }),
    item("chain-data", "Code / Storage", { kind: "account-storage", mode: "code", address: value }),
    item("chain-data", zh ? "账户委托 / 7702" : "Delegation / 7702", { kind: "account-delegation", address: value, run: true }),
    item("history", zh ? "交易历史" : "Transaction history", { kind: "account-history", address: value }),
  ];
  if (/^0x(?:[\da-fA-F]{2}){4,}$/.test(value)) return [
    item("abi", zh ? "解码 Calldata" : "Decode calldata", { kind: "abi-decode", data: value }),
    item("codecs", zh ? "解析已签名 Raw Tx" : "Decode signed raw transaction", { kind: "raw-transaction", raw: value }),
  ];
  return [];
}

export default function CommandPalette({ open, onClose, onSelect, clipboardRequest }) {
  const { t, locale } = useI18n();
  const zh = locale === "zh";
  const [query, setQuery] = useState("");
  const [selected, setSelected] = useState(0);
  const input = useRef(null);
  const [clipboardNotice, setClipboardNotice] = useState("");
  const [clipboardValue, setClipboardValue] = useState("");
  useEffect(() => {
    if (!open) return;
    setClipboardValue(""); setClipboardNotice("");
    if (!clipboardRequest) return;
    if (clipboardRequest.unavailable) { setClipboardNotice(zh ? "无法读取剪贴板，请手动粘贴。" : "Clipboard unavailable. Paste manually."); return; }
    const value = clipboardRequest.value?.trim() || "";
    // Never render arbitrary clipboard secrets. Only bounded recognized public shapes.
    if (value.length <= 131072 && suggestedDestinations(value, zh).length) {
      setClipboardValue(value); setSelected(0); setClipboardNotice(zh ? "已识别剪贴板内容；选择目标工具，内容不会在此显示。" : "Clipboard recognized. Choose a destination; contents are not displayed here.");
    } else setClipboardNotice(zh ? "剪贴板未识别为地址、哈希或 Calldata；内容未显示。" : "Clipboard is not a recognized address, hash or calldata; contents were not displayed.");
  }, [open, clipboardRequest, zh]);
  const results = useMemo(() => {
    const destinations = suggestedDestinations(query || clipboardValue, zh);
    if (destinations.length) return destinations;
    const filter = query.trim().toLocaleLowerCase();
    const tools = shellItems.filter(item => item.toolKey && (!filter || `${t(item.labelKey)} ${item.id}`.toLocaleLowerCase().includes(filter))).map(item => ({ id: item.id, label: t(item.labelKey) }));
    const label = zh ? "地址标签" : "Address labels";
    if (!filter || `${label} address-book`.toLocaleLowerCase().includes(filter)) tools.push({ id: "address-book", label });
    return tools;
  }, [query, clipboardValue, zh, t]);
  useEffect(() => { if (!open) { setQuery(""); setClipboardValue(""); setSelected(0); setClipboardNotice(""); } }, [open]);
  const choose = item => { if (item) { onClose(); setQuery(""); setClipboardValue(""); onSelect(item.id, item.payload); } };
  return <Modal open={open} onCancel={onClose} footer={null} title={zh ? "快捷打开 · Ctrl / ⌘ K" : "Quick open · Ctrl / ⌘ K"} afterOpenChange={visible => { if (visible) input.current?.focus(); }} width={620}>
    <Input ref={input} aria-label={zh ? "工具名、地址、交易哈希或 Calldata" : "Tool, address, transaction hash or calldata"} value={query} maxLength={131072} autoComplete="off" onChange={event => { setClipboardValue(""); setClipboardNotice(""); setQuery(event.target.value); setSelected(0); }}
      onKeyDown={event => {
        if (event.nativeEvent?.isComposing) return;
        if (event.key === "ArrowDown") { event.preventDefault(); setSelected(value => Math.min(value + 1, results.length - 1)); }
        if (event.key === "ArrowUp") { event.preventDefault(); setSelected(value => Math.max(0, value - 1)); }
        if (event.key === "Enter") { event.preventDefault(); choose(results[selected] || results[0]); }
      }} />
    {clipboardNotice && <p role="status" className="text-xs text-muted-foreground">{clipboardNotice}</p>}
    <div className="mt-3 max-h-80 overflow-auto" role="listbox" aria-label={zh ? "目标工具" : "Destinations"}>
      {results.map((item, index) => <button type="button" role="option" aria-selected={selected === index} key={`${item.id}:${index}`} onMouseMove={() => setSelected(index)} onClick={() => choose(item)} className={`block w-full rounded-md border-0 px-3 py-2 text-left text-sm ${selected === index ? "bg-accent text-accent-foreground" : "bg-transparent text-foreground"}`}>{item.label}</button>)}
      {!results.length && <p className="text-sm text-muted-foreground">{zh ? "没有匹配工具" : "No matching tools"}</p>}
    </div>
  </Modal>;
}
