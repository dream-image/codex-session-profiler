import { useEffect, useMemo, useState } from 'react'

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

const sourceLabels: Record<string, string> = {
  otlp: 'OTLP',
  rollout: 'Rollout',
  analysis: '阶段推断',
}

const formatDuration = (durationMs: number) => {
  if (durationMs < 1000) return `${durationMs} ms`
  return `${(durationMs / 1000).toFixed(2)} s`
}

const formatTime = (timestamp: number) =>
  new Intl.DateTimeFormat('zh-CN', {
    hour: '2-digit',
    minute: '2-digit',
    second: '2-digit',
  }).format(new Date(timestamp))

export function SessionAnalysisPanel({
  session,
  analysis = null,
  loading = false,
  error = null,
}: SessionAnalysisPanelProps) {
  const [zoom, setZoom] = useState(1)
  const [following, setFollowing] = useState(true)
  const [rangeStartRatio, setRangeStartRatio] = useState(0)
  const [rangeEndRatio, setRangeEndRatio] = useState(1)
  const [selectedSegmentKey, setSelectedSegmentKey] = useState<string | null>(null)

  useEffect(() => {
    setZoom(1)
    setFollowing(true)
    setRangeStartRatio(0)
    setRangeEndRatio(1)
    setSelectedSegmentKey(null)
  }, [analysis?.revision])

  const timeline = useMemo(() => {
    if (analysis === null || analysis.activityStartAt === null || analysis.activityEndAt === null) {
      return null
    }
    const fullDuration = Math.max(analysis.activityEndAt - analysis.activityStartAt, 1)
    const start = analysis.activityStartAt + fullDuration * rangeStartRatio
    const end = analysis.activityStartAt + fullDuration * rangeEndRatio
    const visibleDuration = Math.max(end - start, 1)
    return {
      start,
      end,
      visibleDuration,
      segments: analysis.segments.filter(
        (segment) => segment.endAt > start && segment.startAt < end,
      ),
    }
  }, [analysis, rangeStartRatio, rangeEndRatio])

  const updateStartRatio = (value: number) => {
    setRangeStartRatio(Math.min(value, rangeEndRatio - 0.01))
    setFollowing(false)
  }

  const updateEndRatio = (value: number) => {
    setRangeEndRatio(Math.max(value, rangeStartRatio + 0.01))
    setFollowing(value >= 0.99)
  }

  const setTimelineZoom = (nextZoom: number) => {
    setZoom(nextZoom)
    if (nextZoom === 1) {
      setRangeStartRatio(0)
      setRangeEndRatio(1)
    } else {
      setRangeStartRatio(Math.max(0, 1 - 1 / nextZoom))
      setRangeEndRatio(1)
      setFollowing(true)
    }
  }

  const selectedSegment = analysis?.segments.find(
    (segment) => `${segment.startAt}-${segment.endAt}-${segment.stage}` === selectedSegmentKey,
  )
  const exactOtlpSegments = analysis?.segments.filter(
    ({ evidence, source }) => evidence === 'exact' && source === 'otlp',
  ) ?? []
  const exactOtlpDuration = exactOtlpSegments.reduce(
    (total, segment) => total + segment.durationMs,
    0,
  )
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
          <div className="analysis-evidence-summary">
            <span>OTLP 精确片段 <strong>{exactOtlpSegments.length}</strong></span>
            <span>OTLP 精确耗时 <strong>{formatDuration(exactOtlpDuration)}</strong></span>
          </div>
          {analysis.segments.length > 0 && timeline !== null ? (
            <>
              <div className="timeline-controls" aria-label="时间线控制">
                <button type="button" onClick={() => setTimelineZoom(Math.max(1, zoom / 2))} disabled={zoom === 1}>缩小</button>
                <button type="button" onClick={() => setTimelineZoom(Math.min(4, zoom * 2))} disabled={zoom === 4}>放大</button>
                <button type="button" onClick={() => setFollowing(!following)}>
                  {following ? '暂停跟随' : '恢复跟随'}
                </button>
                <span>视图 {zoom}×</span>
              </div>
              <div className="timeline-range-controls">
                <label>
                  起点
                  <input
                    type="range"
                    min="0"
                    max="1"
                    step="0.01"
                    value={rangeStartRatio}
                    onChange={(event) => updateStartRatio(Number(event.target.value))}
                  />
                </label>
                <label>
                  终点
                  <input
                    type="range"
                    min="0"
                    max="1"
                    step="0.01"
                    value={rangeEndRatio}
                    onChange={(event) => updateEndRatio(Number(event.target.value))}
                  />
                </label>
              </div>
              <div className="timeline-boundaries">
                <span>{formatTime(timeline.start)}</span>
                <span>{formatTime(timeline.end)}</span>
              </div>
              <div className="analysis-timeline" role="list" aria-label="Session 时间线">
                {timeline.segments.map((segment) => {
                  const key = `${segment.startAt}-${segment.endAt}-${segment.stage}`
                  const left = Math.max(0, (segment.startAt - timeline.start) / timeline.visibleDuration * 100)
                  const width = Math.max(1, (Math.min(segment.endAt, timeline.end) - Math.max(segment.startAt, timeline.start)) / timeline.visibleDuration * 100)
                  return (
                    <button
                      type="button"
                      role="listitem"
                      className={`timeline-segment stage-${segment.stage}${selectedSegmentKey === key ? ' is-selected' : ''}`}
                      style={{ left: `${left}%`, width: `${width}%` }}
                      key={key}
                      onClick={() => setSelectedSegmentKey(key)}
                      title={`${stageLabels[segment.stage]} ${formatDuration(segment.durationMs)} · ${evidenceLabels[segment.evidence]} · ${sourceLabels[segment.source] ?? segment.source}`}
                    >
                      <span>{stageLabels[segment.stage]}</span>
                    </button>
                  )
                })}
              </div>
              {selectedSegment !== undefined ? (
                <p className="timeline-selection">
                  {stageLabels[selectedSegment.stage]} · {formatTime(selectedSegment.startAt)} – {formatTime(selectedSegment.endAt)} · {formatDuration(selectedSegment.durationMs)} · {evidenceLabels[selectedSegment.evidence]} · {sourceLabels[selectedSegment.source] ?? selectedSegment.source}
                </p>
              ) : null}
            </>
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
