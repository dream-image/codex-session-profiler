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
      <div className="session-card-main">
        <h3>{session.displayTitle}</h3>
        {selected ? <span className="selected-label">当前 Session</span> : null}
        <p>短 ID：{session.shortId}</p>
        <p>创建时间：{formatDateTime(session.createdAt)}</p>
        <p>最近活动：{formatDateTime(session.updatedAt)}</p>
        <p>已归档：{session.archived ? '是' : '否'}</p>
        <div className="session-health" aria-live="polite">
          <span className={`health-badge health-${session.health.status}`}>
            <span className="health-dot" aria-hidden="true" />
            {healthLabels[session.health.status]}
          </span>
          <span>{lagLabel(session)}</span>
          {session.health.warningCount > 0 ? (
            <span>告警：{session.health.warningCount}</span>
          ) : null}
        </div>
      </div>
      <div className="session-card-actions">
        <button
          type="button"
          className="session-select-button"
          data-record-id={session.recordId}
          aria-pressed={selected}
          onClick={() => onSelect(session.recordId)}
          onKeyDown={handleKeyDown}
        >
          查看 Session
        </button>
        <button type="button" onClick={() => onDelete(session)}>
          删除记录
        </button>
      </div>
    </article>
  )
}
