# Phase 1: 安全 Session 目录 - Context

**Gathered:** 2026-07-14
**Status:** Ready for planning

<domain>
## Phase Boundary

本阶段交付首个可运行的本地 Web 应用：安全发现 Codex Desktop 的活动与历史 session，以脱敏目录展示，并允许删除单条或清空全部分析记录。实时 rollout tail、来源健康、OTLP、阶段分类和时间线属于后续阶段。

</domain>

<decisions>
## Implementation Decisions

### Session 列表信息
- **D-01:** 每条 session 显示标题、创建时间、最近活动时间和短 session ID；不显示完整 ID 或工作区目录。
- **D-02:** 活动 session 置顶，其余按最近活动时间倒序。
- **D-03:** session 标题是隐私 allowlist 中唯一获准保存的内容型字段；允许持久化和显示，但不得保存完整提示词或从标题反推出、返回完整提示词。
- **D-04:** 无可用标题时退化为日期时间加短 session ID，列表不能依赖标题存在。

### 首次扫描与空状态
- **D-05:** 启动后自动在后台扫描，面板立即显示扫描进度，不要求用户手动触发。
- **D-06:** 数据目录优先使用 `CODEX_HOME`，未设置时使用 `~/.codex`；界面显示实际解析后的扫描路径。
- **D-07:** 扫描结果增量进入列表，并持续显示已发现 session 数量，不等待全量扫描结束。
- **D-08:** 空状态必须区分目录不存在、暂无 session、无权限和格式不兼容，并给出对应处理方式。

### 删除与清空
- **D-09:** 删除单条记录前弹出确认框，明确显示 session 标题和短 ID；确认后永久删除 Profiler 的分析记录，绝不删除 Codex 原始 session 文件。
- **D-10:** 已删除 session 保持隐藏并记录忽略标记，只有用户主动重新导入时才再次出现。
- **D-11:** 清空全部前显示受影响记录数量，并要求用户输入“清空”后执行。
- **D-12:** 清空全部后为当时已知的所有源 session 保留忽略标记，后续扫描不得自动重新导入它们。

### 启动、分发与本地数据
- **D-13:** 用户通过单个命令启动应用；服务启动后自动打开默认浏览器。
- **D-14:** 发布版将 Rust 服务与前端静态资源目录分开分发，不把前端资源嵌入 Rust 可执行文件。
- **D-15:** 数据库、忽略标记和应用状态保存在 `~/Library/Application Support/Codex Session Profiler/`。
- **D-16:** 默认端口占用时自动选择下一个可用端口，并打开实际地址。

### the agent's Discretion
- 具体视觉样式、加载动画形式和状态文案细节。
- 默认起始端口、短 ID 长度及时间显示格式。
- 在不违反架构与隐私约束的前提下，标题字段的安全解析细节、数据库 schema 和内部事务实现。

</decisions>

<canonical_refs>
## Canonical References

**Downstream agents MUST read these before planning or implementing.**

### Project scope and architecture
- `.planning/PROJECT.md` — 技术栈、脚手架、隐私、本地运行与渐进式架构约束。
- `.planning/ROADMAP.md` — Phase 1 边界、架构主线、需求映射和成功标准。
- `.planning/REQUIREMENTS.md` — Phase 1 的 `SRC-01`、`HIST-03`、`PRIV-01`、`PRIV-02` 验收范围。
- `.planning/research/SUMMARY.md` — 数据源、隐私 allowlist、标准事件、单写存储、投影与 API 边界研究结论。

No external specs — requirements fully captured in the references and decisions above.

</canonical_refs>

<code_context>
## Existing Code Insights

### Reusable Assets
- 当前没有实现代码或 UI 组件可复用；仓库只有规划文件与 `AGENTS.md`。

### Established Patterns
- 后端必须使用 `cargo new --bin backend` 创建。
- 前端必须先核验 current release，再使用获批的精确 `npm create vite@9.1.1 frontend -- --template react-ts` 创建；禁止手写 scaffold 或直接执行未固定的 `@latest`。
- 数据流必须保持 `SourceAdapter → PrivacyProjector → NormalizedEvent → SingleWriterStore → Projection → Versioned API → React` 单向边界。

### Integration Points
- Phase 1 将首次创建 `backend/` 与 `frontend/`，并建立后续 source adapter、projection 和 UI 增量扩展点。
- Rust 服务负责 loopback API、SQLite 和静态资源目录服务；React 只消费版本化 API，不解析 Codex 原始事件。

</code_context>

<specifics>
## Specific Ideas

- Session 标题需要可读，但完整提示词必须保持零持久化；标题应作为显式、最小化的 allowlist 例外。
- 删除是 Profiler 内的“删除并忽略”，不能触碰 Codex 源文件，也不能在下次自动扫描时悄悄恢复。
- 发布物保持 Rust 服务与前端静态目录分离。

</specifics>

<deferred>
## Deferred Ideas

None — discussion stayed within phase scope.

</deferred>

---

*Phase: 1-安全 Session 目录*
*Context gathered: 2026-07-14*
