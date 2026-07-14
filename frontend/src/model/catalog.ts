type ScanProgress = {
  readonly examined: number
  readonly discovered: number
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
  readonly sessions: readonly SessionRecord[]
  readonly ignored: readonly IgnoredSessionRecord[]
  readonly mutationToken: string
}
