# Requirements: Codex Session Profiler

**Defined:** 2026-07-14
**Core Value:** 用户可以准确看出一个 Codex session 的时间花在了哪些阶段。

## v1 Requirements

### Data Sources

- [x] **SRC-01**: 用户打开面板后可以自动发现本机 Codex Desktop 的活动与历史 session
- [x] **SRC-02**: 用户可以近实时看到 rollout 新事件，无需手动刷新或重新导入 session
- [x] **SRC-03**: 用户可以选择启用本地 OTLP 接收，以获得 API 请求和工具调用的精确耗时
- [x] **SRC-04**: 用户可以看到每个数据源的启用状态、采集延迟、断流和兼容性状态
- [x] **SRC-05**: 用户看到的 rollout 与 OTLP 数据只在身份明确匹配时合并，不确定事件不会错误归入其他 session

### Analysis

- [x] **ANLY-01**: 用户可以看到事件被自动划分为思考、API 请求、工具调用、等待和输出五类阶段
- [x] **ANLY-02**: 用户可以分辨每段耗时是实测、推导、估算还是未知
- [x] **ANLY-03**: 用户看到的阶段汇总采用互斥墙钟时间，重叠事件不会造成重复计时
- [x] **ANLY-04**: 用户看到的 session 耗时只累计活动 turn，不包含两次提问之间的空闲时间
- [x] **ANLY-05**: 用户可以定位耗时最长的阶段、API 请求、工具调用和未知区间
- [x] **ANLY-06**: 数据延迟、缺失、重建、未知 schema、时钟异常或来源离线时，用户会看到明确警告

### Live Dashboard

- [x] **LIVE-01**: 用户可以在多个 session 中选择目标，并看到 collecting、active、idle、completed、partial 或 offline 状态
- [x] **LIVE-02**: 用户可以通过实时更新时间线观察当前 turn 的阶段片段
- [x] **LIVE-03**: 用户可以缩放时间线、暂停或恢复自动跟随，并选择查看某个时间范围
- [x] **LIVE-04**: 用户可以查看片段类型、起止时间、耗时、状态、证据等级和数据来源
- [x] **LIVE-05**: 用户可以查看 session 与 turn 的阶段耗时、占比和瓶颈汇总

### History

- [x] **HIST-01**: 用户可以浏览本地历史 session，并重新打开完整的时间线与汇总
- [x] **HIST-02**: 应用重启后可以恢复采集进度，历史与实时事件不会重复
- [x] **HIST-03**: 用户可以删除单个 session 的分析记录或清空全部分析记录

### Privacy

- [x] **PRIV-01**: 用户的提示词、reasoning、代码、diff、命令参数和工具输出正文不会进入队列、日志、数据库或浏览器响应
- [x] **PRIV-02**: 后端和 OTLP 接收器仅监听本机回环地址，远程设备无法访问面板或提交遥测

## v2 Requirements

### Comparison

- **COMP-01**: 用户可以比较两个 session 的阶段耗时和瓶颈差异
- **COMP-02**: 用户可以按 Codex 版本或模型观察历史耗时变化

### Advanced Analysis

- **ADV-01**: 用户可以查看 subagent 父子泳道及并行墙钟时间
- **ADV-02**: 用户可以叠加 token 用量
- **ADV-03**: 用户可以导出不含敏感正文的分析数据

## Out of Scope

| Feature | Reason |
|---------|--------|
| Codex CLI 与 IDE 支持 | 首版只验证 Codex Desktop |
| Windows 与 Linux 支持 | 首版目标环境为 macOS |
| 自定义阶段规则 | 首版使用内置五阶段分类 |
| 云同步、账户和团队协作 | 数据保持本地，避免扩大隐私与部署范围 |
| 原始 chain-of-thought 展示 | 不需要且可能不可用或包含敏感信息 |
| Codex++ 注入或私有 Desktop 协议接管 | 更新兼容性与安全风险过高 |
| 成本账单 | 当前核心问题是时间分析，不是费用分析 |

## Traceability

| Requirement | Phase | Status |
|-------------|-------|--------|
| SRC-01 | Phase 1 | Complete |
| SRC-02 | Phase 2 | Complete |
| SRC-03 | Phase 3 | Complete |
| SRC-04 | Phase 2 | Complete |
| SRC-05 | Phase 3 | Complete |
| ANLY-01 | Phase 4 | Complete |
| ANLY-02 | Phase 4 | Complete |
| ANLY-03 | Phase 4 | Complete |
| ANLY-04 | Phase 4 | Complete |
| ANLY-05 | Phase 4 | Complete |
| ANLY-06 | Phase 2 | Complete |
| LIVE-01 | Phase 2 | Complete |
| LIVE-02 | Phase 5 | Complete |
| LIVE-03 | Phase 5 | Complete |
| LIVE-04 | Phase 5 | Complete |
| LIVE-05 | Phase 4 | Complete |
| HIST-01 | Phase 5 | Complete |
| HIST-02 | Phase 2 | Complete |
| HIST-03 | Phase 1 | Complete |
| PRIV-01 | Phase 1 | Complete |
| PRIV-02 | Phase 1 | Complete |

**Coverage:**

- v1 requirements: 21 total
- Mapped to phases: 21
- Unmapped: 0

---
*Requirements defined: 2026-07-14*
*Last updated: 2026-07-15 after Phase 5 completion*
