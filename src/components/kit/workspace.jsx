import React from "react";
import { AlertTriangle, ChevronRight, Info, Inbox } from "lucide-react";
import { cn } from "./primitives.jsx";

// Layout kit for tool pages: inputs on the left, results on the right (stacked below xl).

// Container query (main is @container) so the split follows available width, not the window.
export function ToolLayout({ form, result, className }) {
  return (
    <div className={cn("grid items-start gap-5 @4xl:grid-cols-[minmax(340px,400px)_minmax(0,1fr)]", className)}>
      <div className="min-w-0 @4xl:sticky @4xl:top-0">{form}</div>
      <div className="min-w-0">{result}</div>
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
    <section className={cn("rounded-lg border border-border bg-card text-card-foreground shadow-sm", className)}>
      <div className="divide-y divide-border">{children}</div>
      {footer ? <div className="flex flex-col gap-2 border-t border-border bg-muted/40 px-5 py-4">{footer}</div> : null}
    </section>
  );
}

export function FormSection({ title, extra, children, className }) {
  return (
    <div className={cn("flex flex-col gap-3 px-5 py-4", className)}>
      {title ? (
        <div className="flex items-center justify-between gap-2">
          <h3 className="m-0 text-xs font-semibold tracking-wide text-muted-foreground">{title}</h3>
          {extra}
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
        <div className="flex items-center justify-between gap-2">
          {label ? (
            htmlFor ? (
              <label htmlFor={htmlFor} className="text-[13px] font-medium text-foreground">{label}</label>
            ) : (
              <span className="text-[13px] font-medium text-foreground">{label}</span>
            )
          ) : <span />}
          {extra ? <span className="text-xs text-muted-foreground">{extra}</span> : null}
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
    <section className={cn("rounded-lg border border-border bg-card text-card-foreground shadow-sm", className)}>
      {title || extra ? (
        <div className="flex min-h-12 items-center justify-between gap-3 border-b border-border px-5 py-3">
          <h3 className="m-0 text-sm font-semibold text-foreground">{title}</h3>
          {extra}
        </div>
      ) : null}
      <div className="p-5">{empty ? <EmptyState text={emptyText} /> : children}</div>
    </section>
  );
}

export function EmptyState({ icon: Icon = Inbox, text }) {
  return (
    <div className="flex flex-col items-center justify-center gap-2 py-12 text-center">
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
            <dd className="m-0 mt-0.5 break-all text-[13px] text-foreground">{item.children}</dd>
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
    <div className={cn("flex flex-col gap-3 rounded-lg border px-4 py-3 sm:flex-row sm:items-center", style.box, className)}>
      <div className="flex min-w-0 flex-1 items-start gap-2.5">
        <span className={cn("mt-1.5 size-2 shrink-0 rounded-full", style.dot)} aria-hidden />
        <div className="min-w-0">
          <p className="m-0 text-sm font-medium text-foreground">{title}</p>
          {meta ? <div className="mt-0.5 text-xs text-muted-foreground">{meta}</div> : null}
        </div>
      </div>
      {actions ? <div className="flex shrink-0 flex-wrap gap-2">{actions}</div> : null}
    </div>
  );
}

export function Mono({ children, className, title }) {
  return <span title={title} className={cn("break-all font-mono text-[12px] text-foreground", className)}>{children}</span>;
}

// Collapsed technical evidence (endpoints, ids, digests, raw JSON) kept out of the primary reading path.
export function TechDetails({ summary, children, className }) {
  return (
    <details className={cn("form-advanced rounded-md border border-border", className)}>
      <summary className="flex items-center gap-1.5 px-3 py-2 text-xs font-medium text-muted-foreground hover:text-foreground">
        <ChevronRight className="form-advanced-chevron size-3.5 transition-transform" aria-hidden />
        {summary}
      </summary>
      <div className="border-t border-border px-3 py-3">{children}</div>
    </details>
  );
}

export function StatValue({ label, value, unit }) {
  return (
    <div className="flex flex-col gap-1">
      <span className="text-xs text-muted-foreground">{label}</span>
      <span className="break-all font-mono text-2xl font-semibold tracking-tight text-foreground">
        {value}
        {unit ? <span className="ml-1.5 text-sm font-medium text-muted-foreground">{unit}</span> : null}
      </span>
    </div>
  );
}
