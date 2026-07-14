import type { CatalogSnapshot, ScanState } from '../model/catalog'

const POLL_INTERVAL_MS = 500

export type CatalogPollState = {
  readonly snapshot: CatalogSnapshot | null
  readonly loading: boolean
  readonly error: string | null
}

export type CatalogPollScheduler = {
  schedule(callback: () => void, delayMs: number): unknown
  cancel(handle: unknown): void
}

type CatalogFetch = (signal: AbortSignal) => Promise<CatalogSnapshot>
type CatalogPollListener = (state: CatalogPollState) => void

const defaultScheduler: CatalogPollScheduler = {
  schedule: (callback, delayMs) => setTimeout(callback, delayMs),
  cancel: (handle) => clearTimeout(handle as ReturnType<typeof setTimeout>),
}

export function isTerminalScanState(scan: ScanState): boolean {
  switch (scan.state) {
    case 'resolving':
    case 'enumerating':
    case 'scanning':
      return false
    case 'complete':
    case 'missing_directory':
    case 'no_sessions':
    case 'permission_denied':
    case 'incompatible_format':
      return true
  }
}

function shouldContinuePolling(snapshot: CatalogSnapshot): boolean {
  return (
    !isTerminalScanState(snapshot.scan) ||
    snapshot.rollout.status !== 'completed'
  )
}

export class CatalogPollController {
  private readonly listeners = new Set<CatalogPollListener>()
  private readonly fetchCatalog: CatalogFetch
  private readonly scheduler: CatalogPollScheduler
  private state: CatalogPollState = Object.freeze({
    snapshot: null,
    loading: true,
    error: null,
  })
  private running = false
  private timer: unknown = null
  private abortController: AbortController | null = null
  private request: Promise<void> | null = null

  constructor(
    fetchCatalog: CatalogFetch,
    scheduler: CatalogPollScheduler = defaultScheduler,
  ) {
    this.fetchCatalog = fetchCatalog
    this.scheduler = scheduler
  }

  getState(): CatalogPollState {
    return this.state
  }

  subscribe(listener: CatalogPollListener): () => void {
    this.listeners.add(listener)
    listener(this.state)
    return () => this.listeners.delete(listener)
  }

  start(): void {
    if (this.running) return
    this.running = true
    const pending = this.request
    if (pending !== null) {
      void pending.then(() => {
        if (this.running) void this.requestSnapshot()
      })
      return
    }
    void this.requestSnapshot()
  }

  stop(): void {
    this.running = false
    this.cancelTimer()
    this.abortController?.abort()
    this.abortController = null
  }

  async refresh(): Promise<void> {
    if (!this.running) return
    this.cancelTimer()
    const pending = this.request
    if (pending !== null) await pending
    if (!this.running) return
    this.cancelTimer()
    await this.requestSnapshot()
  }

  private requestSnapshot(): Promise<void> {
    if (this.request !== null) return this.request
    this.cancelTimer()
    const abortController = new AbortController()
    this.abortController = abortController
    const request = this.performRequest(abortController)
    this.request = request
    return request
  }

  private async performRequest(abortController: AbortController): Promise<void> {
    try {
      const snapshot = await this.fetchCatalog(abortController.signal)
      if (!this.running || abortController.signal.aborted) return

      const previous = this.state.snapshot
      const unchanged =
        previous !== null &&
        previous.serverInstanceId === snapshot.serverInstanceId &&
        previous.revision === snapshot.revision
      if (!unchanged || this.state.loading || this.state.error !== null) {
        this.publish({
          snapshot: unchanged ? previous : snapshot,
          loading: false,
          error: null,
        })
      }
    } catch {
      if (this.running && !abortController.signal.aborted) {
        this.publish({
          snapshot: this.state.snapshot,
          loading: false,
          error: '刷新失败，已保留上次已提交数据；正在自动重试。',
        })
      }
    } finally {
      if (this.abortController === abortController) {
        this.abortController = null
      }
      this.request = null
      const snapshot = this.state.snapshot
      if (
        this.running &&
        (snapshot === null ||
          this.state.error !== null ||
          shouldContinuePolling(snapshot))
      ) {
        this.timer = this.scheduler.schedule(() => {
          this.timer = null
          void this.requestSnapshot()
        }, POLL_INTERVAL_MS)
      }
    }
  }

  private publish(state: CatalogPollState): void {
    this.state = Object.freeze(state)
    for (const listener of this.listeners) listener(this.state)
  }

  private cancelTimer(): void {
    if (this.timer === null) return
    this.scheduler.cancel(this.timer)
    this.timer = null
  }
}
