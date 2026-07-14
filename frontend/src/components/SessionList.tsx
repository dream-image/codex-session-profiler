import type { SessionRecord } from '../model/catalog'
import { SessionCard } from './SessionCard'

type SessionListProps = {
  sessions: readonly SessionRecord[]
  selectedRecordId: string | null
  onSelect: (recordId: string) => void
  onDelete: (session: SessionRecord) => void
}

export function SessionList({
  sessions,
  selectedRecordId,
  onSelect,
  onDelete,
}: SessionListProps) {
  return (
    <div className="session-list">
      {sessions.map((session) => (
        <SessionCard
          key={session.recordId}
          session={session}
          selected={session.recordId === selectedRecordId}
          onSelect={onSelect}
          onDelete={onDelete}
        />
      ))}
    </div>
  )
}
