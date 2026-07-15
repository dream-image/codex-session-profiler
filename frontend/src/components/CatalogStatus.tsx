import type { CatalogSnapshot, OtlpStatus, ScanState, SourceHealth } from '../model/catalog'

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
  otlpStatus?: OtlpStatus | null
  otlpPending?: boolean
  otlpError?: string | null
  onToggleOtlp?: (enabled: boolean) => Promise<void>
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

function receivedLabel(timestamp: number | null | undefined): string {
  if (timestamp == null) return '尚未收到数据'
  return new Intl.DateTimeFormat('zh-CN', {
    hour: '2-digit',
    minute: '2-digit',
    second: '2-digit',
  }).format(new Date(timestamp))
}

const otlpLabels: Record<OtlpStatus['status'], string> = {
  disabled: '未启用',
  ready: '接收器已启用，等待 Codex 数据',
  active: '正在接收',
  idle: '已启用，暂时空闲',
}

const otlpCompatibilityLabels: Record<OtlpStatus['compatibility'], string> = {
  waiting: '等待兼容证据',
  compatible: '精确增强已生效',
  no_compatible_evidence: '已收到 OTLP，暂无兼容精确证据',
}

export function CatalogStatus({
  snapshot,
  otlpStatus = null,
  otlpPending = false,
  otlpError = null,
  onToggleOtlp = async () => {},
}: CatalogStatusProps) {
  const { scan } = snapshot
  return (
    <section className="catalog-status" aria-live="polite">
      <div className="catalog-overview">
        <div className="catalog-location">
          <p className="status-label">CODEX_HOME</p>
          <p className="catalog-path">{snapshot.resolvedCodexHome}</p>
        </div>
        <dl className="catalog-progress">
          <div>
            <dt>扫描状态</dt>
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
      </div>
      <details className="source-details">
        <summary>
          <span>数据源与精确增强</span>
          <span className="source-health-summary">
            Rollout {healthLabels[snapshot.rollout.status]}
            {otlpStatus !== null
              ? ` / OTLP ${otlpLabels[otlpStatus.status]} / ${otlpCompatibilityLabels[otlpStatus.compatibility]}`
              : ''}
          </span>
        </summary>
        <div className="source-grid">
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
          <div className="otlp-health">
            <div className="rollout-health-heading">
              <p className="status-label">OTLP 精确增强</p>
              {otlpStatus !== null ? (
                <>
                  <span className="health-badge">
                    <span className="health-dot" aria-hidden="true" />
                    {otlpLabels[otlpStatus.status]}
                  </span>
                  <span className="health-badge">
                    <span className="health-dot" aria-hidden="true" />
                    {otlpCompatibilityLabels[otlpStatus.compatibility]}
                  </span>
                </>
              ) : null}
            </div>
            <div className="otlp-health-body">
              <div>
                <p>仅接收本机 loopback 的白名单耗时元数据。</p>
                {otlpStatus !== null ? <code>{otlpStatus.endpoint}</code> : null}
              </div>
              <button
                type="button"
                disabled={otlpStatus === null || otlpPending}
                onClick={() => void onToggleOtlp(!otlpStatus?.enabled)}
              >
                {otlpStatus?.enabled ? '关闭 OTLP' : '启用 OTLP'}
              </button>
            </div>
            {otlpStatus?.enabled ? (
              <div className="otlp-config">
                <p>
                  {otlpStatus.configured
                    ? '已自动写入 ~/.codex/config.toml，重启 Codex Desktop 后生效。'
                    : '正在写入 ~/.codex/config.toml。'}
                </p>
              </div>
            ) : null}
            {otlpStatus !== null ? (
              <dl className="otlp-health-metrics">
                <div><dt>批次</dt><dd>{otlpStatus.receivedBatches}</dd></div>
                <div><dt>总记录</dt><dd>{otlpStatus.receivedRecords}</dd></div>
                <div><dt>兼容记录</dt><dd>{otlpStatus.compatibleRecords}</dd></div>
                <div><dt>不支持记录</dt><dd>{otlpStatus.unsupportedRecords}</dd></div>
                <div><dt>已匹配</dt><dd>{otlpStatus.matchedRecords}</dd></div>
                <div><dt>未匹配</dt><dd>{otlpStatus.unmatchedRecords + otlpStatus.ambiguousRecords}</dd></div>
                <div><dt>拒绝批次</dt><dd>{otlpStatus.rejectedBatches}</dd></div>
              </dl>
            ) : null}
            {otlpStatus !== null ? (
              <p className="otlp-last-received">
                最近接收：{receivedLabel(otlpStatus.lastReceivedAt)}
                {otlpStatus.lastLagMs !== null
                  ? ` / 最近批次延迟：${otlpStatus.lastLagMs} ms`
                  : ''}
              </p>
            ) : null}
            {otlpStatus !== null ? (
              <p className="otlp-last-received">
                最近兼容证据：{receivedLabel(otlpStatus.lastCompatibleAt)}
              </p>
            ) : null}
            {otlpError !== null ? <p className="catalog-error">{otlpError}</p> : null}
          </div>
        </div>
      </details>
    </section>
  )
}
