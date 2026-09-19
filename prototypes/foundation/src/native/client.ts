// The ONLY module in the Interaction Layer that may import Tauri APIs
// (code-constraints §2). Everything else consumes the typed client below.

import { invoke } from '@tauri-apps/api/core'

import type {
  CancelResult,
  Handshake,
  Operation,
  StartRequest,
  TracePage,
} from './types'

export const PROTOCOL_VERSION = 1

/** Typed command surface consumed by the store; fakes implement the same
 *  interface in tests, and no other module talks to Tauri directly. */
export interface WorkbenchClient {
  handshake(): Promise<Handshake>
  importConnectionCredential(credential: string): Promise<string>
  revokeConnectionCredential(credentialRef: string): Promise<void>
  startAccountInspection(request: StartRequest): Promise<Operation>
  cancelOperation(operationId: number): Promise<CancelResult>
  getOperation(operationId: number): Promise<Operation | null>
  listOperations(afterId: number | null, limit: number): Promise<Operation[]>
  getTracePage(operationId: number, afterSeq: number | null, limit: number): Promise<TracePage | null>
}

export const tauriClient: WorkbenchClient = {
  handshake() {
    return invoke<Handshake>('handshake')
  },
  importConnectionCredential(credential) {
    return invoke<string>('import_connection_credential', { credential })
  },
  revokeConnectionCredential(credentialRef) {
    return invoke<void>('revoke_connection_credential', { credentialRef })
  },
  startAccountInspection(request) {
    return invoke<Operation>('start_account_inspection', { request })
  },
  cancelOperation(operationId) {
    return invoke<CancelResult>('cancel_operation', { operationId })
  },
  getOperation(operationId) {
    return invoke<Operation | null>('get_operation', { operationId })
  },
  listOperations(afterId, limit) {
    return invoke<Operation[]>('list_operations', { afterId, limit })
  },
  getTracePage(operationId, afterSeq, limit) {
    return invoke<TracePage | null>('get_trace_page', { operationId, afterSeq, limit })
  },
}
