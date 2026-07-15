---
quick_id: 260715-kmm
status: planned
description: 编写项目介绍和 Markdown 文档
files_modified:
  - README.md
must_haves:
  truths:
    - GitHub 访客可以从中文 README 准确理解项目用途、现有能力、本地隐私边界和数据流。
    - 开发者可以按 README 中的前置条件与命令在仓库根目录启动当前实现。
    - README 不包含仓库尚未提供的安装包、发布、部署或平台兼容承诺。
  artifacts:
    - path: README.md
      provides: 中文 GitHub 项目介绍与本地开发入口
  key_links:
    - from: README.md
      to: scripts/run-local
      via: 本地启动命令与实际构建、Cargo 启动流程一致
    - from: README.md
      to: backend/src/app.rs
      via: 架构、loopback 服务、rollout 与 OTLP 数据流描述一致
    - from: README.md
      to: frontend/src/App.tsx
      via: 功能与隐私说明和当前界面能力一致
---

# 编写中文项目 README

## Task 1: 创建基于当前仓库事实的 GitHub 项目介绍

- files: `README.md`
- read_first: `.planning/PROJECT.md`, `AGENTS.md`, `package.json`, `backend/Cargo.toml`, `frontend/package.json`, `scripts/run-local`, `backend/src/config.rs`, `backend/src/app.rs`, `backend/src/api/mod.rs`, `backend/src/otlp_config.rs`, `backend/src/source/codex_catalog.rs`, `frontend/src/App.tsx`, `frontend/src/components/CatalogStatus.tsx`, `frontend/src/components/SessionAnalysisPanel.tsx`, `frontend/src/hooks/catalogPolling.ts`
- action: 在仓库根目录创建中文 `README.md`，作为 GitHub 首页介绍。以“用户可以准确看出一个 Codex session 的时间花在了哪些阶段”为核心价值，按清晰且克制的顺序覆盖：项目简介；当前已实现功能；隐私与本地数据边界；rollout JSONL/压缩归档与可选 OTLP 到隐私过滤、SQLite、Axum loopback API、React 轮询面板的数据流；Rust/Tokio/Axum/SQLx/SQLite 与 React/TypeScript/Vite 技术栈；macOS、Codex Desktop、Rust/Cargo 1.96+、满足 Vite 8 要求的 Node.js/npm 前置条件；从仓库根目录执行 `npm --prefix frontend ci` 后运行 `npm start` 的本地启动流程；根与前端 `package.json` 已声明的命令；`backend/`、`frontend/`、`scripts/`、`.planning/` 项目结构。功能描述只写当前代码可证实的能力，包括五阶段汇总、证据精度、交互时间线、来源健康、OTLP 精确增强、记录删除/清空/恢复且不删除 Codex 原始 Session 文件。明确服务只绑定 `127.0.0.1`、数据保存在本机、默认不存储提示词和工具输出正文；说明启用 OTLP 会原子更新 `~/.codex/config.toml`、保持 `log_user_prompt = false`，并需重启 Codex Desktop。保留 rollout 延迟与 OTLP 批次延迟的独立口径，不把历史事件年龄描述为采集延迟。可用简洁 Mermaid 图表达数据流。不要添加徽章、截图占位、许可证、二进制安装、发布、部署、跨平台或尚未实现的 WebSocket 声明，也不要修改 README 之外的文件。
- verify: `test -s README.md && for heading in '# Codex Session Profiler' '## 功能' '## 隐私与数据边界' '## 架构' '## 技术栈' '## 环境要求' '## 本地运行' '## 可用命令' '## 项目结构'; do rg -Fq "$heading" README.md || exit 1; done && rg -Fq 'npm --prefix frontend ci' README.md && rg -Fq 'npm start' README.md && git diff --check -- README.md`
- done: 根目录存在结构完整、可直接作为 GitHub 项目首页的中文 README；要求内容均有当前仓库依据，启动命令与脚本一致，且唯一产品文件变更为 `README.md`。

## Source Audit

| Source | ID | Item | Task | Status |
|---|---|---|---|---|
| GOAL | — | 编写项目介绍和 Markdown 文档 | 1 | COVERED |
| REQ | — | 单一中文根 README，覆盖指定仓库事实且不虚构发布能力 | 1 | COVERED |
| RESEARCH | N/A | 本 quick task 未生成研究文档；当前仓库源码与清单是事实来源 | 1 | COVERED |
| CONTEXT | N/A | 本 quick task 未生成 CONTEXT.md；调用约束已全部写入 Task 1 | 1 | COVERED |

<threat_model>

## Trust Boundaries

本任务只新增文档，不改变运行时信任边界。

## STRIDE Threat Register

| Threat ID | Category | Component | Severity | Disposition | Mitigation Plan |
|---|---|---|---|---|---|
| T-260715-kmm-01 | Information Disclosure | README 示例与路径 | low | mitigate | 仅使用通用路径、命令和允许公开的性能元数据，不写入真实 Session 内容、提示词、工具输出或令牌。 |

</threat_model>
