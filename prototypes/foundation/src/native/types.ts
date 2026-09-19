// Hand-written mirrors of the Rust DTOs (prototype default per
// repository-structure §9). The contract fixtures under fixtures/ipc/ are
// asserted on both sides — a shape change here or in Rust must update them.

export interface Handshake {
  protocol: number
  core: string
  capabilities: string[]
}

export type OperationState =
  | 'prepared'
  | 'running'
  | 'cancel_requested'
  | 'succeeded'
  | 'failed'
  | 'cancelled'
  | 'interrupted'

export interface Artifact {
  id: number
  sha256: string
  size: number
  kind: string
}

export interface ReadResult {
  kind: 'chain_id' | 'balance' | 'transaction_count'
  value: string
  raw_size: number
  artifact: Artifact | null
}

export interface ErrorSource {
  origin: string
  text: string
}

export interface WorkbenchError {
  code: string
  message: string
  detail: unknown
  sources: ErrorSource[]
}

// serde externally-tagged enum: unit variants are plain strings.
export type PlanMethod = string | { balance: string } | { transaction_count: string }

export interface PlanSnapshot {
  adapter_kind: string
  endpoint: string
  method: PlanMethod
  expected_network: string | null
}

export interface Operation {
  id: number
  request_id: string
  plan_digest: string
  plan_snapshot: PlanSnapshot
  state: OperationState
  effect_class: string
  adapter_kind: string
  observed_chain_id: string | null
  result: ReadResult | null
  error: WorkbenchError | null
  source_operation_id: number | null
  last_event_seq: number
  created_at_ms: number
  updated_at_ms: number
}

export interface TraceEntry {
  seq: number
  at_ms: number
  kind: string
  detail: Record<string, unknown>
}

export interface TracePage {
  operation_id: number
  entries: TraceEntry[]
  next_after: number | null
}

export interface EngineEvent {
  operation_id: number
  seq: number
  state: OperationState
}

export interface CancelResult {
  operation: Operation
  applied: boolean
  already_requested: boolean
  already_terminal: boolean
}

export type Scenario =
  | { kind: 'success'; delay_ms: number; value_hex: string; chain_id: string }
  | { kind: 'rpc_error'; delay_ms: number; code: number; message: string; chain_id: string }
  | { kind: 'malformed'; delay_ms: number; body: string; chain_id: string }
  | { kind: 'hang'; chain_id: string }

export type Adapter =
  | { kind: 'fake'; scenario: Scenario }
  | { kind: 'json_rpc'; endpoint: string; credential_ref: string | null }

export type Method =
  | { kind: 'chain_id' }
  | { kind: 'balance'; address: string }
  | { kind: 'transaction_count'; address: string }

export interface StartRequest {
  request_id: string
  adapter: Adapter
  method: Method
  expected_network: string | null
  source_operation_id: number | null
}

export const TERMINAL_STATES: ReadonlySet<OperationState> = new Set([
  'succeeded',
  'failed',
  'cancelled',
  'interrupted',
])

export function methodLabel(method: PlanMethod): string {
  if (typeof method === 'string') {
    return method === 'chain_id' ? 'eth_chainId' : method
  }
  if ('balance' in method) return 'eth_getBalance'
  if ('transaction_count' in method) return 'eth_getTransactionCount'
  return 'unknown method'
}

export function methodAddress(method: PlanMethod): string | null {
  if (typeof method === 'string') return null
  if ('balance' in method) return method.balance
  if ('transaction_count' in method) return method.transaction_count
  return null
}

export function describeError(error: unknown): string {
  if (typeof error === 'object' && error !== null && 'code' in error && 'message' in error) {
    const structured = error as WorkbenchError
    const lines = [`${structured.code}: ${structured.message}`]
    for (const source of structured.sources ?? []) {
      lines.push(`  via ${source.origin}: ${source.text}`)
    }
    return lines.join('\n')
  }
  return String(error)
}
