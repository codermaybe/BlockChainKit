import { StatusBadge } from '../../components/StatusBadge'
import type { Operation } from '../../native/types'
import { methodLabel } from '../../native/types'

export function OperationsList({
  operations,
  selectedId,
  onSelect,
}: {
  operations: Operation[]
  selectedId: number | null
  onSelect: (id: number) => void
}) {
  if (operations.length === 0) {
    return (
      <section className="operations-list" aria-label="Operations">
        <h2>Operations</h2>
        <p className="empty">No Operations yet — start one from the form.</p>
      </section>
    )
  }
  return (
    <section className="operations-list" aria-label="Operations">
      <h2>Operations</h2>
      <ul>
        {operations.map((operation) => (
          <li key={operation.id}>
            <button
              type="button"
              className={operation.id === selectedId ? 'selected' : undefined}
              aria-current={operation.id === selectedId ? 'true' : undefined}
              onClick={() => onSelect(operation.id)}
            >
              <span className="operation-id">#{operation.id}</span>
              <span className="operation-method">{methodLabel(operation.plan_snapshot.method)}</span>
              <StatusBadge state={operation.state} />
            </button>
          </li>
        ))}
      </ul>
    </section>
  )
}
