import { Fragment } from 'react'

import type { AnalysisSnapshot, SessionRecord } from '../model/catalog'
import { SessionAnalysisPanel } from './SessionAnalysisPanel'
import { SessionCard } from './SessionCard'

type SessionListProps = {
  sessions: readonly SessionRecord[]
  selectedRecordId: string | null
  onSelect: (recordId: string) => void
  onDelete: (session: SessionRecord) => void
  analysis?: AnalysisSnapshot | null
  analysisLoading?: boolean
  analysisError?: string | null
}

export function SessionList({
  sessions,
  selectedRecordId,
  onSelect,
  onDelete,
  analysis = null,
  analysisLoading = false,
  analysisError = null,
}: SessionListProps) {
  return (
    <div className="session-list">
      {sessions.map((session) => (
        <Fragment key={session.recordId}>
          <SessionCard
            session={session}
            selected={session.recordId === selectedRecordId}
            onSelect={onSelect}
            onDelete={onDelete}
          />
          {session.recordId === selectedRecordId ? (
            <SessionAnalysisPanel
              session={session}
              analysis={analysis}
              loading={analysisLoading}
              error={analysisError}
            />
          ) : null}
        </Fragment>
      ))}
    </div>
  )
}
