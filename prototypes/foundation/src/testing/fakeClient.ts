import type { WorkbenchClient } from '../native/client'
import type {
  CancelResult,
  Handshake,
  Operation,
  OperationState,
  StartRequest,
  TraceEntry,
  TracePage,
} from '../native/types'

let nextId = 1

export function makeOperation(overrides: Partial<Operation> = {}): Operation {
  const id = nextId
  nextId += 1
  return {
    id,
    request_id: `req-${id}`,
    plan_digest: 'a'.repeat(64),
    plan_snapshot: {
      adapter_kind: 'fake',
      endpoint: 'fake://success',
      method: 'chain_id',
      expected_network: null,
    },
    state: 'succeeded',
    effect_class: 'read',
    adapter_kind: 'fake',
    observed_chain_id: '0x1',
    result: { kind: 'chain_id', value: '0x1', raw_size: 37, artifact: null },
    error: null,
    source_operation_id: null,
    last_event_seq: 4,
    created_at_ms: 1_000 + id,
    updated_at_ms: 2_000 + id,
    ...overrides,
  }
}

export function makeEntry(seq: number, kind = 'state_changed'): TraceEntry {
  return { seq, at_ms: seq * 100, kind, detail: { note: `entry ${seq}` } }
}

/** Deterministic in-memory client implementing the same interface the real
 *  Tauri client exposes; records calls so tests can assert rebuilds. */
export class FakeClient implements WorkbenchClient {
  operations = new Map<number, Operation>()
  traces = new Map<number, TraceEntry[]>()
  handshakeResult: Handshake = { protocol: 1, core: 'fake-core', capabilities: ['account-inspection'] }
  startError: unknown = null
  calls = {
    importConnectionCredential: 0,
    revokeConnectionCredential: 0,
    getOperation: [] as number[],
    getTracePage: [] as number[],
    listOperations: 0,
    start: 0,
  }

  async handshake(): Promise<Handshake> {
    return this.handshakeResult
  }

  async importConnectionCredential(_credential: string): Promise<string> {
    this.calls.importConnectionCredential += 1
    return `credential-ref-${this.calls.importConnectionCredential}`
  }

  async revokeConnectionCredential(_credentialRef: string): Promise<void> {
    this.calls.revokeConnectionCredential += 1
  }

  async startAccountInspection(request: StartRequest): Promise<Operation> {
    this.calls.start += 1
    if (this.startError !== null) {
      throw this.startError
    }
    const operation = makeOperation({ state: 'prepared', request_id: request.request_id })
    this.operations.set(operation.id, operation)
    this.traces.set(
      operation.id,
      [makeEntry(1, 'plan_prepared'), makeEntry(2, 'request_claimed')],
    )
    return operation
  }

  async cancelOperation(operationId: number): Promise<CancelResult> {
    const operation = this.operations.get(operationId)
    if (!operation) {
      throw new Error(`unknown operation ${operationId}`)
    }
    const updated: Operation = { ...operation, state: 'cancelled' }
    this.operations.set(operationId, updated)
    return { operation: updated, applied: true, already_requested: false, already_terminal: false }
  }

  async getOperation(operationId: number): Promise<Operation | null> {
    this.calls.getOperation.push(operationId)
    return this.operations.get(operationId) ?? null
  }

  async listOperations(_afterId: number | null, _limit: number): Promise<Operation[]> {
    this.calls.listOperations += 1
    return [...this.operations.values()].sort((a, b) => b.id - a.id)
  }

  async getTracePage(
    operationId: number,
    afterSeq: number | null,
    limit: number,
  ): Promise<TracePage | null> {
    this.calls.getTracePage.push(operationId)
    const entries = this.traces.get(operationId)
    if (!entries) {
      return null
    }
    const filtered = afterSeq === null ? entries : entries.filter((entry) => entry.seq > afterSeq)
    const pageEntries = filtered.slice(0, limit)
    const nextAfter = filtered.length > limit ? pageEntries.at(-1)?.seq ?? null : null
    return { operation_id: operationId, entries: pageEntries, next_after: nextAfter }
  }

  setState(operationId: number, state: OperationState): void {
    const operation = this.operations.get(operationId)
    if (operation) {
      this.operations.set(operationId, { ...operation, state })
    }
  }

  appendEntry(operationId: number, entry: TraceEntry): void {
    const entries = this.traces.get(operationId) ?? []
    entries.push(entry)
    this.traces.set(operationId, entries)
    const operation = this.operations.get(operationId)
    if (operation) {
      this.operations.set(operationId, { ...operation, last_event_seq: entry.seq })
    }
  }
}
