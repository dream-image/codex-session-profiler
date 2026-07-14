import type { CatalogSnapshot, ScanState } from '../model/catalog'

const phaseLabels: Record<ScanState['state'], string> = {
  resolving: '正在解析目录',
  enumerating: '正在枚举 Session',
  scanning: '正在扫描 Session',
  complete: '扫描完成',
  missing_directory: '目录不存在',
  no_sessions: '暂无 Session',
  permission_denied: '没有目录权限',
  incompatible_format: '格式不兼容',
}

type CatalogStatusProps = {
  snapshot: CatalogSnapshot
}

export function CatalogStatus({ snapshot }: CatalogStatusProps) {
  const { scan } = snapshot

  return (
    <section className="catalog-status" aria-live="polite">
      <div>
        <p className="status-label">CODEX_HOME</p>
        <p className="catalog-path">{snapshot.resolvedCodexHome}</p>
      </div>
      <dl>
        <div>
          <dt>阶段</dt>
          <dd>{phaseLabels[scan.state]}</dd>
        </div>
        <div>
          <dt>批次</dt>
          <dd>{scan.generation}</dd>
        </div>
        <div>
          <dt>已检查</dt>
          <dd>{scan.progress.examined}</dd>
        </div>
        <div>
          <dt>已发现</dt>
          <dd>{scan.progress.discovered}</dd>
        </div>
      </dl>
    </section>
  )
}
