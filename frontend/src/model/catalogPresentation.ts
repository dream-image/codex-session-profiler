import type { ScanState } from './catalog'

export type EmptyCatalogScanState = Extract<
  ScanState,
  {
    state:
      | 'missing_directory'
      | 'no_sessions'
      | 'permission_denied'
      | 'incompatible_format'
  }
>

export type CatalogEmptyStatePresentation = {
  readonly heading: string
  readonly description: string
  readonly action: string
}

export function isEmptyCatalogScanState(
  scan: ScanState,
): scan is EmptyCatalogScanState {
  switch (scan.state) {
    case 'missing_directory':
    case 'no_sessions':
    case 'permission_denied':
    case 'incompatible_format':
      return true
    case 'resolving':
    case 'enumerating':
    case 'scanning':
    case 'complete':
      return false
  }
}

export function catalogEmptyStatePresentation(
  scan: EmptyCatalogScanState,
): CatalogEmptyStatePresentation {
  switch (scan.state) {
    case 'missing_directory':
      return {
        heading: '找不到 Codex 数据目录',
        description: '当前扫描路径不存在，请确认 CODEX_HOME 配置。',
        action: '检查目录配置后重新启动',
      }
    case 'no_sessions':
      return {
        heading: '暂时没有 Session',
        description: '目录可访问，但尚未发现可导入的 Codex Session。',
        action: '创建 Session 后刷新页面',
      }
    case 'permission_denied':
      return {
        heading: '无法读取 Codex 数据目录',
        description: 'Profiler 没有读取当前扫描路径的权限。',
        action: '授予目录读取权限后重新启动',
      }
    case 'incompatible_format':
      return {
        heading: 'Session 格式暂不兼容',
        description: '目录存在，但其中的数据格式无法安全解析。',
        action: '更新 Codex 或 Profiler 后重试',
      }
    default:
      return assertNever(scan)
  }
}

function assertNever(value: never): never {
  throw new Error(`Unhandled catalog state: ${String(value)}`)
}
