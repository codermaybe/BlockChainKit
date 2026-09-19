import { readFileSync } from 'node:fs'

import { describe, expect, it } from 'vitest'

import type { OperationState } from './types'

function fixture(name: string): unknown {
  const url = new URL(`../../fixtures/ipc/${name}`, import.meta.url)
  return JSON.parse(readFileSync(url, 'utf-8'))
}

const STATES: ReadonlySet<string> = new Set([
  'prepared',
  'running',
  'cancel_requested',
  'succeeded',
  'failed',
  'cancelled',
  'interrupted',
])

// The fixtures are shared with the Rust side (crates/foundation
// tests/contract_fixtures.rs). These checks pin the wire shape the
// hand-written TypeScript mirrors rely on.
describe('ipc contract fixtures', () => {
  it('handshake.json matches the handshake shape', () => {
    const handshake = fixture('handshake.json') as { protocol: number; core: string; capabilities: string[] }
    expect(handshake.protocol).toBe(1)
    expect(typeof handshake.core).toBe('string')
    expect(Array.isArray(handshake.capabilities)).toBe(true)
    expect(handshake.capabilities).toContain('account-inspection')
    expect(Object.keys(handshake).sort()).toEqual(['capabilities', 'core', 'protocol'])
  })

  it('operation.json matches the operation shape', () => {
    const operation = fixture('operation.json') as Record<string, unknown>
    expect(Object.keys(operation).sort()).toEqual([
      'adapter_kind',
      'created_at_ms',
      'effect_class',
      'error',
      'id',
      'last_event_seq',
      'observed_chain_id',
      'plan_digest',
      'plan_snapshot',
      'request_id',
      'result',
      'source_operation_id',
      'state',
      'updated_at_ms',
    ])
    expect(STATES.has(operation.state as OperationState)).toBe(true)
    const result = operation.result as Record<string, unknown>
    expect(['chain_id', 'balance', 'transaction_count']).toContain(result.kind)
    expect(typeof result.value).toBe('string')
    expect(typeof result.raw_size).toBe('number')
    const snapshot = operation.plan_snapshot as Record<string, unknown>
    expect(['fake', 'json_rpc']).toContain(snapshot.adapter_kind)
  })

  it('error.json matches the structured error shape', () => {
    const error = fixture('error.json') as Record<string, unknown>
    expect(typeof error.code).toBe('string')
    expect(typeof error.message).toBe('string')
    expect(Array.isArray(error.sources)).toBe(true)
    for (const source of error.sources as Array<Record<string, unknown>>) {
      expect(typeof source.origin).toBe('string')
      expect(typeof source.text).toBe('string')
    }
  })

  it('trace-page.json matches the paged trace shape', () => {
    const page = fixture('trace-page.json') as Record<string, unknown>
    expect(typeof page.operation_id).toBe('number')
    const entries = page.entries as Array<Record<string, unknown>>
    expect(entries.length).toBeGreaterThan(0)
    let previous = 0
    for (const entry of entries) {
      expect(typeof entry.seq).toBe('number')
      expect(entry.seq).toBeGreaterThan(previous)
      previous = entry.seq as number
      expect(typeof entry.kind).toBe('string')
      expect(typeof entry.at_ms).toBe('number')
      expect(typeof entry.detail).toBe('object')
    }
    expect(page.next_after === null || typeof page.next_after === 'number').toBe(true)
  })

  it('event.json matches the bounded event shape', () => {
    const event = fixture('event.json') as Record<string, unknown>
    expect(Object.keys(event).sort()).toEqual(['operation_id', 'seq', 'state'])
    expect(STATES.has(event.state as OperationState)).toBe(true)
    expect(typeof event.seq).toBe('number')
  })
})
