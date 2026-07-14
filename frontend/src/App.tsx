import { useRef, useState } from 'react'

import './App.css'
import { CatalogClient } from './api/client'
import { CatalogEmptyState } from './components/CatalogEmptyState'
import { CatalogStatus } from './components/CatalogStatus'
import { ClearSessionsDialog } from './components/ClearSessionsDialog'
import { DeleteSessionDialog } from './components/DeleteSessionDialog'
import { IgnoredSessionsPanel } from './components/IgnoredSessionsPanel'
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
  deletePending: boolean
  deleteError: string | null
  clearDialogOpen: boolean
  clearAvailable: boolean
  clearConfirmation: string
  clearPending: boolean
  clearError: string | null
  restorePendingId: string | null
  restoreError: string | null
  onSelectSession: (session: SessionRecord) => void
  onCancelDelete: () => void
  onConfirmDelete: () => Promise<void>
  onOpenClear: () => void
  onCancelClear: () => void
  onClearConfirmationChange: (value: string) => void
  onConfirmClear: () => Promise<void>
  onRestore: (ignoredId: string) => Promise<void>
}

export function CatalogView({
  snapshot,
  loading,
  error,
  selectedSession,
  deletePending,
  deleteError,
  clearDialogOpen,
  clearAvailable,
  clearConfirmation,
  clearPending,
  clearError,
  restorePendingId,
  restoreError,
  onSelectSession,
  onCancelDelete,
  onConfirmDelete,
  onOpenClear,
  onCancelClear,
  onClearConfirmationChange,
  onConfirmClear,
  onRestore,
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
          <div className="catalog-actions">
            {loading ? <span className="loading-badge">正在加载</span> : null}
            <button
              type="button"
              disabled={!clearAvailable || clearPending}
              onClick={onOpenClear}
            >
              清空全部（{snapshot?.sessions.length ?? 0}）
            </button>
          </div>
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
        {snapshot !== null ? (
          <IgnoredSessionsPanel
            ignored={snapshot.ignored}
            pendingIgnoredId={restorePendingId}
            error={restoreError}
            onRestore={onRestore}
          />
        ) : null}
      </section>

      {selectedSession !== null ? (
        <DeleteSessionDialog
          session={selectedSession}
          pending={deletePending}
          error={deleteError}
          onCancel={onCancelDelete}
          onConfirm={onConfirmDelete}
        />
      ) : null}
      {clearDialogOpen && snapshot !== null ? (
        <ClearSessionsDialog
          count={snapshot.sessions.length}
          confirmation={clearConfirmation}
          pending={clearPending}
          error={clearError}
          onConfirmationChange={onClearConfirmationChange}
          onCancel={onCancelClear}
          onConfirm={onConfirmClear}
        />
      ) : null}
    </main>
  )
}

function App() {
  const client = useRef(new CatalogClient()).current
  const catalog = useSessionCatalog(client)
  const [selectedSession, setSelectedSession] = useState<SessionRecord | null>(
    null,
  )
  const [clearDialogOpen, setClearDialogOpen] = useState(false)

  const confirmDelete = async () => {
    if (selectedSession === null) return
    if (await catalog.deleteRecord(selectedSession.recordId)) {
      setSelectedSession(null)
    }
  }

  const confirmClear = async () => {
    if (await catalog.clearAll()) setClearDialogOpen(false)
  }

  return (
    <CatalogView
      snapshot={catalog.snapshot}
      loading={catalog.loading}
      error={catalog.error}
      selectedSession={selectedSession}
      deletePending={catalog.deletePending}
      deleteError={catalog.deleteError}
      clearDialogOpen={clearDialogOpen}
      clearAvailable={catalog.clearAvailable}
      clearConfirmation={catalog.clearConfirmation}
      clearPending={catalog.clearPending}
      clearError={catalog.clearError}
      restorePendingId={catalog.restorePendingId}
      restoreError={catalog.restoreError}
      onSelectSession={(session) => {
        catalog.dismissDeleteError()
        setSelectedSession(session)
      }}
      onCancelDelete={() => {
        catalog.dismissDeleteError()
        setSelectedSession(null)
      }}
      onConfirmDelete={confirmDelete}
      onOpenClear={() => {
        catalog.dismissClear()
        setClearDialogOpen(true)
      }}
      onCancelClear={() => {
        catalog.dismissClear()
        setClearDialogOpen(false)
      }}
      onClearConfirmationChange={catalog.setClearConfirmation}
      onConfirmClear={confirmClear}
      onRestore={async (ignoredId) => {
        await catalog.restoreRecord(ignoredId)
      }}
    />
  )
}

export default App
