# Codex Session Profiler

Codex Session Profiler 是面向 macOS Codex Desktop 的本地性能分析工具。它读取本机 Codex Session 事件，把一次 Session 的活动归类为思考、API 请求、工具调用、等待和输出，并通过本地 Web 面板展示耗时分布与时间线。

核心目标是：让用户准确看出一个 Codex Session 的时间花在了哪些阶段。

## 预览

![Codex Session Profiler 界面预览](assets/preview.png)

## 功能

- 读取 `$CODEX_HOME/sessions` 中的活跃 rollout JSONL，以及 `archived_sessions` 中的 JSONL 和 `.jsonl.zst` 归档。
- 汇总思考、API 请求、工具调用、等待、输出五类阶段的耗时、占比、活动总时长和最慢阶段。
- 标注阶段证据精度：`exact`（实测）、`derived`（推导）、`estimated`（估算）和 `unknown`（未知）。没有可靠证据的区间不会伪装成精确数据。
- 提供可选择片段、缩放、跟随和范围拖动的交互时间线，并显示片段来源、精度和耗时。
- 展示扫描进度、rollout 可读性、来源健康、兼容告警和采集状态。
- 可选接收 Codex OTLP/HTTP 日志，以白名单耗时元数据精确增强 API 请求和工具调用阶段，并显示批次、匹配、拒绝和接收状态。
- 支持删除单条记录、清空全部记录和恢复已忽略记录。这些操作只影响 Profiler 自己的本地数据，不删除 Codex 原始 Session 文件。
- React 面板轮询本地 API，持续显示已经提交的最新快照；刷新失败时保留上一次已提交数据并自动重试。

## 隐私与数据边界

- 后端只绑定 `127.0.0.1`，不会监听局域网或公网地址。
- Session 性能元数据和 Profiler SQLite 数据库保存在本机。
- 默认不存储提示词、工具输入或工具输出正文；rollout 与 OTLP 内容会先经过隐私过滤，只保留分析所需的标识、类型、时间、状态、耗时和精度等白名单元数据。
- Profiler 只读 Codex rollout 文件。删除或清空 Profiler 记录不会修改这些原始文件，恢复操作会从原始数据重新扫描。
- 启用 OTLP 时，Profiler 会原子更新 `~/.codex/config.toml` 中的 `[otel]` 配置，保持 `log_user_prompt = false`，并把 exporter 指向本机 `/v1/logs`。配置后需要重启 Codex Desktop 才会生效。
- rollout 采集延迟只表示本机观察到事件到本地提交的耗时，历史事件的年龄不会被当作采集延迟。OTLP 最近批次延迟采用独立的接收口径，不与 rollout 延迟混算。

## 架构

```mermaid
flowchart LR
    A["Codex Desktop"] --> B["rollout JSONL"]
    A --> C["压缩归档 .jsonl.zst"]
    A -. "可选 OTLP/HTTP" .-> D["127.0.0.1 /v1/logs"]
    B --> E["rollout 增量采集与周期校验"]
    C --> E
    D --> F["OTLP 接收与关联"]
    E --> G["隐私过滤与标准化事件"]
    F --> G
    G --> H["SQLite 单写入与阶段投影"]
    H --> I["Axum loopback API"]
    I --> J["React 轮询面板"]
```

rollout 是默认数据源。文件系统通知负责及时唤醒采集，周期扫描负责补漏、发现新文件和处理归档；活跃文件按游标增量读取，压缩归档顺序解压。OTLP 是可选精确增强源，迟到的证据会更新已有阶段，而不是重复创建阶段。

## 技术栈

| 层级 | 技术 |
| --- | --- |
| 本地采集与 API | Rust 1.96+、Tokio、Axum |
| 数据与投影 | SQLite、SQLx |
| 文件采集 | notify、zstd |
| OTLP | OpenTelemetry Proto、prost |
| Web 面板 | React 19、TypeScript 6、Vite 8 |

## 环境要求

- macOS
- Codex Desktop，且本机存在可读取的 Codex 数据目录；默认使用 `~/.codex`，也支持 `CODEX_HOME`
- Rust 与 Cargo 1.96+
- 满足 Vite 8 要求的 Node.js：20.19+ 或 22.12+
- npm

## 本地运行

在仓库根目录执行：

```bash
npm --prefix frontend ci
npm start
```

`npm start` 会先构建前端，再通过 `cargo run --locked` 启动后端。服务默认打开 `http://127.0.0.1:4767/`；端口被占用时会继续尝试后续端口，并自动打开系统浏览器。

如需 OTLP 精确增强，在面板的“数据源与精确增强”区域启用 OTLP，然后重启 Codex Desktop。

## 可用命令

| 命令 | 作用 |
| --- | --- |
| `npm start` | 构建前端并启动本地 Profiler |
| `npm --prefix frontend run dev` | 启动 Vite 前端开发服务器 |
| `npm --prefix frontend run build` | 执行 TypeScript 检查并构建前端 |
| `npm --prefix frontend run lint` | 使用 Oxlint 检查前端代码 |
| `npm --prefix frontend run preview` | 预览已构建的前端资源 |

## 项目结构

```text
backend/    Rust 采集器、隐私过滤、SQLite 存储、阶段投影与 Axum API
frontend/   React/TypeScript 本地分析面板
scripts/    仓库级本地运行脚本
.planning/  项目规划、阶段方案与执行记录
```
