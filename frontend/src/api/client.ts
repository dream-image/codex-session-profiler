import type { CatalogSnapshot } from '../model/catalog'

export class CatalogClient {
  private mutationToken: string | null = null

  async getCatalog(): Promise<CatalogSnapshot> {
    const response = await fetch('/api/v1/catalog')
    if (!response.ok) {
      throw new Error('catalog_load_failed')
    }

    const snapshot = (await response.json()) as CatalogSnapshot
    this.mutationToken = snapshot.mutationToken
    return snapshot
  }

  async deleteSession(recordId: string): Promise<void> {
    if (this.mutationToken === null) {
      throw new Error('catalog_token_missing')
    }

    const response = await fetch(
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
