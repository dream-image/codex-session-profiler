import { useEffect } from 'react'

type ClearSessionsDialogProps = {
  count: number
  confirmation: string
  pending: boolean
  error: string | null
  onConfirmationChange: (value: string) => void
  onCancel: () => void
  onConfirm: () => Promise<void>
}

export function ClearSessionsDialog({
  count,
  confirmation,
  pending,
  error,
  onConfirmationChange,
  onCancel,
  onConfirm,
}: ClearSessionsDialogProps) {
  const confirmed = confirmation === '清空'

  useEffect(() => {
    const closeOnEscape = (event: KeyboardEvent) => {
      if (event.key === 'Escape' && !pending) onCancel()
    }
    window.addEventListener('keydown', closeOnEscape)
    return () => window.removeEventListener('keydown', closeOnEscape)
  }, [onCancel, pending])

  return (
    <div
      role="presentation"
      className="dialog-backdrop"
      onMouseDown={(event) => {
        if (event.target === event.currentTarget && !pending) onCancel()
      }}
    >
      <div role="dialog" aria-modal="true" aria-labelledby="clear-title">
        <h2 id="clear-title">清空全部分析记录</h2>
        <p>将清空当前已提交的 {count} 条 Session 分析记录。</p>
        <p>Codex 原始 Session 文件不会被删除。</p>
        <form
          onSubmit={(event) => {
            event.preventDefault()
            if (confirmed && !pending) void onConfirm()
          }}
        >
          <label htmlFor="clear-confirmation">输入“清空”以确认</label>
          <input
            id="clear-confirmation"
            autoFocus
            autoComplete="off"
            value={confirmation}
            disabled={pending}
            onChange={(event) => onConfirmationChange(event.target.value)}
          />
          {error !== null ? <p role="alert" className="dialog-error">{error}</p> : null}
          <div className="dialog-actions">
            <button className="secondary-button" type="button" disabled={pending} onClick={onCancel}>
              取消
            </button>
            <button className="danger-button" type="submit" disabled={pending || !confirmed}>
              {pending ? '清空中…' : '确认清空'}
            </button>
          </div>
        </form>
      </div>
    </div>
  )
}
