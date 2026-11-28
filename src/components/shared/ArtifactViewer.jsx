import { useLayoutEffect, useRef, useState } from "react";
import { Alert, Button } from "antd";
import { getArtifactPage } from "../../native/client.js";
import { useI18n } from "../../lib/i18n.jsx";

const PAGE_BYTES = 16384;

export default function ArtifactViewer({ operationId, artifact, active = true }) {
  const { locale } = useI18n();
  const zh = locale === "zh";
  const [open, setOpen] = useState(false);
  const [page, setPage] = useState(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const [offsets, setOffsets] = useState([0]);
  const [index, setIndex] = useState(0);
  const [requested, setRequested] = useState({ offset: 0, index: 0 });
  const request = useRef({ generation: 0, busy: false });

  // Invalidate the previous view before its replacement can receive a click.
  // A passive reset could otherwise discard a request made just after commit.
  useLayoutEffect(() => {
    const view = request.current;
    view.generation += 1;
    view.busy = false;
    setOpen(false); setPage(null); setBusy(false); setError("");
    setOffsets([0]); setIndex(0);
    return () => { view.generation += 1; view.busy = false; };
  }, [active, operationId, artifact.id]);

  const load = async (offset, nextIndex) => {
    if (!active || request.current.busy) return;
    const generation = ++request.current.generation;
    request.current.busy = true;
    setOpen(true); setBusy(true); setPage(null); setError("");
    setRequested({ offset, index: nextIndex });
    try {
      const next = await getArtifactPage(operationId, artifact.id, { offset, limit: PAGE_BYTES });
      if (request.current.generation !== generation) return;
      if (next.operation_id !== operationId || next.artifact.id !== artifact.id || next.offset !== offset
        || (artifact.sha256 && next.artifact.sha256 !== artifact.sha256)) {
        throw new Error(zh ? "返回的证据与所选任务不一致" : "Evidence does not match the selected task");
      }
      setPage(next); setIndex(nextIndex);
      setOffsets((previous) => previous[nextIndex] === offset ? previous : [...previous.slice(0, nextIndex), offset]);
    } catch (cause) {
      if (request.current.generation === generation) setError(cause?.message || (zh ? "读取证据失败" : "Could not read evidence"));
    } finally {
      if (request.current.generation === generation) {
        request.current.busy = false;
        setBusy(false);
      }
    }
  };
  const close = () => {
    request.current.generation += 1;
    request.current.busy = false;
    setOpen(false); setPage(null); setBusy(false); setError("");
    setOffsets([0]); setIndex(0);
  };

  return <div className="flex flex-col gap-2">
    <div className="flex flex-wrap items-center gap-2">
      <Button size="small" disabled={!active} aria-expanded={open} onClick={open ? close : () => load(0, 0)}>
        {open ? (zh ? "收起证据" : "Hide evidence") : (zh ? "查看完整证据" : "View complete evidence")} #{artifact.id}
      </Button>
      {open && <span className="text-xs text-muted-foreground">{zh ? "分页查看本机保存的证据" : "Pages of evidence saved on this device"}</span>}
    </div>
    {open && <div aria-busy={busy} className="flex flex-col gap-2 rounded-md border border-border p-3">
      {busy && <p role="status" className="m-0 text-xs">{zh ? "正在读取证据…" : "Loading evidence…"}</p>}
      {error && <>
        <Alert type="error" showIcon title={error} />
        <Button size="small" onClick={() => load(requested.offset, requested.index)}>{zh ? "重新读取" : "Read again"}</Button>
      </>}
      {page && <>
        <div className="flex flex-wrap items-center justify-between gap-2">
          <span className="text-xs text-muted-foreground">
            {page.encoding === "hex" ? (zh ? "二进制 · 十六进制" : "Binary · hex") : "UTF-8"}
            {` · ${page.artifact.size ? page.offset + 1 : 0}–${page.next_offset ?? page.artifact.size} / ${page.artifact.size} bytes`}
          </span>
          <div className="flex gap-2">
            <Button size="small" disabled={busy || index === 0} onClick={() => load(offsets[index - 1], index - 1)}>{zh ? "上一页" : "Previous page"}</Button>
            <Button size="small" disabled={busy || page.next_offset == null} onClick={() => load(page.next_offset, index + 1)}>{zh ? "下一页" : "Next page"}</Button>
          </div>
        </div>
        <pre aria-label={zh ? "证据内容" : "Evidence content"} tabIndex={0} className="m-0 max-h-80 overflow-auto whitespace-pre-wrap break-all rounded bg-muted p-2 text-xs">{page.content || (zh ? "（空文件）" : "(empty file)")}</pre>
      </>}
    </div>}
  </div>;
}
