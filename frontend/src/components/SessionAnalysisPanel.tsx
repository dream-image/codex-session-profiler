import type { AnalysisSnapshot, AnalysisStage, SessionRecord } from '../model/catalog'

type SessionAnalysisPanelProps = {
  session: SessionRecord
  analysis?: AnalysisSnapshot | null
  loading?: boolean
  error?: string | null
}

const stageLabels: Record<AnalysisStage, string> = {
  thinking: '思考',
  api_request: 'API 请求',
  tool_call: '工具调用',
  waiting: '等待',
  output: '输出',
}

const evidenceLabels = {
  exact: '实测',
  derived: '推导',
  estimated: '估算',
  unknown: '未知',
} as const

const formatDuration = (durationMs: number) => {
  if (durationMs < 1000) return `${durationMs} ms`
  return `${(durationMs / 1000).toFixed(2)} s`
}

export function SessionAnalysisPanel({
  session,
  analysis = null,
  loading = false,
  error = null,
}: SessionAnalysisPanelProps) {
  return (
    <section className="analysis-panel" aria-labelledby="analysis-title">
      <div className="analysis-heading">
        <div>
          <p className="eyebrow">Committed analysis</p>
          <h2 id="analysis-title">{session.shortId} · 阶段分析</h2>
        </div>
        {loading ? <span className="loading-badge">正在计算</span> : null}
      </div>
      {error !== null ? <p className="catalog-error">{error}</p> : null}
      {analysis !== null ? (
        <>
          <div className="analysis-summary">
            {analysis.summary.map((item) => (
              <div className={`analysis-stage stage-${item.stage}`} key={item.stage}>
                <span>{stageLabels[item.stage]}</span>
                <strong>{formatDuration(item.durationMs)}</strong>
                <small>{(item.shareMillis / 10).toFixed(1)}%</small>
              </div>
            ))}
          </div>
          <p className="analysis-meta">
            活动耗时：{formatDuration(analysis.activityDurationMs)}
            {analysis.bottleneck !== null ? ` · 最慢阶段：${stageLabels[analysis.bottleneck]}` : ''}
          </p>
          {analysis.segments.length > 0 ? (
            <ol className="analysis-segments">
              {analysis.segments.map((segment) => (
                <li key={`${segment.startAt}-${segment.endAt}-${segment.stage}`}>
                  <span className={`analysis-segment-bar stage-${segment.stage}`} />
                  <span>{stageLabels[segment.stage]}</span>
                  <strong>{formatDuration(segment.durationMs)}</strong>
                  <small>{evidenceLabels[segment.evidence]}</small>
                </li>
              ))}
            </ol>
          ) : (
            <p className="analysis-empty">暂无可核算的活动区间。</p>
          )}
        </>
      ) : !loading && error === null ? (
        <p className="analysis-empty">暂无可核算的活动区间。</p>
      ) : null}
    </section>
  )
}
