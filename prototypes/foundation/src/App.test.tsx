// @vitest-environment jsdom
import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react'
import { afterEach, describe, expect, it, vi } from 'vitest'

import { App } from './App'
import { OperationsStore } from './native/store'
import { FakeClient, makeOperation } from './testing/fakeClient'
import type { EngineEvent } from './native/types'

afterEach(cleanup)

/** Event binder fake: never touches Tauri; hands captured callbacks back to
 *  the test so event-driven updates can be simulated. */
function fakeBinder() {
  const handlers = { onEvent: (_event: EngineEvent) => {}, onResync: () => {} }
  const binder = vi.fn(async (onEvent: (event: EngineEvent) => void, onResync: () => void) => {
    handlers.onEvent = onEvent
    handlers.onResync = onResync
    return () => {}
  })
  return { binder, handlers }
}

function renderApp(client: FakeClient, binder = fakeBinder().binder) {
  const store = new OperationsStore(client)
  return { store, ...render(<App store={store} bindEvents={binder} />) }
}

describe('App', () => {
  it('shows the empty state and connection status after init', async () => {
    const client = new FakeClient()
    renderApp(client)

    expect(await screen.findByText(/Native Core ready/)).toBeTruthy()
    expect(screen.getByText(/No Operations yet/)).toBeTruthy()
  })

  it('keeps event subscription failures visible', async () => {
    const client = new FakeClient()
    const binder = vi.fn(async () => {
      throw new Error('event subscription failed')
    })
    renderApp(client, binder)

    const panel = await screen.findByRole('alert')
    expect(panel.textContent).toContain('event subscription failed')
    expect(screen.getByText('Native Core connection failed')).toBeTruthy()
  })

  it('hydrates operations after a reload and renders the detail pane', async () => {
    const client = new FakeClient()
    const operation = makeOperation({
      state: 'failed',
      error: { code: 'rpc_rejected', message: 'node busy', detail: {}, sources: [] },
    })
    client.operations.set(operation.id, operation)
    client.traces.set(operation.id, [
      { seq: 1, at_ms: 1, kind: 'plan_prepared', detail: {} },
      { seq: 2, at_ms: 2, kind: 'rpc_error', detail: { classification: 'rpc_error' } },
    ])
    renderApp(client)

    const row = await screen.findByRole('button', { name: new RegExp(`#${operation.id}`) })
    fireEvent.click(row)

    expect(await screen.findByText(/Diagnostic Trace/)).toBeTruthy()
    expect(screen.getByText(/plan_prepared/)).toBeTruthy()
    // The structured error stays visible in the detail pane (no toast-only).
    expect(screen.getByRole('alert')).toBeTruthy()
    // Terminal state: cancel is disabled.
    const cancel = screen.getByRole('button', { name: /Request cancel/ })
    expect((cancel as HTMLButtonElement).disabled).toBe(true)
  })

  it('starts an operation through the form and lists it', async () => {
    const client = new FakeClient()
    renderApp(client)
    await screen.findByText(/Native Core ready/)

    fireEvent.click(screen.getByRole('button', { name: /^Start$/ }))

    await waitFor(() => expect(client.calls.start).toBe(1))
    // The new operation appears as a selectable row in the list pane.
    await waitFor(() => expect(screen.getAllByRole('button', { name: /#\d+/ }).length).toBe(1))
  })

  it('imports a connection credential separately and clears its input', async () => {
    const client = new FakeClient()
    renderApp(client)
    await screen.findByText(/Native Core ready/)

    fireEvent.change(screen.getByLabelText('Adapter'), { target: { value: 'json_rpc' } })
    const credential = screen.getByLabelText('Session credential (optional)') as HTMLInputElement
    fireEvent.change(credential, { target: { value: 'session-only-secret' } })
    fireEvent.click(screen.getByRole('button', { name: /^Start$/ }))

    await waitFor(() => expect(client.calls.importConnectionCredential).toBe(1))
    await waitFor(() => expect(client.calls.revokeConnectionCredential).toBe(1))
    expect(credential.value).toBe('')
  })

  it('keeps start failures visible in a persistent error panel', async () => {
    const client = new FakeClient()
    client.startError = { code: 'invalid_scenario', message: 'value_hex must be 0x…', detail: null, sources: [] }
    renderApp(client)
    await screen.findByText(/Native Core ready/)

    fireEvent.click(screen.getByRole('button', { name: /^Start$/ }))

    const panel = await screen.findByRole('alert')
    expect(panel.textContent).toContain('invalid_scenario')
    expect(panel.textContent).toContain('value_hex must be 0x…')
  })

  it('applies engine events to the list', async () => {
    const client = new FakeClient()
    const captured = { onEvent: (_: EngineEvent) => {}, onResync: () => {} }
    const binder = vi.fn(async (onEvent: (event: EngineEvent) => void, onResync: () => void) => {
      captured.onEvent = onEvent
      captured.onResync = onResync
      return () => {}
    })
    const operation = makeOperation({ state: 'running', last_event_seq: 1 })
    client.operations.set(operation.id, operation)
    client.traces.set(operation.id, [{ seq: 1, at_ms: 1, kind: 'rpc_request', detail: {} }])
    renderApp(client, binder)
    await screen.findByText(/Native Core ready/)

    // Production publishes only after the snapshot and journal commit. Keep
    // the fake's authoritative query state in that same order.
    client.setState(operation.id, 'succeeded')
    client.appendEntry(operation.id, {
      seq: 2,
      at_ms: 2,
      kind: 'state_changed',
      detail: { from: 'running', to: 'succeeded' },
    })
    captured.onEvent({ operation_id: operation.id, seq: 2, state: 'succeeded' })

    await waitFor(() =>
      expect(screen.getByRole('status').textContent).toContain('Succeeded'),
    )
  })
})
