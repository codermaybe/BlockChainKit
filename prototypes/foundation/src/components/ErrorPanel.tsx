/** Persistent, visible error surface. Errors are never toast-only
 *  (code-constraints §6). */
export function ErrorPanel({
  title,
  error,
  onDismiss,
}: {
  title: string
  error: string | null
  onDismiss?: () => void
}) {
  if (!error) {
    return null
  }
  return (
    <section className="error-panel" role="alert" aria-live="polite">
      <header>
        <strong>{title}</strong>
        {onDismiss ? (
          <button type="button" onClick={onDismiss} aria-label="Dismiss error">
            Dismiss
          </button>
        ) : null}
      </header>
      <pre>{error}</pre>
    </section>
  )
}
