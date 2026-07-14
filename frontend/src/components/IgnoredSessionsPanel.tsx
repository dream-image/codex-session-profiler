import type { IgnoredSessionRecord } from '../model/catalog'

type IgnoredSessionsPanelProps = {
  ignored: readonly IgnoredSessionRecord[]
  pendingIgnoredId: string | null
  error: string | null
  onRestore: (ignoredId: string) => Promise<void>
}

const formatDateTime = (timestamp: number) =>
  new Intl.DateTimeFormat('zh-CN', {
    dateStyle: 'medium',
    timeStyle: 'short',
  }).format(new Date(timestamp))

export function IgnoredSessionsPanel({
  ignored,
  pendingIgnoredId,
  error,
  onRestore,
}: IgnoredSessionsPanelProps) {
  if (ignored.length === 0) return null

  return (
    <section className="ignored-panel" aria-labelledby="ignored-title">
      <div className="ignored-heading">
        <h3 id="ignored-title">已忽略的 Session</h3>
        <span>{ignored.length}</span>
      </div>
      {error !== null ? <p role="alert" className="catalog-error">{error}</p> : null}
      <ul>
        {ignored.map((record) => {
          const pending = pendingIgnoredId === record.ignoredId
          return (
            <li key={record.ignoredId}>
              <div>
                <strong>{record.shortId}</strong>
                <span>忽略于 {formatDateTime(record.ignoredAt)}</span>
              </div>
              <button
                type="button"
                disabled={pendingIgnoredId !== null}
                onClick={() => void onRestore(record.ignoredId)}
              >
                {pending ? '重新导入中…' : '重新导入'}
              </button>
            </li>
          )
        })}
      </ul>
    </section>
  )
}
