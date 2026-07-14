import type { CatalogSnapshot, ScanState, SourceHealth } from '../model/catalog'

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

const healthLabels: Record<SourceHealth['status'], string> = {
  collecting: '采集中',
  active: '活动中',
  idle: '空闲',
  completed: '已完成',
  partial: '部分可用',
  offline: '离线',
}

function lagLabel(health: SourceHealth): string {
  if (health.lag.kind === 'reliable') {
    return `采集延迟：${health.lag.lagMs} ms`
  }
  return health.lag.display
}

function readableLabel(value: boolean): string {
  return value ? '是' : '否'
}

export function CatalogStatus({ snapshot }: CatalogStatusProps) {
  const { scan } = snapshot

  return (
    <section className="catalog-status" aria-live="polite">
      <div>
        <p className="status-label">CODEX_HOME</p>
        <p className="catalog-path">{snapshot.resolvedCodexHome}</p>
      </div>
      <dl className="catalog-progress">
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
      <div className={`rollout-health health-${snapshot.rollout.status}`}>
        <div className="rollout-health-heading">
          <p className="status-label">Rollout 来源</p>
          <span className="health-badge">
            <span className="health-dot" aria-hidden="true" />
            {healthLabels[snapshot.rollout.status]}
          </span>
        </div>
        <dl className="rollout-health-metrics">
          <div>
            <dt>启用</dt>
            <dd>{readableLabel(snapshot.rollout.enabled)}</dd>
          </div>
          <div>
            <dt>可读</dt>
            <dd>{readableLabel(snapshot.rollout.readable)}</dd>
          </div>
          <div>
            <dt>延迟</dt>
            <dd>{lagLabel(snapshot.rollout)}</dd>
          </div>
          <div>
            <dt>告警</dt>
            <dd>{snapshot.rollout.warningCount}</dd>
          </div>
        </dl>
        {snapshot.rollout.warningCount > 0 || snapshot.rollout.partialReason !== null ? (
          <div className="rollout-warnings">
            {snapshot.rollout.warnings
              .filter(({ count }) => count > 0)
              .map(({ kind, label, count }) => (
                <span key={kind}>
                  {label}{count > 1 ? ` ×${count}` : ''}
                </span>
              ))}
            {snapshot.rollout.partialReason !== null ? (
              <span>{snapshot.rollout.partialReason.label}</span>
            ) : null}
          </div>
        ) : null}
      </div>
    </section>
  )
}
