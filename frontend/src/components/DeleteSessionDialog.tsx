import type { SessionRecord } from '../model/catalog'

type DeleteSessionDialogProps = {
  session: SessionRecord
  pending: boolean
  onCancel: () => void
  onConfirm: () => Promise<void>
}

export function DeleteSessionDialog({
  session,
  pending,
  onCancel,
  onConfirm,
}: DeleteSessionDialogProps) {
  return (
    <div role="presentation" className="dialog-backdrop">
      <div role="dialog" aria-modal="true" aria-labelledby="delete-title">
        <h2 id="delete-title">删除分析记录</h2>
        <p>{session.displayTitle}</p>
        <p>短 ID：{session.shortId}</p>
        <p>Codex 原始 Session 文件不会被删除。</p>
        <div>
          <button type="button" disabled={pending} onClick={onCancel}>
            取消
          </button>
          <button type="button" disabled={pending} onClick={() => void onConfirm()}>
            {pending ? '删除中…' : '确认删除'}
          </button>
        </div>
      </div>
    </div>
  )
}
