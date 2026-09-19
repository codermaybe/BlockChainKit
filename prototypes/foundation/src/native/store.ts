// The Interaction Layer's projection of Native Core state. This store owns
// drafts-free presentation state only: it never persists anything (no
// browser storage), never decides lifecycle transitions, and rebuilds from
// authoritative queries whenever the event stream shows a gap.

import type { WorkbenchClient } from './client'
import { PROTOCOL_VERSION } from './client'
import type {
  CancelResult,
  EngineEvent,
  Operation,
  StartRequest,
  TraceEntry,
  TracePage,
} from './types'
import { describeError as describe } from './types'

export interface TraceState {
  entries: TraceEntry[]
  nextAfter: number | null
  loading: boolean
}

export interface StoreSnapshot {
  status: 'connecting' | 'ready' | 'failed'
  protocolError: string | null
  operations: Operation[]
  selectedId: number | null
  traces: Record<number, TraceState>
  /** How many gap-triggered rebuilds happened; visible in the UI so event
   *  loss is observable rather than silent. */
  rebuilds: number
  /** Persistent, visible error from the last failed action (never a toast). */
  actionError: string | null
  busy: boolean
}

const initialSnapshot: StoreSnapshot = {
  status: 'connecting',
  protocolError: null,
  operations: [],
  selectedId: null,
  traces: {},
  rebuilds: 0,
  actionError: null,
  busy: false,
}

export const TRACE_PAGE_SIZE = 50

export class OperationsStore {
  private listeners = new Set<() => void>()
  private snapshot: StoreSnapshot = initialSnapshot
  private lastSeq = new Map<number, number>()
  private rebuildGeneration = new Map<number, number>()
  private traceGeneration = new Map<number, number>()
  private rebuildInFlight = new Set<number>()
  private rebuildRequested = new Set<number>()

  constructor(private readonly client: WorkbenchClient) {}

  subscribe = (listener: () => void): (() => void) => {
    this.listeners.add(listener)
    return () => {
      this.listeners.delete(listener)
    }
  }

  getSnapshot = (): StoreSnapshot => this.snapshot

  private set(patch: Partial<StoreSnapshot>): void {
    this.snapshot = { ...this.snapshot, ...patch }
    for (const listener of this.listeners) {
      listener()
    }
  }

  /** Handshake + initial hydrate from the authoritative list query. */
  async init(): Promise<void> {
    try {
      const handshake = await this.client.handshake()
      if (handshake.protocol !== PROTOCOL_VERSION) {
        this.set({
          status: 'failed',
          protocolError: `protocol mismatch: core=${handshake.protocol}, ui=${PROTOCOL_VERSION}`,
        })
        return
      }
      const operations = await this.client.listOperations(null, TRACE_PAGE_SIZE)
      this.lastSeq.clear()
      for (const operation of operations) {
        this.lastSeq.set(operation.id, operation.last_event_seq)
      }
      this.set({ status: 'ready', protocolError: null, operations })
    } catch (error) {
      this.set({ status: 'failed', protocolError: describe(error) })
    }
  }

  /** Apply one bounded event. Duplicate/stale sequences are ignored; a gap
   *  or an unknown operation triggers an authoritative rebuild. */
  applyEvent = (event: EngineEvent): void => {
    const last = this.lastSeq.get(event.operation_id)
    if (last !== undefined && event.seq <= last) {
      return
    }
    const known = this.snapshot.operations.some((operation) => operation.id === event.operation_id)
    if (!known || last === undefined || event.seq > last) {
      this.scheduleRebuild(event.operation_id)
      return
    }
  }

  private scheduleRebuild(operationId: number): void {
    if (this.rebuildInFlight.has(operationId)) {
      this.rebuildRequested.add(operationId)
      return
    }
    this.rebuildInFlight.add(operationId)
    void (async () => {
      do {
        this.rebuildRequested.delete(operationId)
        await this.rebuild(operationId)
      } while (this.rebuildRequested.has(operationId))
    })().finally(() => {
      this.rebuildInFlight.delete(operationId)
    })
  }

  /** Rebuild one operation from the authoritative snapshot + trace query. */
  async rebuild(operationId: number): Promise<void> {
    const generation = (this.rebuildGeneration.get(operationId) ?? 0) + 1
    this.rebuildGeneration.set(operationId, generation)
    const traceGeneration = (this.traceGeneration.get(operationId) ?? 0) + 1
    this.traceGeneration.set(operationId, traceGeneration)
    try {
      const [record, page] = await Promise.all([
        this.client.getOperation(operationId),
        this.client.getTracePage(operationId, null, TRACE_PAGE_SIZE),
      ])
      if (!record) {
        return
      }
      if (
        this.rebuildGeneration.get(operationId) !== generation
        || this.traceGeneration.get(operationId) !== traceGeneration
      ) {
        return
      }
      const trace = page ? page.entries : []
      this.lastSeq.set(operationId, record.last_event_seq)
      const exists = this.snapshot.operations.some((operation) => operation.id === operationId)
      const operations = exists
        ? this.snapshot.operations.map((operation) => (operation.id === operationId ? record : operation))
        : [record, ...this.snapshot.operations]
      this.set({
        operations,
        rebuilds: this.snapshot.rebuilds + 1,
        traces: {
          ...this.snapshot.traces,
          [operationId]: { entries: trace, nextAfter: page?.next_after ?? null, loading: false },
        },
      })
    } catch (error) {
      this.set({ actionError: describe(error) })
    }
  }

  /** Full refresh after reported event-channel lag or a manual reload. */
  async resyncAll(): Promise<void> {
    try {
      const operations = await this.client.listOperations(null, TRACE_PAGE_SIZE)
      this.lastSeq.clear()
      for (const operation of operations) {
        this.lastSeq.set(operation.id, operation.last_event_seq)
      }
      const merged = new Map(this.snapshot.operations.map((operation) => [operation.id, operation]))
      for (const operation of operations) {
        const current = merged.get(operation.id)
        if (!current || operation.last_event_seq >= current.last_event_seq) {
          merged.set(operation.id, operation)
        }
      }
      this.lastSeq.clear()
      for (const operation of merged.values()) {
        this.lastSeq.set(operation.id, operation.last_event_seq)
      }
      this.set({
        operations: [...merged.values()].sort((left, right) => right.id - left.id),
        rebuilds: this.snapshot.rebuilds + 1,
      })
      const selected = this.snapshot.selectedId
      if (selected !== null) {
        await this.rebuild(selected)
      }
    } catch (error) {
      this.set({ actionError: describe(error) })
    }
  }

  async start(request: StartRequest, credential: string | null = null): Promise<void> {
    if (this.snapshot.busy) {
      return
    }
    this.set({ busy: true, actionError: null })
    let importedCredentialRef: string | null = null
    try {
      if (request.adapter.kind === 'json_rpc' && credential !== null) {
        const credentialRef = await this.client.importConnectionCredential(credential)
        importedCredentialRef = credentialRef
        request = {
          ...request,
          adapter: { ...request.adapter, credential_ref: credentialRef },
        }
      }
      const operation = await this.client.startAccountInspection(request)
      const exists = this.snapshot.operations.some((existing) => existing.id === operation.id)
      const operations = exists ? this.snapshot.operations : [operation, ...this.snapshot.operations]
      this.lastSeq.set(operation.id, operation.last_event_seq)
      this.set({ operations, selectedId: operation.id })
      await this.loadTrace(operation.id, null)
    } catch (error) {
      this.set({ actionError: describe(error) })
    } finally {
      if (importedCredentialRef !== null) {
        try {
          await this.client.revokeConnectionCredential(importedCredentialRef)
        } catch (error) {
          this.set({ actionError: describe(error) })
        }
      }
      this.set({ busy: false })
    }
  }

  async cancel(operationId: number): Promise<void> {
    if (this.snapshot.busy) {
      return
    }
    this.set({ busy: true, actionError: null })
    try {
      const result: CancelResult = await this.client.cancelOperation(operationId)
      this.lastSeq.set(operationId, result.operation.last_event_seq)
      this.set({
        operations: this.snapshot.operations.map((operation) =>
          operation.id === operationId ? result.operation : operation,
        ),
      })
    } catch (error) {
      this.set({ actionError: describe(error) })
    } finally {
      this.set({ busy: false })
    }
  }

  async select(operationId: number): Promise<void> {
    this.set({ selectedId: operationId })
    if (!this.snapshot.traces[operationId]) {
      await this.loadTrace(operationId, null)
    }
  }

  async loadMore(operationId: number): Promise<void> {
    const trace = this.snapshot.traces[operationId]
    if (!trace || trace.nextAfter === null || trace.loading) {
      return
    }
    await this.loadTrace(operationId, trace.nextAfter)
  }

  private async loadTrace(operationId: number, afterSeq: number | null): Promise<void> {
    const generation = (this.traceGeneration.get(operationId) ?? 0) + 1
    this.traceGeneration.set(operationId, generation)
    const current = this.snapshot.traces[operationId]
    if (afterSeq === null) {
      this.set({ traces: { ...this.snapshot.traces, [operationId]: { entries: [], nextAfter: null, loading: true } } })
    } else if (current) {
      this.set({ traces: { ...this.snapshot.traces, [operationId]: { ...current, loading: true } } })
    }
    try {
      const page: TracePage | null = await this.client.getTracePage(operationId, afterSeq, TRACE_PAGE_SIZE)
      if (this.traceGeneration.get(operationId) !== generation) {
        return
      }
      if (!page) {
        this.set({ traces: { ...this.snapshot.traces, [operationId]: { entries: current?.entries ?? [], nextAfter: null, loading: false } } })
        return
      }
      const entries = afterSeq === null ? page.entries : [...(current?.entries ?? []), ...page.entries]
      const lastEntry = page.entries.at(-1)
      if (lastEntry && (!this.lastSeq.has(operationId) || lastEntry.seq > (this.lastSeq.get(operationId) ?? 0))) {
        this.lastSeq.set(operationId, lastEntry.seq)
      }
      this.set({
        traces: {
          ...this.snapshot.traces,
          [operationId]: { entries, nextAfter: page.next_after, loading: false },
        },
      })
    } catch (error) {
      this.set({ actionError: describe(error), traces: { ...this.snapshot.traces, [operationId]: { entries: current?.entries ?? [], nextAfter: current?.nextAfter ?? null, loading: false } } })
    }
  }

  dismissActionError(): void {
    this.set({ actionError: null })
  }

  reportConnectionFailure(error: unknown): void {
    this.set({ status: 'failed', protocolError: describe(error) })
  }
}
