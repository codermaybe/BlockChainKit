import { useEffect } from 'react'
import { useSyncExternalStore } from 'react'

import { ErrorPanel } from './components/ErrorPanel'
import { OperationsList } from './features/operations/OperationsList'
import { OperationDetail } from './features/operations/OperationDetail'
import { StartForm } from './features/operations/StartForm'
import type { WorkbenchClient } from './native/client'
import { tauriClient } from './native/client'
import { bindEngineEvents } from './native/events'
import { OperationsStore } from './native/store'

export type EventBinder = typeof bindEngineEvents

/**
 * Three-pane Workbench surface: input/context, Operation list, detail/trace.
 * The store is a disposable projection — after a WebView reload it rebuilds
 * entirely from authoritative queries; nothing is persisted client-side.
 */
export function App({
  store,
  bindEvents = bindEngineEvents,
}: {
  store: OperationsStore
  bindEvents?: EventBinder
}) {
  const snapshot = useSyncExternalStore(store.subscribe, store.getSnapshot)
  const selected = snapshot.operations.find((operation) => operation.id === snapshot.selectedId) ?? null

  useEffect(() => {
    let unbind: (() => void) | null = null
    let disposed = false
    void (async () => {
      try {
        // Subscribe first, then hydrate and resync once. This closes the
        // reload window between the authoritative list query and listener
        // installation; events remain notifications, never source of truth.
        const fn = await bindEvents(
          (event) => store.applyEvent(event),
          () => void store.resyncAll(),
        )
        if (disposed) {
          fn()
          return
        }
        unbind = fn
        await store.init()
        if (!disposed && store.getSnapshot().status === 'ready') {
          await store.resyncAll()
        }
      } catch (error) {
        if (!disposed) {
          store.reportConnectionFailure(error)
        }
      }
    })()
    return () => {
      disposed = true
      unbind?.()
    }
  }, [store, bindEvents])

  return (
    <div className="app">
      <header className="app-header">
        <h1>BlockchainKit — Foundation Prototype</h1>
        <p className="connection" aria-live="polite">
          {snapshot.status === 'connecting' ? 'Connecting to Native Core…' : null}
          {snapshot.status === 'ready' ? `Native Core ready (protocol handshake ok)` : null}
          {snapshot.status === 'failed' ? 'Native Core connection failed' : null}
          {snapshot.rebuilds > 0 ? <span className="muted"> · {snapshot.rebuilds} rebuild(s) from authoritative queries</span> : null}
        </p>
      </header>

      {snapshot.status === 'failed' && snapshot.protocolError ? (
        <ErrorPanel title="Connection failure" error={snapshot.protocolError} />
      ) : null}
      {snapshot.actionError ? (
        <ErrorPanel
          title="Last action failed"
          error={snapshot.actionError}
          onDismiss={() => store.dismissActionError()}
        />
      ) : null}

      <main className="panes">
        <div className="pane pane--start">
          <StartForm
            busy={snapshot.busy}
            onStart={(request, credential) => void store.start(request, credential)}
          />
        </div>
        <div className="pane pane--list">
          <OperationsList
            operations={snapshot.operations}
            selectedId={snapshot.selectedId}
            onSelect={(id) => void store.select(id)}
          />
        </div>
        <div className="pane pane--detail">
          <OperationDetail
            operation={selected}
            trace={snapshot.selectedId !== null ? snapshot.traces[snapshot.selectedId] : undefined}
            busy={snapshot.busy}
            onCancel={(id) => void store.cancel(id)}
            onLoadMore={(id) => void store.loadMore(id)}
          />
        </div>
      </main>
    </div>
  )
}

export function createDefaultStore(): OperationsStore {
  return new OperationsStore(tauriClient)
}

export type { WorkbenchClient }
