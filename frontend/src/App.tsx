import { useEffect, useRef, useState } from 'react'

import './App.css'
import { CatalogClient } from './api/client'
import { DeleteSessionDialog } from './components/DeleteSessionDialog'
import { SessionList } from './components/SessionList'
import type { CatalogSnapshot, SessionRecord } from './model/catalog'

function App() {
  const client = useRef(new CatalogClient()).current
  const [catalog, setCatalog] = useState<CatalogSnapshot | null>(null)
  const [selectedSession, setSelectedSession] = useState<SessionRecord | null>(
    null,
  )
  const [deleting, setDeleting] = useState(false)
  const [error, setError] = useState<string | null>(null)

  useEffect(() => {
    let active = true

    void client
      .getCatalog()
      .then((snapshot) => {
        if (active) setCatalog(snapshot)
      })
      .catch(() => {
        if (active) setError('无法加载 Session 目录。')
      })

    return () => {
      active = false
    }
  }, [client])

  const confirmDelete = async () => {
    if (selectedSession === null || deleting) return

    setDeleting(true)
    setError(null)
    try {
      await client.deleteSession(selectedSession.recordId)
      const snapshot = await client.getCatalog()
      setCatalog(snapshot)
      setSelectedSession(null)
    } catch {
      setError('删除失败，请重试。')
    } finally {
      setDeleting(false)
    }
  }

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

      <section aria-labelledby="catalog-title">
        <h2 id="catalog-title">Session 目录</h2>
        {catalog === null && error === null ? <p>正在加载…</p> : null}
        {error !== null ? <p role="alert">{error}</p> : null}
        {catalog !== null ? (
          <>
            <p>扫描目录：{catalog.resolvedCodexHome}</p>
            <SessionList
              sessions={catalog.sessions}
              onDelete={setSelectedSession}
            />
          </>
        ) : null}
      </section>

      {selectedSession !== null ? (
        <DeleteSessionDialog
          session={selectedSession}
          pending={deleting}
          onCancel={() => setSelectedSession(null)}
          onConfirm={confirmDelete}
        />
      ) : null}
    </main>
  )
}

export default App
