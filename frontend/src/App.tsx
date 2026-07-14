import { useRef, useState } from 'react'

import './App.css'
import { CatalogClient } from './api/client'
import { CatalogEmptyState } from './components/CatalogEmptyState'
import { CatalogStatus } from './components/CatalogStatus'
import { DeleteSessionDialog } from './components/DeleteSessionDialog'
import { SessionList } from './components/SessionList'
import { isTerminalScanState } from './hooks/catalogPolling'
import { useSessionCatalog } from './hooks/useSessionCatalog'
import type { CatalogSnapshot, SessionRecord } from './model/catalog'
import { isEmptyCatalogScanState } from './model/catalogPresentation'

type CatalogViewProps = {
  snapshot: CatalogSnapshot | null
  loading: boolean
  error: string | null
  selectedSession: SessionRecord | null
  deleting: boolean
  onSelectSession: (session: SessionRecord) => void
  onCancelDelete: () => void
  onConfirmDelete: () => Promise<void>
}

export function CatalogView({
  snapshot,
  loading,
  error,
  selectedSession,
  deleting,
  onSelectSession,
  onCancelDelete,
  onConfirmDelete,
}: CatalogViewProps) {
  const hasSessions = snapshot !== null && snapshot.sessions.length > 0
  const showEmptyState =
    snapshot !== null &&
    !hasSessions &&
    isEmptyCatalogScanState(snapshot.scan)
  const showPartialWarning =
    snapshot !== null &&
    (!isTerminalScanState(snapshot.scan) ||
      (hasSessions && snapshot.scan.state !== 'complete'))

  return (
    <main className="app-shell">
      <header className="product-header">
        <div className="brand-mark" aria-hidden="true">
          <span />
          <span />
          <span />
        </div>
        <p>Codex Session Profiler</p>
        <span className="local-badge">本地运行</span>
      </header>

      <section className="hero" aria-labelledby="page-title">
        <div className="hero-copy">
          <p className="eyebrow">Local performance analysis</p>
          <h1 id="page-title">看清每一次 Codex Session 的时间花在哪里</h1>
          <p className="hero-description">
            在本机查看思考、API 请求、工具调用、等待与输出的阶段耗时。
          </p>
        </div>

        <aside className="privacy-card">
          <span className="privacy-icon" aria-hidden="true" />
          <div>
            <strong>数据保留在本机</strong>
            <p>默认不存储提示词与工具输出正文。</p>
          </div>
        </aside>
      </section>

      <section className="catalog-panel" aria-labelledby="catalog-title">
        <div className="catalog-heading">
          <div>
            <p className="eyebrow">Committed catalog</p>
            <h2 id="catalog-title">Session 目录</h2>
          </div>
          {loading ? <span className="loading-badge">正在加载</span> : null}
        </div>

        {error !== null ? <p role="alert" className="catalog-error">{error}</p> : null}
        {snapshot !== null ? <CatalogStatus snapshot={snapshot} /> : null}
        {showPartialWarning ? (
          <p className="catalog-warning" role="status">
            {hasSessions
              ? '扫描结果仍在更新，以下是已提交的 Session。'
              : '正在扫描，Session 会在提交后逐步显示。'}
          </p>
        ) : null}
        {hasSessions && snapshot !== null ? (
          <SessionList
            sessions={snapshot.sessions}
            onDelete={onSelectSession}
          />
        ) : null}
        {showEmptyState && snapshot !== null ? (
          <CatalogEmptyState scan={snapshot.scan} />
        ) : null}
      </section>

      {selectedSession !== null ? (
        <DeleteSessionDialog
          session={selectedSession}
          pending={deleting}
          onCancel={onCancelDelete}
          onConfirm={onConfirmDelete}
        />
      ) : null}
    </main>
  )
}

function App() {
  const client = useRef(new CatalogClient()).current
  const { snapshot, loading, error: pollingError, refresh } =
    useSessionCatalog(client)
  const [selectedSession, setSelectedSession] = useState<SessionRecord | null>(
    null,
  )
  const [deleting, setDeleting] = useState(false)
  const [mutationError, setMutationError] = useState<string | null>(null)

  const confirmDelete = async () => {
    if (selectedSession === null || deleting) return

    setDeleting(true)
    setMutationError(null)
    try {
      await client.deleteSession(selectedSession.recordId)
      await refresh()
      setSelectedSession(null)
    } catch {
      setMutationError('删除失败，请重试。')
    } finally {
      setDeleting(false)
    }
  }

  return (
    <CatalogView
      snapshot={snapshot}
      loading={loading}
      error={mutationError ?? pollingError}
      selectedSession={selectedSession}
      deleting={deleting}
      onSelectSession={setSelectedSession}
      onCancelDelete={() => setSelectedSession(null)}
      onConfirmDelete={confirmDelete}
    />
  )
}

export default App
