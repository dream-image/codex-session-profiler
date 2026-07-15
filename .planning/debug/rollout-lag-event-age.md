---
status: awaiting_human_verify
trigger: "8640192 ms 延迟又是这样！！！你怎么处理的？？解决下，然后记住到文档里面"
created: 2026-07-15T03:48:42Z
updated: 2026-07-15T03:53:30Z
---

## Current Focus

hypothesis: 根因已修复并通过历史数据验证
test: 用约 10 小时前的真实 rollout 重扫并检查每条 observation
expecting: 所有可靠 rollout observation 的 lag_ms 均为 0
next_action: 等待用户重启应用后验收
reasoning_checkpoint: { hypothesis: "事件年龄被误当采集延迟", confirming_evidence: "019f63a5 lag_ms=4001752，等于 last_observed_at_ms-last_event_at_ms；0005 仅 UPDATE lag_ms=0", falsification_test: "修复后重扫历史会话仍产生百万毫秒 lag", fix_rationale: "rollout 本地读取没有可观测的上游传输开始时间，不能用业务事件时间计算采集延迟", blind_spots: "OTLP 批次延迟有独立口径，不应一并改动" }
tdd_checkpoint: null

## Symptoms

expected: 本地 rollout 成功读取后采集延迟接近 0，历史事件年龄不影响延迟
actual: 重扫后出现 8640192 ms，并随历史事件时间增长
errors: 无
reproduction: 清库重扫包含历史或长时间未追加的未完成 rollout
started: 曾出现并通过存量归零暂时隐藏，本次重扫复发

## Eliminated

- hypothesis: 前端重复计算延迟
  evidence: 前端直接展示后端 lagMs，数据库已保存百万毫秒值
  timestamp: 2026-07-15T03:48:42Z

## Evidence

- timestamp: 2026-07-15T03:48:42Z
  checked: 当前 catalog 与 rollout_source_health
  found: lag_ms 等于 last_observed_at_ms 减 last_event_at_ms
  implication: 后端把事件年龄持久化成采集延迟
- timestamp: 2026-07-15T03:48:42Z
  checked: 0005_reset_historical_lag.sql
  found: 旧修复仅将现有 lag_ms 更新为 0
  implication: 新 ingest 会再次写入错误值

## Resolution

root_cause: SourceHealthUpdate::for_event 和 persist_source_health 使用 observed_at_ms - occurred_at_ms，历史重扫时该差值是事件年龄而非采集延迟
fix: SourceHealthUpdate 不再以事件年龄构造 lag；writer 只持久化明确的 health.lag；0008 迁移归零错误存量；口径写入 AGENTS.md、PROJECT.md 和 ARCHITECTURE.md
verification: 真实历史 rollout 重扫的可靠 observation 全部 lag_ms=0；当前数据库副本执行迁移后 4 个 reliable session 全部为 0；rollout 10 tests、Clippy、frontend build 通过
files_changed: [backend/src/domain/source_health.rs, backend/src/store/writer.rs, backend/tests/rollout.rs, backend/migrations/0008_fix_rollout_lag_semantics.sql, AGENTS.md, .planning/PROJECT.md, .planning/research/ARCHITECTURE.md]
