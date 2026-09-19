import { describe, expect, it, vi } from 'vitest'

import { OperationsStore } from './store'
import { FakeClient, makeEntry, makeOperation } from '../testing/fakeClient'

async function settle(): Promise<void> {
  // Let microtask chains (rebuild Promise.all etc.) drain.
  for (let i = 0; i < 10; i += 1) {
    await Promise.resolve()
  }
}

describe('OperationsStore.init', () => {
  it('hydrates from the authoritative list and reports ready', async () => {
    const client = new FakeClient()
    const operation = makeOperation()
    client.operations.set(operation.id, operation)
    const store = new OperationsStore(client)

    await store.init()

    expect(store.getSnapshot().status).toBe('ready')
    expect(store.getSnapshot().operations).toHaveLength(1)
    expect(store.getSnapshot().operations[0]?.id).toBe(operation.id)
  })

  it('fails loudly on a protocol mismatch', async () => {
    const client = new FakeClient()
    client.handshakeResult = { protocol: 99, core: 'future-core', capabilities: [] }
    const store = new OperationsStore(client)

    await store.init()

    const snapshot = store.getSnapshot()
    expect(snapshot.status).toBe('failed')
    expect(snapshot.protocolError).toContain('protocol mismatch')
    expect(snapshot.protocolError).toContain('core=99')
  })
})

describe('OperationsStore.applyEvent', () => {
  it('applies in-order events to the matching operation', async () => {
    const client = new FakeClient()
    const operation = makeOperation({ state: 'prepared', last_event_seq: 2 })
    client.operations.set(operation.id, operation)
    client.traces.set(operation.id, [makeEntry(1, 'plan_prepared'), makeEntry(2, 'request_claimed')])
    const store = new OperationsStore(client)
    await store.init()

    client.setState(operation.id, 'running')
    client.appendEntry(operation.id, makeEntry(3))
    store.applyEvent({ operation_id: operation.id, seq: 3, state: 'running' })
    await settle()

    expect(store.getSnapshot().operations[0]?.state).toBe('running')
    expect(store.getSnapshot().rebuilds).toBe(1)
    expect(client.calls.getOperation).toContain(operation.id)
  })

  it('ignores duplicate and stale sequences', async () => {
    const client = new FakeClient()
    const operation = makeOperation({ state: 'running', last_event_seq: 2 })
    client.operations.set(operation.id, operation)
    client.traces.set(operation.id, [makeEntry(1), makeEntry(2)])
    const store = new OperationsStore(client)
    await store.init()

    store.applyEvent({ operation_id: operation.id, seq: 2, state: 'running' })
    store.applyEvent({ operation_id: operation.id, seq: 1, state: 'prepared' })

    expect(store.getSnapshot().operations[0]?.state).toBe('running')
    expect(store.getSnapshot().rebuilds).toBe(0)
  })

  it('rebuilds from authoritative queries on a sequence gap', async () => {
    const client = new FakeClient()
    const operation = makeOperation({ state: 'running', last_event_seq: 2 })
    client.operations.set(operation.id, operation)
    client.traces.set(operation.id, [makeEntry(1), makeEntry(2), makeEntry(5, 'state_changed')])
    const store = new OperationsStore(client)
    await store.init()
    store.applyEvent({ operation_id: operation.id, seq: 2, state: 'running' })

    // Gap: last seen 2, incoming 5. The authoritative record already says
    // succeeded; the rebuild must take the server truth, not the event.
    client.setState(operation.id, 'succeeded')
    client.operations.set(operation.id, { ...client.operations.get(operation.id)!, last_event_seq: 5 })
    store.applyEvent({ operation_id: operation.id, seq: 5, state: 'succeeded' })
    await settle()

    const snapshot = store.getSnapshot()
    expect(snapshot.rebuilds).toBe(1)
    expect(client.calls.getOperation).toContain(operation.id)
    expect(snapshot.operations[0]?.state).toBe('succeeded')
    // The rebuild also refetched the authoritative trace.
    expect(client.calls.getTracePage).toContain(operation.id)
    // The cursor advanced to the journal tail so subsequent events flow.
    expect(snapshot.traces[operation.id]?.entries).toHaveLength(3)
  })

  it('rebuilds when an event references an unknown operation', async () => {
    const client = new FakeClient()
    const stranger = makeOperation({ id: 500, state: 'running' })
    client.traces.set(stranger.id, [makeEntry(1)])
    const store = new OperationsStore(client)
    await store.init()
    // The operation appeared outside the initial list (e.g. another window).
    client.operations.set(stranger.id, stranger)

    store.applyEvent({ operation_id: stranger.id, seq: 1, state: 'running' })
    await settle()

    expect(store.getSnapshot().rebuilds).toBe(1)
    expect(store.getSnapshot().operations.some((operation) => operation.id === stranger.id)).toBe(true)
  })

  it('uses the durable record tail even when reconstruction returns only the first trace page', async () => {
    const client = new FakeClient()
    const operation = makeOperation({ state: 'running', last_event_seq: 60 })
    client.operations.set(operation.id, operation)
    client.traces.set(operation.id, Array.from({ length: 60 }, (_, index) => makeEntry(index + 1)))
    const store = new OperationsStore(client)
    await store.init()

    client.setState(operation.id, 'succeeded')
    client.appendEntry(operation.id, makeEntry(61))
    store.applyEvent({ operation_id: operation.id, seq: 61, state: 'succeeded' })
    await settle()

    expect(store.getSnapshot().operations[0]?.state).toBe('succeeded')
    expect(store.getSnapshot().traces[operation.id]?.entries).toHaveLength(50)
    const rebuildCount = store.getSnapshot().rebuilds
    store.applyEvent({ operation_id: operation.id, seq: 60, state: 'running' })
    await settle()
    expect(store.getSnapshot().rebuilds).toBe(rebuildCount)
  })

  it('does not let an older asynchronous rebuild overwrite a newer snapshot', async () => {
    const client = new FakeClient()
    const initial = makeOperation({ state: 'running', last_event_seq: 1 })
    const older = { ...initial, state: 'running' as const, last_event_seq: 2 }
    const newer = { ...initial, state: 'succeeded' as const, last_event_seq: 3 }
    client.operations.set(initial.id, initial)
    client.traces.set(initial.id, [makeEntry(1)])
    const store = new OperationsStore(client)
    await store.init()

    let resolveOlder!: (operation: typeof older) => void
    let resolveNewer!: (operation: typeof newer) => void
    client.getOperation = vi
      .fn()
      .mockReturnValueOnce(new Promise((resolve) => { resolveOlder = resolve }))
      .mockReturnValueOnce(new Promise((resolve) => { resolveNewer = resolve }))

    const olderRebuild = store.rebuild(initial.id)
    const newerRebuild = store.rebuild(initial.id)
    resolveNewer(newer)
    await newerRebuild
    resolveOlder(older)
    await olderRebuild

    expect(store.getSnapshot().operations[0]?.state).toBe('succeeded')
    expect(store.getSnapshot().operations[0]?.last_event_seq).toBe(3)
  })
})

describe('OperationsStore actions', () => {
  it('captures start failures as a persistent visible error', async () => {
    const client = new FakeClient()
    client.startError = { code: 'invalid_address', message: 'address must be 0x…', detail: null, sources: [] }
    const store = new OperationsStore(client)
    await store.init()

    await store.start({
      request_id: 'r1',
      adapter: { kind: 'fake', scenario: { kind: 'success', delay_ms: 0, value_hex: '0x1', chain_id: '0x1' } },
      method: { kind: 'balance', address: 'nope' },
      expected_network: null,
      source_operation_id: null,
    })

    const snapshot = store.getSnapshot()
    expect(snapshot.actionError).toContain('invalid_address')
    expect(snapshot.actionError).toContain('address must be 0x…')
    expect(snapshot.busy).toBe(false)
    store.dismissActionError()
    expect(store.getSnapshot().actionError).toBeNull()
  })

  it('refreshes list and selected trace on resyncAll (channel lag)', async () => {
    const client = new FakeClient()
    const operation = makeOperation({ state: 'running' })
    client.operations.set(operation.id, operation)
    client.traces.set(operation.id, [makeEntry(1)])
    const store = new OperationsStore(client)
    await store.init()
    await store.select(operation.id)
    client.setState(operation.id, 'succeeded')
    client.appendEntry(operation.id, makeEntry(2, 'state_changed'))

    await store.resyncAll()

    const snapshot = store.getSnapshot()
    expect(snapshot.rebuilds).toBeGreaterThan(0)
    expect(snapshot.operations[0]?.state).toBe('succeeded')
    expect(snapshot.traces[operation.id]?.entries).toHaveLength(2)
  })

  it('cancel replaces the operation with the returned record', async () => {
    const client = new FakeClient()
    const operation = makeOperation({ state: 'running' })
    client.operations.set(operation.id, operation)
    const store = new OperationsStore(client)
    await store.init()

    await store.cancel(operation.id)

    expect(store.getSnapshot().operations[0]?.state).toBe('cancelled')
  })

  it('never writes browser storage', async () => {
    const client = new FakeClient()
    const operation = makeOperation()
    client.operations.set(operation.id, operation)
    const store = new OperationsStore(client)
    await store.init()
    await store.select(operation.id)

    // No authoritative state may live in browser storage (code-constraints §6).
    expect(globalThis.localStorage).toBeUndefined()
  })
})
