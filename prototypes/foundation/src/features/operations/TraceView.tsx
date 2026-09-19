import type { TraceState } from '../../native/store'
import type { TraceEntry } from '../../native/types'

function renderDetail(detail: Record<string, unknown>): string {
  const text = JSON.stringify(detail, null, 2)
  return text === undefined ? '{}' : text
}

/** Paged Diagnostic Trace view: ordered, durable evidence with explicit
 *  truncation labels and artifact references. */
export function TraceView({
  operationId,
  trace,
  onLoadMore,
}: {
  operationId: number
  trace: TraceState | undefined
  onLoadMore: (operationId: number) => void
}) {
  if (!trace) {
    return (
      <section className="trace" aria-label="Diagnostic trace">
        <h3>Diagnostic Trace</h3>
        <p className="empty">No trace loaded.</p>
      </section>
    )
  }
  return (
    <section className="trace" aria-label="Diagnostic trace">
      <h3>Diagnostic Trace</h3>
      {trace.entries.length === 0 && !trace.loading ? <p className="empty">No entries.</p> : null}
      <ol>
        {trace.entries.map((entry: TraceEntry) => (
          <li key={entry.seq}>
            <details>
              <summary>
                <span className="seq">#{entry.seq}</span> <span className="kind">{entry.kind}</span>
              </summary>
              <pre>{renderDetail(entry.detail)}</pre>
            </details>
          </li>
        ))}
      </ol>
      {trace.nextAfter !== null ? (
        <button type="button" onClick={() => onLoadMore(operationId)} disabled={trace.loading}>
          {trace.loading ? 'Loading…' : 'Load more'}
        </button>
      ) : null}
    </section>
  )
}
