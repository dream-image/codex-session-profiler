---
phase: 04-analysis
status: ready
---

# Phase 4 Context

- 五类阶段固定为 thinking、api_request、tool_call、waiting、output。
- exact OTLP duration 优先；rollout start/end 可作为 derived；无法覆盖的活动区间保持 unknown。
- 所有输出按边界切分为互斥墙钟片段，UI 不自行分类或计算。
- session summary 只使用活动 turn/证据窗口，不把 session 间空闲计入耗时。
- 未匹配 OTLP 不进入其他 session 的分析。
