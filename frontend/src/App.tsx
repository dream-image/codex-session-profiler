import './App.css'

function App() {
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
    </main>
  )
}

export default App
