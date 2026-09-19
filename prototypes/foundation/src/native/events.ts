// Event subscription, also part of the single Tauri seam.

import { listen, type UnlistenFn } from '@tauri-apps/api/event'

import type { EngineEvent } from './types'

/**
 * Subscribe to bounded engine notifications. Events carry the durable
 * sequence; the store detects gaps and rebuilds from authoritative queries.
 * `onResync` fires when the Rust side reports channel lag.
 */
export async function bindEngineEvents(
  onEvent: (event: EngineEvent) => void,
  onResync: () => void,
): Promise<UnlistenFn> {
  const operationListener = await listen<EngineEvent>('engine://operation', (event) => {
    onEvent(event.payload)
  })
  let resyncListener: UnlistenFn
  try {
    resyncListener = await listen('engine://resync', () => {
      onResync()
    })
  } catch (error) {
    operationListener()
    throw error
  }
  return () => {
    operationListener()
    resyncListener()
  }
}
