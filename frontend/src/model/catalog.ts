type ScanProgress = {
  readonly examined: number
  readonly discovered: number
}

export type HealthStatus =
  | 'collecting'
  | 'active'
  | 'idle'
  | 'completed'
  | 'partial'
  | 'offline'

export type WarningKind =
  | 'unknown_event'
  | 'parse_failure'
  | 'cursor_rebuild'
  | 'clock_anomaly'
  | 'source_unreadable'
  | 'source_missing'

export type WarningLabel =
  | '未知事件'
  | '格式解析失败'
  | '游标重建'
  | '时钟异常'
  | '来源不可读'
  | '来源消失'

export type LagUnknownReason =
  | 'clock_anomaly'
  | 'source_unreadable'
  | 'source_missing'

export type Lag =
  | { readonly kind: 'reliable'; readonly lagMs: number }
  | {
      readonly kind: 'unknown'
      readonly reason: LagUnknownReason | null
      readonly label: WarningLabel | null
      readonly display: string
    }

export type HealthWarning = {
  readonly kind: WarningKind
  readonly label: WarningLabel
  readonly count: number
}

export type HealthReason = {
  readonly kind: WarningKind
  readonly label: WarningLabel
}

export type SourceHealth = {
  readonly status: HealthStatus
  readonly enabled: boolean
  readonly readable: boolean
  readonly lag: Lag
  readonly warningCount: number
  readonly warnings: readonly HealthWarning[]
  readonly partialReason: HealthReason | null
  readonly lastEventAt: number | null
  readonly lastObservedAt: number | null
  readonly lastCommittedAt: number | null
  readonly observationState: 'startup' | 'reconcile' | 'watcher' | 'unreadable' | 'missing'
  readonly observationSequence: number
}

export type ScanState =
  | { readonly state: 'resolving'; readonly generation: number; readonly progress: ScanProgress }
  | { readonly state: 'enumerating'; readonly generation: number; readonly progress: ScanProgress }
  | { readonly state: 'scanning'; readonly generation: number; readonly progress: ScanProgress }
  | { readonly state: 'complete'; readonly generation: number; readonly progress: ScanProgress }
  | { readonly state: 'missing_directory'; readonly generation: number; readonly progress: ScanProgress }
  | { readonly state: 'no_sessions'; readonly generation: number; readonly progress: ScanProgress }
  | { readonly state: 'permission_denied'; readonly generation: number; readonly progress: ScanProgress }
  | { readonly state: 'incompatible_format'; readonly generation: number; readonly progress: ScanProgress }

export type SessionRecord = {
  readonly recordId: string
  readonly shortId: string
  readonly displayTitle: string
  readonly hasExplicitTitle: boolean
  readonly createdAt: number
  readonly updatedAt: number
  readonly archived: boolean
  readonly health: SourceHealth
}

export type IgnoredSessionRecord = {
  readonly ignoredId: string
  readonly shortId: string
  readonly ignoredAt: number
}

export type CatalogSnapshot = {
  readonly revision: number
  readonly serverInstanceId: string
  readonly resolvedCodexHome: string
  readonly scan: ScanState
  readonly rollout: SourceHealth
  readonly sessions: readonly SessionRecord[]
  readonly ignored: readonly IgnoredSessionRecord[]
  readonly mutationToken: string
}

export type OtlpStatus = {
  readonly endpoint: string
  readonly enabled: boolean
  readonly configured: boolean
  readonly status: 'disabled' | 'ready' | 'active' | 'idle'
  readonly compatibility: 'waiting' | 'compatible' | 'no_compatible_evidence'
  readonly receivedBatches: number
  readonly receivedRecords: number
  readonly compatibleRecords: number
  readonly unsupportedRecords: number
  readonly matchedRecords: number
  readonly unmatchedRecords: number
  readonly ambiguousRecords: number
  readonly rejectedBatches: number
  readonly lastReceivedAt: number | null
  readonly lastCompatibleAt: number | null
  readonly lastLagMs: number | null
}

export type AnalysisStage = 'thinking' | 'api_request' | 'tool_call' | 'waiting' | 'output'
export type AnalysisEvidence = 'exact' | 'derived' | 'estimated' | 'unknown'

export type AnalysisSnapshot = {
  readonly schemaVersion: number
  readonly revision: number
  readonly activityStartAt: number | null
  readonly activityEndAt: number | null
  readonly activityDurationMs: number
  readonly bottleneck: AnalysisStage | null
  readonly summary: readonly {
    readonly stage: AnalysisStage
    readonly durationMs: number
    readonly shareMillis: number
  }[]
  readonly segments: readonly {
    readonly stage: AnalysisStage
    readonly startAt: number
    readonly endAt: number
    readonly durationMs: number
    readonly evidence: AnalysisEvidence
    readonly source: string
  }[]
}
