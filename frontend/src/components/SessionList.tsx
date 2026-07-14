import type { SessionRecord } from '../model/catalog'
import { SessionCard } from './SessionCard'

type SessionListProps = {
  sessions: readonly SessionRecord[]
  onDelete: (session: SessionRecord) => void
}

export function SessionList({ sessions, onDelete }: SessionListProps) {
  return (
    <div className="session-list">
      {sessions.map((session) => (
        <SessionCard
          key={session.recordId}
          session={session}
          onDelete={onDelete}
        />
      ))}
    </div>
  )
}
