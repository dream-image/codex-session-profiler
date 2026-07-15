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
  const selectedSession = sessions.find(
    ({ recordId }) => recordId === selectedRecordId,
  )

  return (
    <div className="session-workspace">
      <section className="session-browser" aria-labelledby="session-browser-title">
        <div className="session-browser-heading">
          <h3 id="session-browser-title">最近 Session</h3>
          <span>{sessions.length}</span>
        </div>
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
      </section>
      <div className="analysis-workspace">
        {selectedSession !== undefined ? (
          <SessionAnalysisPanel
            session={selectedSession}
            analysis={analysis}
            loading={analysisLoading}
            error={analysisError}
          />
        ) : (
          <section className="analysis-placeholder">
            <h3>选择一个 Session</h3>
            <p>阶段耗时、时间线和精确度会显示在这里。</p>
          </section>
        )}
      </div>
    </div>
  )
}
