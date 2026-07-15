---
phase: 6
slug: otlp
status: ready
---

# Phase 6 Context

## Objective

完成 Codex Desktop → loopback OTLP → SQLite 精确证据 → Session 分析面板的真实闭环。

现有 Phase 3 只完成了本地接收器和投影骨架：前端按钮能切换接收状态，但没有把 Codex exporter 指向接收端点；`/v1/logs` 还要求浏览器专用的进程 mutation token，Codex exporter 不会携带它，因此真实 OTLP 不会被接受。

## Locked decisions

- profiler 不自动改写 `~/.codex/config.toml`。前端展示实际端点和可复制的 user-level `[otel]` 配置片段，用户修改后重启 Codex Desktop。
- `/v1/logs` 不使用浏览器 mutation token。安全边界由 `127.0.0.1` 监听、Host 校验、请求体上限和 metadata allowlist 组成；删除、清空、恢复、启停 OTLP 等 profiler API 仍使用现有 mutation token。
- 只保留 event name、可验证的 session/conversation/turn/item/call identity、tool name、success/status、duration 和时间戳。OTLP body、prompt、reasoning、tool arguments、tool output 和未知属性不进入日志、队列、SQLite 或 API。
- 以 Codex 当前 exporter 的 `codex.api_request` 和 `codex.tool_result` 作为精确阶段来源；`codex.sse_event` 可接收但没有 duration 时不生成精确分析片段。未知事件跳过。
- 身份必须明确匹配。缺失、跨 session 或不确定的 OTLP 证据保持 unmatched/ambiguous，不得改变其他 session 的分析；迟到和重复批次保持幂等。

## Out of scope

- 自动编辑或回滚 Codex 用户配置。
- 远程 OTLP、完整 Collector、app-server 旁路监听和原始 telemetry 查看器。

## Acceptance

1. 面板显示当前 `/v1/logs` 端点和可用的 Codex 配置片段，启用后真实 exporter 可以在不携带浏览器 token 的情况下提交 loopback OTLP。
2. 使用真实 Codex event shape 提交 `codex.api_request` 或 `codex.tool_result` 后，状态中的 received/matched 增加，匹配 Session 的分析出现 `exact / otlp` 片段和正确 duration。
3. 关闭接收器、错误 Host、超大或非 allowlist payload 均不会写入业务数据；rollout-only 分析仍可用。
4. 选择 Session 后，分析面板紧跟该卡片显示；OTLP 到达后 revision 刷新，用户无需整页刷新即可看到精确数据。
