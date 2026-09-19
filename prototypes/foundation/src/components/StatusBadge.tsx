import { TERMINAL_STATES, type OperationState } from '../native/types'

const LABELS: Record<OperationState, string> = {
  prepared: 'Prepared',
  running: 'Running',
  cancel_requested: 'Cancel requested',
  succeeded: 'Succeeded',
  failed: 'Failed',
  cancelled: 'Cancelled',
  interrupted: 'Interrupted',
}

export function StatusBadge({ state }: { state: OperationState }) {
  const tone = TERMINAL_STATES.has(state)
    ? state === 'succeeded'
      ? 'badge--ok'
      : state === 'interrupted'
        ? 'badge--neutral'
        : 'badge--bad'
    : 'badge--busy'
  return (
    <span className={`badge ${tone}`} role="status" aria-label={`Operation state: ${LABELS[state]}`}>
      {LABELS[state]}
    </span>
  )
}
