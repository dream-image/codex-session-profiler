import type { AnalysisSnapshot, CatalogSnapshot, OtlpStatus } from '../model/catalog'

export type ClearSessionsInput = {
  readonly confirmation: string
  readonly expectedRevision: number
  readonly expectedCount: number
}

type ClearSessionsConflictResponse = {
  readonly currentRevision: number
  readonly currentCount: number
}

export class ManagementConflict extends Error {
  readonly currentSnapshot: CatalogSnapshot
  readonly currentRevision: number
  readonly currentCount: number

  constructor(
    currentSnapshot: CatalogSnapshot,
    conflict: ClearSessionsConflictResponse,
  ) {
    super('management_conflict')
    this.name = 'ManagementConflict'
    this.currentSnapshot = currentSnapshot
    this.currentRevision = conflict.currentRevision
    this.currentCount = conflict.currentCount
  }
}

export class CatalogClient {
  private mutationToken: string | null = null
  private catalogIdentity: string | null = null
  private readonly request: typeof fetch

  constructor(request: typeof fetch = fetch) {
    this.request = request.bind(globalThis)
  }

  async getCatalog(signal?: AbortSignal): Promise<CatalogSnapshot> {
    const response = await this.request('/api/v1/catalog', { signal })
    if (!response.ok) {
      throw new Error('catalog_load_failed')
    }

    const snapshot = (await response.json()) as CatalogSnapshot
    const identity = `${snapshot.serverInstanceId}:${snapshot.revision}`
    if (identity !== this.catalogIdentity) {
      this.catalogIdentity = identity
      this.mutationToken = snapshot.mutationToken
    }
    return snapshot
  }

  async getOtlp(signal?: AbortSignal): Promise<OtlpStatus> {
    const response = await this.request('/api/v1/otlp', { signal })
    if (!response.ok) throw new Error('otlp_status_failed')
    return (await response.json()) as OtlpStatus
  }

  async setOtlp(enabled: boolean): Promise<OtlpStatus> {
    const response = await this.request('/api/v1/otlp', {
      method: 'POST',
      headers: this.mutationHeaders(),
      body: JSON.stringify({ enabled }),
    })
    if (!response.ok) throw new Error('otlp_toggle_failed')
    return (await response.json()) as OtlpStatus
  }

  async getAnalysis(recordId: string, signal?: AbortSignal): Promise<AnalysisSnapshot> {
    const response = await this.request(
      `/api/v1/sessions/${encodeURIComponent(recordId)}/analysis`,
      { signal },
    )
    if (!response.ok) throw new Error('analysis_load_failed')
    return (await response.json()) as AnalysisSnapshot
  }

  async deleteSession(recordId: string): Promise<void> {
    const response = await this.request(
      `/api/v1/sessions/${encodeURIComponent(recordId)}`,
      {
        method: 'DELETE',
        headers: this.mutationHeaders(),
        body: '{}',
      },
    )
    if (!response.ok) {
      throw new Error('session_delete_failed')
    }
  }

  async clearSessions(input: ClearSessionsInput): Promise<void> {
    const response = await this.request('/api/v1/sessions/clear', {
      method: 'POST',
      headers: this.mutationHeaders(),
      body: JSON.stringify({
        confirmation: input.confirmation,
        expectedRevision: input.expectedRevision,
        expectedCount: input.expectedCount,
      }),
    })
    if (response.status === 409) {
      const conflict = (await response.json()) as ClearSessionsConflictResponse
      const currentSnapshot = await this.getCatalog()
      throw new ManagementConflict(currentSnapshot, conflict)
    }
    if (!response.ok) {
      throw new Error('session_clear_failed')
    }
    await response.json()
  }

  async restoreIgnored(ignoredId: string): Promise<void> {
    const response = await this.request(
      `/api/v1/ignored/${encodeURIComponent(ignoredId)}/restore`,
      {
        method: 'POST',
        headers: this.mutationHeaders(),
        body: '{}',
      },
    )
    if (!response.ok) {
      throw new Error('ignored_restore_failed')
    }
    await response.json()
  }

  private mutationHeaders(): Record<string, string> {
    if (this.mutationToken === null) {
      throw new Error('catalog_token_missing')
    }
    return {
      'Content-Type': 'application/json',
      'X-Codex-Profiler-Token': this.mutationToken,
    }
  }
}
