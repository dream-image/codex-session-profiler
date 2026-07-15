# Codex Session Profiler

## What This Is

一个面向 Codex Desktop 用户的本地性能分析工具。它实时采集单个 Codex session 的运行事件，在本地 Web 面板中展示思考、API 请求、工具调用、等待和输出等阶段的耗时，并保留历史记录。

## Core Value

用户可以准确看出一个 Codex session 的时间花在了哪些阶段。

## Requirements

### Validated

(None yet — ship to validate)

### Active

- [ ] 实时采集 Codex Desktop session 的运行事件
- [ ] 自动把事件归类为思考、API 请求、工具调用、等待和输出阶段
- [ ] 在本地 Web 面板中展示 session 时间线与阶段耗时汇总
- [ ] 保存历史 session 并支持回看

### Out of Scope

- Codex CLI 支持 — 首版只支持 Codex Desktop
- 云端同步与多人协作 — 数据仅保存在本机
- 自定义阶段规则 — 首版使用内置自动分类
- Codex++ 内嵌界面 — 首版采用独立本地 Web 面板

## Context

Codex Desktop 当前没有直接展示 session 各阶段耗时的内置面板。Codex 可通过本地 session 数据、日志或 OpenTelemetry 事件提供运行信息；实现阶段需要确认 Desktop 当前可稳定获取的事件源以及事件时间戳精度。

## Constraints

- **技术栈**: Rust 后端与 React 前端 — 用户指定
- **工程初始化**: React 前端必须使用对应脚手架，Rust 后端必须使用 Cargo 命令创建 — 禁止手动搭建工程结构
- **架构演进**: 采用垂直 MVP 交付，但首阶段必须建立可扩展的事件模型、采集适配器、存储、投影和 API 边界 — 后续功能应增量扩展，避免大规模返工
- **运行方式**: 完全本地运行 — 避免 session 内容离开设备
- **兼容范围**: 首版仅支持 macOS 上的 Codex Desktop — 当前目标环境
- **数据安全**: 默认不存储提示词和工具输出正文 — 只保留性能分析所需元数据

## Key Decisions

| Decision | Rationale | Outcome |
|----------|-----------|---------|
| 使用独立本地 Web 面板 | 开发和维护成本低于修改 Codex Desktop | — Pending |
| 实时更新并保留历史 | 同时满足执行观察与事后分析 | — Pending |
| 自动划分五类阶段 | 首版无需用户维护规则 | — Pending |
| Rust 后端 + React 前端 | 用户指定，兼顾本地采集能力与可视化开发效率 | — Pending |
| 垂直 MVP + 稳定架构边界 | 每阶段可运行，同时避免后续需求推翻前序实现 | — Pending |
| rollout 延迟不使用事件时间 | 历史事件年龄不是采集延迟；只计算本机观察到提交的耗时 | Implemented |

## Evolution

This document evolves at phase transitions and milestone boundaries.

**After each phase transition**:
1. Requirements invalidated? → Move to Out of Scope with reason
2. Requirements validated? → Move to Validated with phase reference
3. New requirements emerged? → Add to Active
4. Decisions to log? → Add to Key Decisions
5. "What This Is" still accurate? → Update if drifted

**After each milestone**:
1. Full review of all sections
2. Core Value check — still the right priority?
3. Audit Out of Scope — reasons still valid?
4. Update Context with current state

---
*Last updated: 2026-07-14 after initialization*
