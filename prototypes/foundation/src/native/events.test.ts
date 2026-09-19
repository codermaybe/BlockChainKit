import { beforeEach, describe, expect, it, vi } from 'vitest'

const { listenMock } = vi.hoisted(() => ({ listenMock: vi.fn() }))

vi.mock('@tauri-apps/api/event', () => ({ listen: listenMock }))

import { bindEngineEvents } from './events'

describe('bindEngineEvents', () => {
  beforeEach(() => {
    listenMock.mockReset()
  })

  it('releases the first subscription when the second subscription fails', async () => {
    const unlistenOperation = vi.fn()
    listenMock
      .mockResolvedValueOnce(unlistenOperation)
      .mockRejectedValueOnce(new Error('resync subscription failed'))

    await expect(bindEngineEvents(vi.fn(), vi.fn())).rejects.toThrow(
      'resync subscription failed',
    )
    expect(unlistenOperation).toHaveBeenCalledOnce()
  })

  it('returns one cleanup that releases both subscriptions', async () => {
    const unlistenOperation = vi.fn()
    const unlistenResync = vi.fn()
    listenMock
      .mockResolvedValueOnce(unlistenOperation)
      .mockResolvedValueOnce(unlistenResync)

    const cleanup = await bindEngineEvents(vi.fn(), vi.fn())
    cleanup()

    expect(unlistenOperation).toHaveBeenCalledOnce()
    expect(unlistenResync).toHaveBeenCalledOnce()
  })
})
