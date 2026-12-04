import React, { useEffect, useRef, useState } from "react";
import { AlertTriangle, Check, ChevronRight, Copy, Info, Inbox } from "lucide-react";
import { cn } from "./primitives.jsx";
import { useI18n } from "../../lib/i18n.jsx";
import { useToolActive } from "../../state/ToolLifecycleContext.jsx";

// Keep scrolling cards border-only: blurred shadows force expensive repainting
// in WebKitGTK (measured at ~40 ms/frame versus ~17 ms without them).
// Regular tools use a form/result split. Wide history tables use a compact
// filter bar above their results; single-purpose converters may stay one card.

// Tools inherit activity from ToolActivityProvider; useToolActive() governs
// view subscriptions and async replies. Hidden tools retain non-secret drafts,
// clear secret inputs and invalidate unexecuted confirmations. Hiding a view
// never cancels an authorized Native operation.
// The named shell container sets wide independent scrolling; narrow windows
// use one natural page scroll. No sticky forms or paint containment clipping.
// Use ToolLayout or ToolTabs as the page root. A ToolTabs pane may also contain
// ordinary long content; that pane owns its scrolling independently.
export function ToolLayout({ form, result, toolbar, className }) {
  return (
    <div className={cn("tool-workspace", className)}>
      {toolbar && <div className="shrink-0">{toolbar}</div>}
      <div className="tool-layout">
        <div className="tool-layout-pane" tabIndex={0}>{form}</div>
        <div className="tool-layout-pane" tabIndex={0}>{result}</div>
      </div>
    </div>
  );
}

// Collapsible block for rarely changed parameters; summary shows current values.
export function AdvancedOptions({ title, summary, children }) {
  return (
    <details className="form-advanced group">
      <summary className="flex items-center gap-1.5 text-xs font-medium text-muted-foreground hover:text-foreground">
        <ChevronRight className="form-advanced-chevron size-3.5 transition-transform" aria-hidden />
        <span>{title}</span>
        {summary ? <span className="truncate font-normal text-muted-foreground/80">· {summary}</span> : null}
      </summary>
      <div className="mt-3 flex flex-col gap-3">{children}</div>
    </details>
  );
}

export function FormPanel({ children, footer, className }) {
  return (
    <section className={cn("rounded-lg border border-border bg-card text-card-foreground", className)}>
      <div className="divide-y divide-border">{children}</div>
      {footer ? <div className="flex flex-col gap-2 border-t border-border bg-muted/40 p-4">{footer}</div> : null}
    </section>
  );
}

export function FormSection({ title, extra, children, className }) {
  return (
    <div className={cn("flex flex-col gap-3 p-4", className)}>
      {title ? (
        <div className="flex min-w-0 flex-wrap items-center justify-between gap-2">
          <h3 className="m-0 min-w-0 break-words text-xs font-semibold tracking-wide text-muted-foreground">{title}</h3>
          {extra ? <div className="flex min-w-0 flex-wrap items-center gap-2">{extra}</div> : null}
        </div>
      ) : null}
      {children}
    </div>
  );
}

export function Field({ label, htmlFor, hint, extra, children }) {
  return (
    <div className="flex min-w-0 flex-col gap-1.5">
      {label || extra ? (
        <div className="flex min-w-0 flex-wrap items-center justify-between gap-2">
          {label ? (
            htmlFor ? (
              <label htmlFor={htmlFor} className="min-w-0 break-words text-[13px] font-medium text-foreground">{label}</label>
            ) : (
              <span className="min-w-0 break-words text-[13px] font-medium text-foreground">{label}</span>
            )
          ) : <span />}
          {extra ? <span className="flex min-w-0 flex-wrap items-center gap-2 text-xs text-muted-foreground">{extra}</span> : null}
        </div>
      ) : null}
      {children}
      {hint ? <p className="m-0 text-xs leading-relaxed text-muted-foreground">{hint}</p> : null}
    </div>
  );
}

export function Hint({ tone = "info", children, className }) {
  const Icon = tone === "warning" ? AlertTriangle : Info;
  return (
    <div
      className={cn(
        "flex gap-2 rounded-md px-3 py-2 text-xs leading-relaxed",
        tone === "warning" ? "bg-warning/10 text-foreground" : "bg-muted text-muted-foreground",
        className
      )}
    >
      <Icon className={cn("mt-0.5 size-3.5 shrink-0", tone === "warning" ? "text-warning" : "text-muted-foreground")} aria-hidden />
      <div className="min-w-0">{children}</div>
    </div>
  );
}

export function ResultPanel({ title, extra, children, empty, emptyText, className }) {
  return (
    <section className={cn("rounded-lg border border-border bg-card text-card-foreground", className)}>
      {title || extra ? (
        <div className="flex min-h-11 min-w-0 flex-wrap items-center justify-between gap-3 border-b border-border px-4 py-3">
          <h3 className="m-0 min-w-0 break-words text-sm font-semibold text-foreground">{title}</h3>
          {extra ? <div className="flex min-w-0 flex-wrap items-center gap-2">{extra}</div> : null}
        </div>
      ) : null}
      <div className="p-4">{empty ? <EmptyState text={emptyText} /> : children}</div>
    </section>
  );
}

export function EmptyState({ icon: Icon = Inbox, text }) {
  return (
    <div className="flex flex-col items-center justify-center gap-2 py-8 text-center">
      <span className="flex size-10 items-center justify-center rounded-full bg-muted text-muted-foreground">
        <Icon className="size-5" aria-hidden />
      </span>
      <p className="m-0 max-w-xs text-xs leading-relaxed text-muted-foreground">{text}</p>
    </div>
  );
}

const TONES = {
  success: { box: "border-success/30 bg-success/8", dot: "bg-success" },
  warning: { box: "border-warning/40 bg-warning/10", dot: "bg-warning" },
  danger: { box: "border-destructive/30 bg-destructive/8", dot: "bg-destructive" },
  info: { box: "border-primary/25 bg-primary/6", dot: "bg-primary" },
  muted: { box: "border-border bg-muted/60", dot: "bg-muted-foreground" },
};

export function StateTag({ tone = "muted", children }) {
  const colors = {
    success: "bg-success/12 text-success",
    warning: "bg-warning/15 text-warning",
    danger: "bg-destructive/12 text-destructive",
    info: "bg-primary/12 text-primary",
    muted: "bg-muted text-muted-foreground",
  };
  return (
    <span className={cn("inline-flex items-center whitespace-nowrap rounded px-1.5 py-0.5 text-[11px] font-medium leading-none", colors[tone] || colors.muted)}>
      {children}
    </span>
  );
}

// Key/value facts. Self-contained container so columns follow the panel width, not the window.
export function DataList({ items, className }) {
  return (
    <div className={cn("@container", className)}>
      <dl className="m-0 grid gap-x-6 gap-y-3 @md:grid-cols-2">
        {items.filter(Boolean).map((item) => (
          <div key={item.key} className={cn("min-w-0", item.wide && "@md:col-span-2")}>
            <dt className="text-xs text-muted-foreground">{item.label}</dt>
            <dd className="m-0 mt-0.5 break-all tabular-nums text-[13px] text-foreground">{item.children}</dd>
          </div>
        ))}
      </dl>
    </div>
  );
}

// One-line operation status with optional counters and actions; replaces stacked Alert + text rows.
export function StatusBanner({ tone = "info", title, meta, actions, className }) {
  const style = TONES[tone] || TONES.info;
  return (
    <div role="status" className={cn("flex flex-col gap-3 rounded-lg border px-4 py-3 sm:flex-row sm:items-center", style.box, className)}>
      <div className="flex min-w-0 flex-1 items-start gap-2.5">
        <span className={cn("mt-1.5 size-2 shrink-0 rounded-full", style.dot)} aria-hidden />
        <div className="min-w-0">
          <p className="m-0 text-sm font-medium text-foreground">{title}</p>
          {meta ? <div className="mt-0.5 text-xs text-muted-foreground">{meta}</div> : null}
        </div>
      </div>
      {actions ? <div className="flex min-w-0 flex-wrap gap-2">{actions}</div> : null}
    </div>
  );
}

export function CopyButton({ value, disabled = false, label }) {
  const { locale } = useI18n();
  const [state, setState] = useState("idle");
  const current = useRef({ live: false, request: 0, timer: null });
  useEffect(() => {
    const view = current.current;
    view.live = true;
    view.request++;
    setState("idle");
    return () => { view.live = false; view.request++; clearTimeout(view.timer); };
  }, [value]);
  const labels = locale === "zh"
    ? { idle: "复制", pending: "复制中", copied: "已复制", error: "复制失败，点击重试" }
    : { idle: "Copy", pending: "Copying", copied: "Copied", error: "Copy failed; retry" };
  const copy = async () => {
    const view = current.current;
    const request = ++view.request;
    clearTimeout(view.timer);
    setState("pending");
    try {
      await navigator.clipboard.writeText(String(value));
      if (!view.live || request !== view.request) return;
      setState("copied");
      view.timer = setTimeout(() => { if (view.live && view.request === request) setState("idle"); }, 1500);
    } catch { if (view.live && request === view.request) setState("error"); }
  };
  const Icon = state === "copied" ? Check : state === "error" ? AlertTriangle : Copy;
  return <button type="button" title={state === "idle" && label ? label : labels[state]} aria-label={state === "idle" && label ? label : labels[state]} disabled={disabled || value == null || value === "" || state === "pending"}
    onClick={copy} className={cn("relative inline-flex shrink-0 items-center justify-center rounded p-1 align-middle text-muted-foreground hover:bg-accent hover:text-foreground focus-visible:outline focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-ring disabled:opacity-40", state === "error" && "text-destructive")}>
    <Icon className="size-3.5" aria-hidden />{label && <span className="ml-1 text-xs">{label}</span>}<span aria-live="polite" className="sr-only">{state === "copied" || state === "error" ? labels[state] : ""}</span>
  </button>;
}

export function Mono({ children, className, title, copyable = false }) {
  return <span className="inline-flex min-w-0 items-start gap-1"><span title={title} className={cn("break-all font-mono tabular-nums text-[12px] text-foreground", className)}>{children}</span>{copyable && <CopyButton value={typeof copyable === "string" ? copyable : title || children} />}</span>;
}

// Pass expensive evidence as a function: {() => <pre>{JSON.stringify(data)}</pre>}.
// Plain JSX expressions are evaluated by the caller even while collapsed.
export function TechDetails({ summary, children, className, active: requestedActive = true }) {
  const [open, setOpen] = useState(false);
  const active = useToolActive(requestedActive);
  return (
    <details onToggle={event => { if (event.target === event.currentTarget) setOpen(event.currentTarget.open); }} className={cn("form-advanced rounded-md border border-border", className)}>
      <summary className="flex items-center gap-1.5 px-3 py-2 text-xs font-medium text-muted-foreground hover:text-foreground">
        <ChevronRight className="form-advanced-chevron size-3.5 transition-transform" aria-hidden />
        {summary}
      </summary>
      {open && active && <div className="border-t border-border px-3 py-3">{typeof children === "function" ? children() : children}</div>}
    </details>
  );
}

export function StatValue({ label, value, unit }) {
  return (
    <div className="flex flex-col gap-1">
      <span className="text-xs text-muted-foreground">{label}</span>
      <span className="break-all font-mono tabular-nums text-2xl font-semibold tracking-tight text-foreground">
        {value}
        {unit ? <span className="ml-1.5 text-sm font-medium text-muted-foreground">{unit}</span> : null}
      </span>
    </div>
  );
}
