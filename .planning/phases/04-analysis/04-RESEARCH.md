---
phase: 04-analysis
status: complete
---

# Phase 4 Research

- 现有 rollout 已保留 normalized lifecycle start/end 字段；OTLP evidence 已保留 exact duration 与匹配状态。
- 分析 projection 使用统一边界切分：先收集候选区间，再按相邻边界选择确定性优先级，最后补齐活动窗口内未覆盖区间为 unknown waiting。
- summary 按 stage 累计互斥片段；evidence 等级来自候选区间，unknown 不伪造 duration。
