import type { SessionRecord } from '../model/catalog'

type SessionCardProps = {
  session: SessionRecord
  selected: boolean
  onSelect: (recordId: string) => void
  onDelete: (session: SessionRecord) => void
}

const healthLabels = {
  collecting: '采集中',
  active: '活动中',
  idle: '空闲',
  completed: '已完成',
  partial: '部分可用',
  offline: '离线',
} as const

function lagLabel(session: SessionRecord): string {
  const { lag } = session.health
  if (lag.kind === 'reliable') return `采集延迟：${lag.lagMs} ms`
  return lag.display
}

const formatDateTime = (timestamp: number) =>
  new Intl.DateTimeFormat('zh-CN', {
    dateStyle: 'medium',
    timeStyle: 'short',
  }).format(new Date(timestamp))

export function SessionCard({
  session,
  selected,
  onSelect,
  onDelete,
}: SessionCardProps) {
  const handleKeyDown = (event: React.KeyboardEvent<HTMLButtonElement>) => {
    if (event.key !== 'Enter' && event.key !== ' ') return
    event.preventDefault()
    onSelect(session.recordId)
  }

  return (
    <article
      className={`session-card${selected ? ' is-selected' : ''}`}
      data-record-id={session.recordId}
    >
      <button
        type="button"
        className="session-select-button"
        data-record-id={session.recordId}
        aria-pressed={selected}
        onClick={() => onSelect(session.recordId)}
        onKeyDown={handleKeyDown}
      >
        <span className="session-card-title">
          <span>{session.displayTitle}</span>
          {selected ? <span className="selected-label">当前 Session</span> : null}
        </span>
        <span className="session-card-meta">
          <span className="session-short-id">{session.shortId}</span>
          <span>创建 {formatDateTime(session.createdAt)}</span>
          <span>活动 {formatDateTime(session.updatedAt)}</span>
          <span>{session.archived ? '已归档' : '未归档'}</span>
        </span>
        <span className="session-health" aria-live="polite">
          <span className={`health-badge health-${session.health.status}`}>
            <span className="health-dot" aria-hidden="true" />
            {healthLabels[session.health.status]}
          </span>
          <span>{lagLabel(session)}</span>
          {session.health.warningCount > 0 ? (
            <span>告警：{session.health.warningCount}</span>
          ) : null}
        </span>
      </button>
      <button
        type="button"
        className="session-delete-button"
        aria-label={`删除 ${session.displayTitle}`}
        onClick={() => onDelete(session)}
      >
        删除
      </button>
    </article>
  )
}
