export function cn(...classes) {
  return classes.filter(Boolean).join(" ");
}

// Shell actions share the same control height, boundary and keyboard treatment.
export const toolbarControl = "inline-flex h-8 items-center justify-center gap-1.5 rounded-md border border-border bg-card text-muted-foreground hover:border-primary/40 hover:text-foreground focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-ring";
