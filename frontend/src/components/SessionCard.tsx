import type { SessionRecord } from '../model/catalog'

type SessionCardProps = {
  session: SessionRecord
  onDelete: (session: SessionRecord) => void
}

const formatDateTime = (timestamp: number) =>
  new Intl.DateTimeFormat('zh-CN', {
    dateStyle: 'medium',
    timeStyle: 'short',
  }).format(new Date(timestamp))

export function SessionCard({ session, onDelete }: SessionCardProps) {
  return (
    <article className="session-card">
      <div>
        <h3>{session.displayTitle}</h3>
        <p>短 ID：{session.shortId}</p>
        <p>创建时间：{formatDateTime(session.createdAt)}</p>
        <p>最近活动：{formatDateTime(session.updatedAt)}</p>
        <p>{session.archived ? '已归档' : '活动中'}</p>
      </div>
      <button type="button" onClick={() => onDelete(session)}>
        删除记录
      </button>
    </article>
  )
}
