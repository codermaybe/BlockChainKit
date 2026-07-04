import React from "react";

export function cn(...classes) {
  return classes.filter(Boolean).join(" ");
}

export function Panel({ className, children }) {
  return (
    <section className={cn("rounded-lg border border-border bg-card text-card-foreground shadow-sm", className)}>
      {children}
    </section>
  );
}

export function PanelHeader({ icon: Icon, title, description, action }) {
  return (
    <div className="flex items-start justify-between gap-4 border-b border-border px-5 py-4">
      <div className="flex min-w-0 items-start gap-3">
        {Icon ? (
          <span className="mt-0.5 flex size-8 shrink-0 items-center justify-center rounded-lg bg-accent text-accent-foreground">
            <Icon className="size-4" />
          </span>
        ) : null}
        <div className="min-w-0">
          <h3 className="truncate text-sm font-semibold leading-none text-foreground">{title}</h3>
          {description ? (
            <p className="mt-1.5 text-xs leading-relaxed text-muted-foreground">{description}</p>
          ) : null}
        </div>
      </div>
      {action ? <div className="shrink-0">{action}</div> : null}
    </div>
  );
}

export function PanelBody({ className, children }) {
  return <div className={cn("p-5", className)}>{children}</div>;
}

export function Button({ variant = "default", size = "default", className, children, ...props }) {
  const variants = {
    default: "border-transparent bg-primary text-primary-foreground hover:opacity-90",
    outline: "border-border bg-card text-foreground hover:border-primary/40 hover:bg-muted",
    secondary: "border-transparent bg-secondary text-secondary-foreground hover:bg-secondary/80",
    ghost: "border-transparent text-muted-foreground hover:bg-muted hover:text-foreground",
  };
  const sizes = {
    default: "h-9 px-3",
    sm: "h-8 px-2.5 text-xs",
    icon: "size-9 p-0",
  };

  return (
    <button
      className={cn(
        "inline-flex shrink-0 items-center justify-center gap-1.5 rounded-lg border text-sm font-medium transition-all outline-none",
        "focus-visible:border-ring focus-visible:ring-2 focus-visible:ring-ring/35 active:translate-y-px disabled:pointer-events-none disabled:opacity-50",
        variants[variant] || variants.default,
        sizes[size] || sizes.default,
        className
      )}
      {...props}
    >
      {children}
    </button>
  );
}

export function Badge({ tone = "default", className, children }) {
  const tones = {
    default: "bg-secondary text-secondary-foreground",
    primary: "border border-primary/25 bg-primary/15 text-primary",
    success: "border border-success/25 bg-success/15 text-success",
    warning: "border border-warning/25 bg-warning/15 text-warning",
    danger: "border border-destructive/25 bg-destructive/15 text-destructive",
  };

  return (
    <span
      className={cn(
        "inline-flex items-center gap-1 rounded-md px-2 py-0.5 text-[11px] font-medium leading-none",
        tones[tone] || tones.default,
        className
      )}
    >
      {children}
    </span>
  );
}

export function StatusDot({ tone = "success" }) {
  const color = {
    success: "bg-success",
    warning: "bg-warning",
    danger: "bg-destructive",
    muted: "bg-muted-foreground",
  }[tone];

  return (
    <span className="relative flex size-2 shrink-0">
      {tone === "success" ? (
        <span className={cn("absolute inline-flex h-full w-full animate-ping rounded-full opacity-60", color)} />
      ) : null}
      <span className={cn("relative inline-flex size-2 rounded-full", color)} />
    </span>
  );
}

export function Address({ value, className }) {
  const short = value && value.length > 14 ? `${value.slice(0, 8)}...${value.slice(-6)}` : value;
  return (
    <span
      title={value}
      className={cn(
        "inline-flex max-w-full items-center truncate rounded-md bg-muted px-1.5 py-0.5 font-mono text-[12px] text-foreground/90",
        className
      )}
    >
      {short}
    </span>
  );
}
