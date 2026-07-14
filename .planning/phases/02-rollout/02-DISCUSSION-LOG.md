# Phase 2: 实时 Rollout 与来源健康 - Discussion Log

> **Audit trail only.** Do not use as input to planning, research, or execution agents.
> Decisions are captured in CONTEXT.md — this log preserves the alternatives considered.

**Date:** 2026-07-14
**Phase:** 2-实时 Rollout 与来源健康
**Areas discussed:** Rollout 事件与 schema 兼容, Tail/reconcile/重启恢复与去重, 来源状态/延迟/断流/完整性, 多 session 选择与实时刷新

---

## Rollout 事件与 schema 兼容

| Option | Description | Selected |
|--------|-------------|----------|
| 1 | 未知事件跳过并显示兼容性警告 | ✓ |
| 2 | 未知事件使整个来源不兼容 | |
| 3 | 保存未知事件的脱敏元数据 | |

**User's choice:** 1
**Notes:** 采集 session、turn、item 生命周期及工具类型、状态、时间戳等 allowlist 元数据；保留来源时间和稳定文件顺序；坏行、未知事件和 schema 漂移累计告警但不阻断来源。

## Tail、reconcile、重启恢复与去重

| Option | Description | Selected |
|--------|-------------|----------|
| 1 | 文件通知唤醒，周期 reconcile 补漏 | ✓ |
| 2 | 只使用固定间隔轮询 | |
| 3 | 只依赖文件系统通知 | |

**User's choice:** 1
**Notes:** 游标保存物理文件身份、offset、size/mtime；稳定 source session/event kind/revision 幂等去重；只提交完整行，不完整末行在后续 append 或重启后继续。

## 来源状态、延迟、断流与完整性

| Option | Description | Selected |
|--------|-------------|----------|
| 1 | 后端统一计算状态、延迟、告警和 partial/offline 原因 | ✓ |
| 2 | 前端根据原始字段推断状态 | |
| 3 | 只展示来源健康，不区分 session 活动状态 | |

**User's choice:** 1
**Notes:** 健康静默为 idle，来源不可用才为 offline；展示事件时间到本地提交时间的 ingest lag；结构化展示告警类型和计数。

## 多 session 选择与实时刷新

| Option | Description | Selected |
|--------|-------------|----------|
| 1 | 单 session 聚焦，沿用 atomic catalog polling | ✓ |
| 2 | 多 session 并排展示并新增 SSE/WebSocket | |
| 3 | 自动跟随最近活跃 session | |

**User's choice:** 1
**Notes:** 按 recordId 保持选择；目标不可用时保留选择并显示 offline/partial；polling 失败保留最后快照、提示过期并自动重试。

## the agent's Discretion

- idle 阈值、reconcile 周期和 retry backoff。
- watcher 生命周期、文件身份字段、DTO 命名和具体事务实现。

## Deferred Ideas

- OTLP 精确增强、五阶段分析、交互时间线和多 session 比较均留给后续阶段。
