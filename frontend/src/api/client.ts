import type { CatalogSnapshot } from '../model/catalog'

export class CatalogClient {
  private mutationToken: string | null = null
  private catalogIdentity: string | null = null
  private readonly request: typeof fetch

  constructor(request: typeof fetch = fetch) {
    this.request = request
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

  async deleteSession(recordId: string): Promise<void> {
    if (this.mutationToken === null) {
      throw new Error('catalog_token_missing')
    }

    const response = await this.request(
      `/api/v1/sessions/${encodeURIComponent(recordId)}`,
      {
        method: 'DELETE',
        headers: {
          'Content-Type': 'application/json',
          'X-Codex-Profiler-Token': this.mutationToken,
        },
        body: '{}',
      },
    )
    if (!response.ok) {
      throw new Error('session_delete_failed')
    }
  }
}
