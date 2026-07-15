import { useEffect, useMemo, useRef, useState, type PointerEvent as ReactPointerEvent } from 'react'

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

const minimumRangeRatio = 0.01

type TimelineDrag = {
  mode: 'move' | 'start' | 'end'
  pointerId: number
  initialX: number
  initialStart: number
  initialEnd: number
}

const clamp = (value: number, minimum: number, maximum: number) =>
  Math.min(maximum, Math.max(minimum, value))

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
  const timelineNavigatorRef = useRef<HTMLDivElement>(null)
  const timelineDragRef = useRef<TimelineDrag | null>(null)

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
      fullStart: analysis.activityStartAt,
      fullDuration,
      start,
      end,
      visibleDuration,
      segments: analysis.segments.filter(
        (segment) => segment.endAt > start && segment.startAt < end,
      ),
    }
  }, [analysis, rangeStartRatio, rangeEndRatio])

  const setTimelineZoom = (nextZoom: number) => {
    const nextWidth = 1 / nextZoom
    const center = (rangeStartRatio + rangeEndRatio) / 2
    const nextStart = following
      ? 1 - nextWidth
      : clamp(center - nextWidth / 2, 0, 1 - nextWidth)
    const nextEnd = nextStart + nextWidth
    setZoom(nextZoom)
    setRangeStartRatio(nextStart)
    setRangeEndRatio(nextEnd)
    setFollowing(nextEnd >= 0.999)
  }

  const toggleFollowing = () => {
    if (following) {
      setFollowing(false)
      return
    }
    const width = rangeEndRatio - rangeStartRatio
    setRangeStartRatio(1 - width)
    setRangeEndRatio(1)
    setFollowing(true)
  }

  const startTimelineDrag = (
    mode: TimelineDrag['mode'],
    event: ReactPointerEvent<HTMLElement>,
  ) => {
    event.preventDefault()
    event.currentTarget.setPointerCapture(event.pointerId)
    timelineDragRef.current = {
      mode,
      pointerId: event.pointerId,
      initialX: event.clientX,
      initialStart: rangeStartRatio,
      initialEnd: rangeEndRatio,
    }
  }

  const moveTimelineDrag = (event: ReactPointerEvent<HTMLElement>) => {
    const drag = timelineDragRef.current
    const navigator = timelineNavigatorRef.current
    if (drag === null || navigator === null || drag.pointerId !== event.pointerId) return

    const delta = (event.clientX - drag.initialX) / navigator.clientWidth
    let nextStart = drag.initialStart
    let nextEnd = drag.initialEnd

    if (drag.mode === 'move') {
      const width = drag.initialEnd - drag.initialStart
      nextStart = clamp(drag.initialStart + delta, 0, 1 - width)
      nextEnd = nextStart + width
    } else if (drag.mode === 'start') {
      nextStart = clamp(drag.initialStart + delta, 0, drag.initialEnd - minimumRangeRatio)
    } else {
      nextEnd = clamp(drag.initialEnd + delta, drag.initialStart + minimumRangeRatio, 1)
    }

    setRangeStartRatio(nextStart)
    setRangeEndRatio(nextEnd)
    setZoom(1 / (nextEnd - nextStart))
    setFollowing(nextEnd >= 0.999)
  }

  const stopTimelineDrag = (event: ReactPointerEvent<HTMLElement>) => {
    if (timelineDragRef.current?.pointerId === event.pointerId) {
      timelineDragRef.current = null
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
          <p className="analysis-session-id">{session.shortId}</p>
          <h2 id="analysis-title">阶段分析</h2>
        </div>
        {loading ? <span className="loading-badge">正在计算</span> : null}
      </div>
      {error !== null ? <p className="catalog-error">{error}</p> : null}
      {analysis === null && loading ? (
        <div className="analysis-skeleton" aria-hidden="true">
          <span />
          <span />
          <span />
        </div>
      ) : null}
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
            {analysis.bottleneck !== null ? ` / 最慢阶段：${stageLabels[analysis.bottleneck]}` : ''}
          </p>
          <div className="analysis-evidence-summary">
            <span>OTLP 精确片段 <strong>{exactOtlpSegments.length}</strong></span>
            <span>OTLP 精确耗时 <strong>{formatDuration(exactOtlpDuration)}</strong></span>
          </div>
          {analysis.segments.length > 0 && timeline !== null ? (
            <div className="timeline-workbench">
              <div className="timeline-controls" aria-label="时间线控制">
                <button type="button" onClick={() => setTimelineZoom(Math.max(1, zoom / 2))} disabled={zoom <= 1}>缩小</button>
                <button type="button" onClick={() => setTimelineZoom(Math.min(4, zoom * 2))} disabled={zoom >= 4}>放大</button>
                <button type="button" onClick={toggleFollowing}>
                  {following ? '暂停跟随' : '恢复跟随'}
                </button>
                <span>视图 {zoom >= 10 ? zoom.toFixed(0) : zoom.toFixed(zoom % 1 === 0 ? 0 : 1)}×</span>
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
                      title={`${stageLabels[segment.stage]} ${formatDuration(segment.durationMs)} / ${evidenceLabels[segment.evidence]} / ${sourceLabels[segment.source] ?? segment.source}`}
                    >
                      <span>{stageLabels[segment.stage]}</span>
                    </button>
                  )
                })}
              </div>
              <div
                className="timeline-navigator"
                ref={timelineNavigatorRef}
                aria-label="Session 时间线浏览器"
              >
                <div className="timeline-navigator-overview" aria-hidden="true">
                  {analysis.segments.map((segment) => {
                    const key = `overview-${segment.startAt}-${segment.endAt}-${segment.stage}`
                    const left = Math.max(0, (segment.startAt - timeline.fullStart) / timeline.fullDuration * 100)
                    const width = Math.max(0.15, segment.durationMs / timeline.fullDuration * 100)
                    return (
                      <span
                        className={`timeline-navigator-segment stage-${segment.stage}`}
                        style={{ left: `${left}%`, width: `${width}%` }}
                        key={key}
                      />
                    )
                  })}
                </div>
                <span className="timeline-navigator-shade is-left" style={{ width: `${rangeStartRatio * 100}%` }} />
                <span className="timeline-navigator-shade is-right" style={{ width: `${(1 - rangeEndRatio) * 100}%` }} />
                <button
                  type="button"
                  className="timeline-navigator-window"
                  aria-label="拖动时间窗口"
                  style={{ left: `${rangeStartRatio * 100}%`, width: `${(rangeEndRatio - rangeStartRatio) * 100}%` }}
                  onPointerDown={(event) => startTimelineDrag('move', event)}
                  onPointerMove={moveTimelineDrag}
                  onPointerUp={stopTimelineDrag}
                  onPointerCancel={stopTimelineDrag}
                />
                <button
                  type="button"
                  className="timeline-navigator-handle is-left"
                  aria-label="调整时间窗口起点"
                  style={{ left: `${rangeStartRatio * 100}%` }}
                  onPointerDown={(event) => startTimelineDrag('start', event)}
                  onPointerMove={moveTimelineDrag}
                  onPointerUp={stopTimelineDrag}
                  onPointerCancel={stopTimelineDrag}
                />
                <button
                  type="button"
                  className="timeline-navigator-handle is-right"
                  aria-label="调整时间窗口终点"
                  style={{ left: `${rangeEndRatio * 100}%` }}
                  onPointerDown={(event) => startTimelineDrag('end', event)}
                  onPointerMove={moveTimelineDrag}
                  onPointerUp={stopTimelineDrag}
                  onPointerCancel={stopTimelineDrag}
                />
              </div>
              {selectedSegment !== undefined ? (
                <p className="timeline-selection">
                  {stageLabels[selectedSegment.stage]} / {formatTime(selectedSegment.startAt)} - {formatTime(selectedSegment.endAt)} / {formatDuration(selectedSegment.durationMs)} / {evidenceLabels[selectedSegment.evidence]} / {sourceLabels[selectedSegment.source] ?? selectedSegment.source}
                </p>
              ) : null}
            </div>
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
