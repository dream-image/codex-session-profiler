type ScanProgress = {
  examined: number
  discovered: number
}

export type ScanState =
  | { state: 'resolving'; generation: number; progress: ScanProgress }
  | { state: 'enumerating'; generation: number; progress: ScanProgress }
  | { state: 'scanning'; generation: number; progress: ScanProgress }
  | { state: 'complete'; generation: number; progress: ScanProgress }
  | { state: 'missing_directory'; generation: number; progress: ScanProgress }
  | { state: 'no_sessions'; generation: number; progress: ScanProgress }
  | { state: 'permission_denied'; generation: number; progress: ScanProgress }
  | { state: 'incompatible_format'; generation: number; progress: ScanProgress }

export type SessionRecord = {
  recordId: string
  shortId: string
  displayTitle: string
  hasExplicitTitle: boolean
  createdAt: number
  updatedAt: number
  archived: boolean
}

export type IgnoredSessionRecord = {
  ignoredId: string
  shortId: string
  ignoredAt: number
}

export type CatalogSnapshot = {
  revision: number
  serverInstanceId: string
  resolvedCodexHome: string
  scan: ScanState
  sessions: SessionRecord[]
  ignored: IgnoredSessionRecord[]
  mutationToken: string
}
