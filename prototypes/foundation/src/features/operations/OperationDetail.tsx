import { ErrorPanel } from '../../components/ErrorPanel'
import { StatusBadge } from '../../components/StatusBadge'
import type { TraceState } from '../../native/store'
import { TERMINAL_STATES, describeError, methodLabel, type Operation } from '../../native/types'
import { TraceView } from './TraceView'

export function OperationDetail({
  operation,
  trace,
  busy,
  onCancel,
  onLoadMore,
}: {
  operation: Operation | null
  trace: TraceState | undefined
  busy: boolean
  onCancel: (id: number) => void
  onLoadMore: (id: number) => void
}) {
  if (!operation) {
    return (
      <section className="operation-detail" aria-label="Operation detail">
        <h2>Detail</h2>
        <p className="empty">Select an Operation to inspect it.</p>
      </section>
    )
  }
  const cancellable = operation.state === 'prepared' || operation.state === 'running' || operation.state === 'cancel_requested'
  return (
    <section className="operation-detail" aria-label="Operation detail">
      <h2>
        Operation #{operation.id} <StatusBadge state={operation.state} />
      </h2>
      <div className="cancel-row">
        <button
          type="button"
          onClick={() => onCancel(operation.id)}
          disabled={busy || !cancellable}
          aria-disabled={busy || !cancellable}
        >
          Request cancel
        </button>
        {TERMINAL_STATES.has(operation.state) ? (
          <span className="muted">terminal — cancel would only be journalled</span>
        ) : null}
      </div>

      <dl className="facts">
        <dt>Request id</dt>
        <dd>
          <code>{operation.request_id}</code>
        </dd>
        <dt>Prepared plan digest</dt>
        <dd>
          <code>{operation.plan_digest}</code>
        </dd>
        <dt>Endpoint (record form)</dt>
        <dd>
          <code>{operation.plan_snapshot.endpoint}</code>
        </dd>
        <dt>Method</dt>
        <dd>
          <code>{methodLabel(operation.plan_snapshot.method)}</code>
        </dd>
        <dt>Adapter</dt>
        <dd>
          <code>{operation.adapter_kind}</code>
        </dd>
        <dt>Observed network identity</dt>
        <dd>
          <code>{operation.observed_chain_id ?? '—'}</code>
        </dd>
        <dt>Expected network</dt>
        <dd>
          <code>{operation.plan_snapshot.expected_network ?? '—'}</code>
        </dd>
        {operation.source_operation_id !== null ? (
          <>
            <dt>Retry of</dt>
            <dd>#{operation.source_operation_id}</dd>
          </>
        ) : null}
      </dl>

      {operation.result ? (
        <section className="result" aria-label="Result">
          <h3>Result</h3>
          <dl className="facts">
            <dt>{operation.result.kind}</dt>
            <dd>
              <code>{operation.result.value}</code>
            </dd>
            <dt>Raw size</dt>
            <dd>{operation.result.raw_size} bytes</dd>
            {operation.result.artifact ? (
              <>
                <dt>Managed artifact</dt>
                <dd>
                  <code>
                    #{operation.result.artifact.id} {operation.result.artifact.kind} ·{' '}
                    {operation.result.artifact.size} bytes
                  </code>
                  <div>
                    <code>{operation.result.artifact.sha256}</code>
                  </div>
                </dd>
              </>
            ) : null}
          </dl>
        </section>
      ) : null}

      {operation.error ? (
        <ErrorPanel title="Structured error" error={describeError(operation.error)} />
      ) : null}

      <TraceView operationId={operation.id} trace={trace} onLoadMore={onLoadMore} />
    </section>
  )
}
