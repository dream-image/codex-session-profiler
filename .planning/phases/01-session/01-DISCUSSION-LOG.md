# Phase 1: 安全 Session 目录 - Discussion Log

> **Audit trail only.** Do not use as input to planning, research, or execution agents.
> Decisions are captured in CONTEXT.md — this log preserves the alternatives considered.

**Date:** 2026-07-14
**Phase:** 1-安全 Session 目录
**Areas discussed:** Session 列表信息、首次扫描与空状态、删除与清空、启动与数据位置

---

## Session 列表信息

| Decision | Options considered | Selected |
|----------|--------------------|----------|
| 主标识 | 日期时间 + 短 ID；工作区 + 时间；完整 ID | 日期时间 + 短 ID，并增加标题 |
| 标题隐私 | 保存标题；仅内存显示；无标题时退化 | 保存并显示标题，不保存完整提示词 |
| 辅助信息 | 标题/创建/最近活动/短 ID；增加工作区；最简信息 | 标题、创建时间、最近活动时间、短 ID |
| 排序 | 活动置顶；创建时间倒序；日期分组 | 活动置顶，其余按最近活动时间倒序 |

## 首次扫描与空状态

| Decision | Options considered | Selected |
|----------|--------------------|----------|
| 扫描触发 | 自动后台；完成后展示；手动开始 | 自动后台扫描并显示进度 |
| 数据目录 | `CODEX_HOME` 后备 `~/.codex`；固定目录；首次选择 | `CODEX_HOME` 后备 `~/.codex` |
| 大量历史 | 增量展示；完成后展示；只取最近 30 条 | 增量展示并显示数量 |
| 空状态 | 分原因提示；统一提示；只显示路径 | 分原因提示并给处理方式 |

## 删除与清空

| Decision | Options considered | Selected |
|----------|--------------------|----------|
| 单条删除 | 弹窗；列表二次点击；直接删除 | 弹窗显示标题与短 ID 后确认 |
| 再次扫描 | 保持隐藏；自动出现；本次隐藏 | 保持隐藏直到主动重新导入 |
| 全部清空 | 输入“清空”；普通确认；直接清空 | 显示数量并输入“清空” |
| 清空后来源 | 保留忽略标记；重新导入；重置设置 | 为全部已知 session 保留忽略标记 |

## 启动与数据位置

| Decision | Options considered | Selected |
|----------|--------------------|----------|
| 启动体验 | 单命令自动开浏览器；单命令只显示地址；分别启动 | 单命令并自动打开浏览器 |
| 发布分发 | 单文件内置前端；服务与静态目录分开；仅源码运行 | Rust 服务与前端静态目录分开 |
| 数据位置 | macOS Application Support；项目 `.data`；启动时选择 | macOS Application Support |
| 端口冲突 | 下一可用端口；启动失败；随机端口 | 自动选择下一可用端口 |

## the agent's Discretion

- 视觉样式、加载动画、默认端口、短 ID 长度、时间格式和内部实现细节。

## Deferred Ideas

None.
