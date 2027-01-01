# 技术设计文档 —— SpecPilot（个人研发工作台）

> 产生于阶段 2（角色：架构师），套用 02-design-template.md。唯一需求来源：docs/01-srs.md（12 FR、67 AC、8 NFR）；项目约束：docs/00-constitution.md。标识符为英文、说明为中文；所有"待核实"的事实集中在 11.2 清单，正文只写已核实或已决策的内容。对 SRS 4.3 流水线契约的扩展全部在 11.1 登记。本文档是 `docs/` 产物链的一环，与代码同步演进。

## 1. 技术选型

### 1.1 选型总表

| 层面 | 选择 | 理由 |
|------|------|------|
| 语言/框架 | Tauri 2.13（Rust 后端 + 系统 WebView）、React 19 + TypeScript 5 + Vite 8 | constitution 指定；同一源码构建 macOS 与 Windows；系统 WebView 免打包浏览器内核 |
| 后端结构 | 单 crate `src-tauri`，tokio 1.55 多线程运行时，按模块目录分层 | 单机桌面应用并发量小；单 crate 省去工作区拆分与跨 crate 循环依赖治理 |
| 数据库 | SQLite（rusqlite 0.44，`bundled` 特性，WAL 模式，连接由单一 DB 线程持有） | 零服务、单文件、可查询；bundled 让 Windows 免装 SQLite；`Connection` 非 `Sync`，用专用线程 + mpsc 串行访问并设 `busy_timeout`（6.3，评审 P1-4），不引入异步数据库库 |
| 前端状态 | zustand 5（8 个 store 切片，见 4.2） | 轻量、无样板代码；流式事件批处理在 store 层集中实现 |
| 编辑器与终端 | CodeMirror 6、xterm.js 5 | constitution 指定 |
| Agent 接入 | 本机 `claude` / `codex` / `dsh`（DeepSeek Harness）子进程，以 CLI 结构化输出流为唯一协议 | 不内置模型、不直连 API、不保存凭证 |
| Git 操作 | shell out 到 `git` CLI（不引入 git2） | 外部依赖仅 git；避免 libgit2 在 Windows 的构建差异与凭据行为差异 |
| 进程树管理 | process-wrap 11（Unix 进程组 + Windows Job Object） | 一套 API 覆盖两平台"杀整棵进程树"，`kill-on-drop` 作崩溃兜底 |
| pty | portable-pty 0.9 | macOS 与 Windows ConPTY 统一 API |
| 包管理器 | npm | 本机无 pnpm/yarn |

### 1.2 Rust 依赖（版本为 crates.io 最新稳定版，2027-01-01 核实）

| crate | 版本 | 用途 | 选择理由 |
|--------|------|------|----------|
| tauri / tauri-build | 2.13 / 2.8 | 桌面壳、command 与 event IPC | 指定 |
| tauri-plugin-dialog | 2.9 | 选择项目目录 | 原生目录选择器，不自写平台对话框 |
| tauri-plugin-opener | 2.7 | 打开安装指引链接 | 不自写平台 opener |
| tokio | 1.55 | 运行时、process、sync、time | 指定 |
| serde / serde_json | 1.0 | DTO 序列化、CLI JSONL 解析 | 事实标准 |
| rusqlite | 0.44 | SQLite（`bundled`） | 见 1.1 |
| toml | 1.x | 流水线定义解析与序列化，错误带 span | 见 VA-10 |
| notify | 9.0 | 文件监听（FSEvents / ReadDirectoryChangesW） | 成熟；debounce 自写 200ms |
| ignore | 0.4 | .gitignore 感知遍历（ripgrep 同源） | 1 万文件级性能有保证 |
| portable-pty | 0.9 | 终端 pty | 跨平台 |
| process-wrap | 11.1 | 用进程组 / Job Object 包装 tokio Command | 杀进程树 |
| which | 8.0 | 可执行文件查找；Windows 自动展开 PATHEXT（已核实源码） | CLI 发现 |
| regex | 1.13 | 门禁与事件文本匹配 | 标准 |
| async-trait | 0.1 | `AgentAdapter` 的 async 方法 | dyn 兼容 |
| thiserror | 2.0 | `AppError` | 标准 |
| uuid | 1.30 | 会话 id（v4） | Claude `--session-id` 要求 UUID |
| chrono | 0.4 | 时间戳、tag 日期 | 标准 |
| tracing | 0.1 | 结构化日志 + 脱敏层 | Tauri 生态标准 |
| windows-sys | 0.101（仅 Windows 目标） | 为 pty 子进程创建 `KILL_ON_JOB_CLOSE` 的 Job Object（4.9.5） | 约 30 行 FFI，避免为此引入更大封装 |
| tempfile | 3.27（dev） | 单测临时目录 | 标准 |

不引入：git2、ORM、i18n 库、前端路由库、Mermaid 渲染、shiki、Redux、fuse.js。

### 1.3 前端依赖（npm 当前最新，2027-01-01 查询）

| 包 | 版本 | 用途 |
|----|------|------|
| react / react-dom | 19.3 | UI |
| @tauri-apps/api、@tauri-apps/cli（dev） | 2.13 | IPC、构建 |
| @tauri-apps/plugin-dialog、plugin-opener | 2.9 / 2.7 | 目录选择、外链 |
| zustand | 5.1 | 状态 |
| @codemirror/state、view、language、commands、search、autocomplete | 6.x | 编辑器核心 |
| @codemirror/lang-javascript、lang-rust、lang-python、lang-json、lang-markdown、lang-html、lang-css | 6.x | ts / tsx / js / rs / py / md / json / html / css |
| @codemirror/legacy-modes | 6.5 | toml、yaml、shell |
| xterm、@xterm/addon-fit | 5.3 / 0.11 | 终端 |
| react-markdown、remark-gfm、rehype-highlight、highlight.js | 10.1 / 4.0 / 7.0 / 11.13 | Markdown、表格、代码高亮 |
| @tanstack/react-virtual | 3.15 | 文件树与消息列表虚拟化 |
| vitest、@testing-library/react、@testing-library/jest-dom、jsdom | 5.1 / 16.3 / 8.0 / 31.3 | 前端单测 |
| typescript、vite、@vitejs/plugin-react、eslint、typescript-eslint | 7.1 / 8.4 / 6.4 / 10.17 / 8.79 | 工具链 |

模糊搜索（快速打开、`@` 补全）自写 60 行子序列匹配（`src/lib/fuzzy.ts`），不引入第三方库。

### 1.4 测试与工具链

- Rust：`cargo fmt --check`、`cargo clippy -- -D warnings`、`cargo test`、`cargo llvm-cov`（本地覆盖率）。
- 前端：`npm run lint`（eslint）、`npm run typecheck`（tsc --noEmit）、`npm test`（vitest）、`vitest --coverage`。
- CI：GitHub Actions `macos-latest` + `windows-latest` 矩阵跑以上命令并做 `tauri build` 冒烟（不签名）；矩阵额外 checkout 公开的 skill 仓库并设置 `SPECPILOT_SKILL_DIR`，让 AC-8.13 对齐测试在 CI 真实执行（4.5.4，评审 P2-13）；进程树与 pty 清理测试分 `#[cfg(unix)]` 与 `#[cfg(windows)]` 两套，矩阵两边都跑（评审 P2-15）。

## 2. 系统架构图

```mermaid
flowchart TB
    subgraph WEB["WebView 前端（React + TypeScript）"]
        direction TB
        V["视图层 Views：欢迎页 / 工作台 / 设置页"]
        ST["Store 层（zustand）：project / agent / chat / run / workspace / git / settings / ui"]
        LIB["lib/ipc.ts、lib/events.ts：invoke 封装、事件订阅、33ms 批处理"]
        V --> ST
        ST --> LIB
    end
    subgraph RUST["Rust 后端（src-tauri，单 crate）"]
        direction TB
        CMDS["cmd/*：Tauri commands（入参校验、DTO 转换）"]
        EMIT["events.rs：统一事件发射（带 seq 与 run_id）"]
        subgraph CORE["领域服务层"]
            direction LR
            AG["agent：AgentAdapter / 事件解析 / 进程管理"]
            PE["pipeline：定义 / 模板 / 引擎 / 提示词"]
            GT["gate：门禁与 06 报告解析"]
            SK["skill：源管理 / 运行期快照"]
            SC["scheduler：并发调度"]
            WS["workspace：文件树 / 读写 / 监听"]
            CM["commands：命令运行器 / 项目命令探测"]
            GX["gitx：git 封装 / worktree"]
            TM["terminal：pty 会话"]
            DB["store：SQLite（DB 线程）"]
            PL["platform：路径规范化 / 换行 / 进程树 / CLI 发现 / 沙箱能力"]
            RD["redact：脱敏层（所有落盘 sink 共用）"]
        end
        CMDS --> CORE
        CORE --> EMIT
        AGENT --> RD
        CM --> RD
        DB --> RD
    end
    LIB -- "invoke（command）" --> CMDS
    EMIT -- "emit（event）" --> LIB
    AG -- "子进程 stream-json / JSONL" --> CLI["claude / codex / dsh CLI"]
    SK -- "git clone / fetch" --> MIR["Gitee / GitHub 镜像"]
    GX -- "git 命令" --> GIT["git CLI"]
    WS -- "读写 / 监听" --> FS["项目目录或 worktree"]
    TM -- "pty" --> SH["默认 shell"]
    DB --> DBF[("specpilot.db")]
```

分层规则：前端只经 `lib/ipc.ts` 调 command、只经 `lib/events.ts` 订阅事件；`cmd/*` 只做入参校验与 DTO 转换，业务全部在领域服务层；流式输出一律走 event，command 返回值只回"已受理"或同步结果。

## 3. 模块划分

### 3.1 模块表

| 模块（src-tauri/src/） | 职责 | 对应需求 |
|------|------|----------|
| `error.rs` | `AppError` 与错误码表（可序列化） | 全部 |
| `events.rs` | 统一事件发射（命名、载荷、seq） | FR-3、FR-8、FR-11 |
| `app_state.rs` | 服务装配、启动恢复、退出清理 | FR-8、NFR-4 |
| `platform/` | 路径规范化与边界（含 Windows 规则 4.9.6）、换行、环境变量策略、进程树、shell 选择、CLI 发现、沙箱能力矩阵（4.3.6） | FR-2、NFR-1、NFR-3 |
| `agent/` | `AgentAdapter` trait、claude / codex / dsh（`dsh.rs`）适配与按 agent 分派的 `Parser`、`AgentEvent` 解析、spawn / resume / cancel、登录态探测（`login.rs`） | FR-2、FR-3、FR-8 |
| `pipeline/` | 定义类型与校验、模板渲染、提示词组装与输入清单、状态块解析、引擎（RunActor）、内置定义 | FR-8、FR-9 |
| `gate/` | Markdown 结构解析、声明式门禁评估、06 报告解析与 BLOCKED 回写 | FR-8、FR-9、FR-11 |
| `commands/` | 命令运行器（流式、退出码、超时）、项目命令探测 | FR-8、FR-9、FR-11 |
| `workspace/` | 文件树索引、读写（边界 / 大小 / 二进制）、监听 | FR-4 |
| `gitx/` | git CLI 封装（status / diff / commit / discard / init / merge / tag）、worktree 管理 | FR-5、FR-8、FR-10 |
| `terminal/` | pty 会话（打开 / 写入 / 缩放 / 清理） | FR-6 |
| `skill/` | 镜像拉取与兜底、更新检查、本地目录校验、运行期快照 | FR-7 |
| `scheduler/` | 并发许可、运行注册表、取消传播 | FR-10 |
| `store/` | SQLite 迁移、DB 线程（串行访问）、DAO、启动恢复（运行与对话） | FR-1、FR-3、FR-8、FR-12 |
| `cmd/` | Tauri commands：projects / agents / chat / skill / pipelines / runs / workspace / git / terminal / settings | 全部接口 |
| `redact.rs` | 脱敏层 `Redactor`：日志、事件入库、工具输出等所有落盘 sink 共用（8.3） | NFR-3 |
| `logging.rs` | tracing 初始化、应用日志轮转 | NFR-4 |

### 3.2 模块间依赖关系

```mermaid
flowchart TB
    CMD["cmd/*"] --> AST["app_state"]
    AST --> SCHED["scheduler"]
    AST --> PIPE["pipeline"]
    AST --> AGENT["agent"]
    AST --> GATE["gate"]
    AST --> SKILL["skill"]
    AST --> WS["workspace"]
    AST --> GITX["gitx"]
    AST --> TERM["terminal"]
    AST --> STORE["store"]
    PIPE --> AGENT
    PIPE --> GATE
    PIPE --> SKILL
    PIPE --> GITX
    PIPE --> WS
    PIPE --> SCHED
    PIPE --> STORE
    PIPE --> CMDR["commands"]
    SKILL --> GITX
    GITX --> WS
    CMDR --> PLAT["platform"]
    AGENT --> PLAT
    TERM --> PLAT
    GITX --> PLAT
    WS --> PLAT
    GATE --> PLAT
    SKILL --> PLAT
    STORE --> PLAT
```

依赖规则：只允许上层依赖下层；`platform` 不依赖任何业务模块；所有模块都可依赖 `error.rs`（图中省略）。`scheduler` 不 import `pipeline`：`app_state` 以闭包注入"创建 RunActor"的工厂，避免环。

## 4. 核心类图与关键机制设计

### 4.1 后端核心类图

```mermaid
classDiagram
    direction LR
    class AgentAdapter {
        <<trait>>
        +id() AgentId
        +discover() Vec_PathBuf
        +spawn_args(req) Vec_OsString
        +resume_args(req, sid) Vec_OsString
        +parse_line(line, state) Vec_AgentEvent
        +map_exit(code, stderr_tail, state) Option_AgentEvent
    }
    class ClaudeAdapter
    class CodexAdapter
    AgentAdapter <|.. ClaudeAdapter
    AgentAdapter <|.. CodexAdapter
    class AgentService {
        +detect_all() Vec_AgentStatus
        +capability(agent) SandboxCapability
        +start(req) AgentSession
        +resume(sid, req) AgentSession
    }
    class AgentSession {
        +Uuid process_run_id
        +Option_String session_id
        +events() Stream_AgentEvent
        +cancel() Result
        +wait_exit() ExitInfo
    }
    class AgentEvent {
        <<enumeration>>
        SessionStarted
        TextDelta
        ToolCallStart
        ToolCallEnd
        FileChange
        Completed
        Error
        Stopped
        Unknown
    }
    AgentService --> AgentAdapter : 按 AgentId 选择
    AgentService ..> AgentSession : 创建
    AgentAdapter ..> AgentEvent : 产生
    AgentSession ..> AgentEvent : 流
    class PipelineDefinition {
        +Meta meta
        +Vec_Stage stages
        +stage(id) Option_Stage
    }
    class Stage {
        +String id
        +StageKind kind
        +Vec_String inputs
        +Vec_String outputs
        +Entry entry
        +Option_OnFail on_fail
        +Option_PerTask per_task
    }
    class StageKind {
        <<enumeration>>
        Agent
        Command
        Gate
        Checkpoint
        Review
    }
    PipelineDefinition *-- Stage
    Stage *-- StageKind
    class PipelineEngine {
        +start(run_id) Result
        +resume(run_id) Result
        +cancel(run_id) Result
        +answer(run_id, text) Result
        +checkpoint(run_id, action, text) Result
        +attention(run_id, action, text) Result
        +reset_breaker(run_id, guidance) Result
    }
    class RunState {
        +RunStatus status
        +String current_stage
        +RoundsMap rounds
        +bool tripped
    }
    PipelineEngine ..> PipelineDefinition : 驱动
    PipelineEngine ..> RunState : 持有并持久化
    PipelineEngine --> AgentService : 阶段会话
    PipelineEngine --> GateRunner : 门禁
    PipelineEngine --> CommandRunner : 命令
    PipelineEngine --> Scheduler : 并发许可
    PipelineEngine --> Store : 落库
    PipelineEngine ..> SkillPin : 模板
    class GateRunner {
        +evaluate(spec, ctx) GateReport
    }
    class ReportParser {
        +parse(text) TestReport
        +mark_blocked_accepted(path, ids, note) Result
    }
    GateRunner --> ReportParser : report 规则
    class SkillManager {
        +status() SkillStatus
        +pull() SkillPin
        +check_update() UpdateState
        +pin_for_run(run_id) SkillPin
    }
    class SkillPin {
        +String commit
        +PathBuf snapshot_dir
        +read(rel) String
    }
    SkillManager ..> SkillPin : 产出
    class Scheduler {
        +enqueue(run_id) Result
        +acquire() Permit
        +cancel(run_id) Result
    }
    class Store {
        +call(op) Result
        +save_run(state) Result
        +load_run(id) RunState
        +recover_interrupted() Vec_RunId
        +recover_messages() Vec_MessageId
    }
    class WorktreeManager {
        +create(project, run_id) Worktree
        +locate(run_id) Option_Worktree
        +commit_snapshot(run_id, stage) Result
        +remove(run_id, delete_branch) Result
    }
    class CommandRunner {
        +run(spec, sink) CommandResult
        +cancel(command_id) Result
    }
```

### 4.2 前端 store 与视图关系

```mermaid
classDiagram
    direction LR
    class Ipc {
        <<lib ipc.ts>>
        +invoke_T(cmd, args) Promise_T
        +unwrap(err) AppError
    }
    class Events {
        <<lib events.ts>>
        +subscribe(name, handler) Unsubscribe
        +batched(name, flushMs) Observable_T
    }
    class ProjectStore {
        +Project current
        +List_Recent recent
        +open(path)
        +switchTo(id)
    }
    class AgentStore {
        +List_AgentStatus agents
        +refresh()
    }
    class SkillStore {
        +SkillStatus status
        +pull()
    }
    class ChatStore {
        +Map messages
        +Map buffers
        +send(text)
        +stop(id)
    }
    class RunStore {
        +List_RunDto runs
        +Map checkpoints
        +pushEvent(seq, event)
    }
    class WorkspaceStore {
        +List_FileEntry entries
        +List_Tab tabs
        +openFile(path)
        +save(tab)
    }
    class GitStore {
        +GitStatus status
        +List_Branch branches
        +refresh()
    }
    class SettingsStore {
        +Settings data
        +patch(partial)
    }
    class UiStore {
        +String view
        +String theme
        +Map panels
        +hotkeys()
    }
    class WelcomeView
    class ChatView
    class PipelineView
    class SettingsView
    class CodeArea
    class BottomPanel
    class LaunchDialog
    class CheckpointPanel
    class BreakerPanel
    class ToolCard
    class MarkdownView
    class ErrorCard
    class EmptyState
    WelcomeView --> ProjectStore
    WelcomeView --> AgentStore
    WelcomeView --> SkillStore
    ChatView --> ChatStore
    ChatView --> ToolCard
    ChatView --> MarkdownView
    PipelineView --> RunStore
    PipelineView --> CheckpointPanel
    PipelineView --> BreakerPanel
    LaunchDialog --> RunStore
    SettingsView --> SettingsStore
    SettingsView --> AgentStore
    SettingsView --> SkillStore
    CodeArea --> WorkspaceStore
    BottomPanel --> RunStore
    BottomPanel --> GitStore
    ChatStore --> Ipc
    RunStore --> Ipc
    WorkspaceStore --> Ipc
    GitStore --> Ipc
    ProjectStore --> Ipc
    SettingsStore --> Ipc
    ChatStore --> Events
    RunStore --> Events
    WorkspaceStore --> Events
    GitStore --> Events
    SkillStore --> Events
    ErrorCard ..> Ipc : AppError 码转文案
    EmptyState ..> UiStore : 文案键
```

store 规则：每个 store 切片只持自己领域的数据；跨切片读取通过 `getState()`，不互相订阅；所有异步动作用 `AsyncState<T>`（见 4.10.4）包裹。

### 4.3 Agent 适配层

#### 4.3.1 `AgentAdapter` trait 与会话生命周期

```rust
// src-tauri/src/agent/mod.rs
pub enum AgentId { Claude, Codex }
pub enum PermissionMode { WorkspaceAuto, FullAuto }          // SRS 两档
pub enum Isolation { Project, ContextDir }                   // 见 4.4.3

pub struct SpawnRequest {
    pub cwd: PathBuf,
    pub prompt: String,               // 经 stdin 传入：避开 Windows 命令行 32K 上限与 .cmd 的 % 转义
    pub model: Option<String>,
    pub permission: PermissionMode,
    pub resume: Option<String>,       // CLI 会话 id；Some 则走 resume_args
    pub session_uuid: Option<Uuid>,   // 仅 claude：--session-id，使会话 id 在首事件前即已知
    pub isolation: Isolation,
    pub timeout: Duration,            // 默认 agent 阶段 30 分钟
    pub log_key: String,              // 运行级为 <runId>，对话级为 chat-<sessionId>（日志目录，评审 P1-16）
}

#[async_trait]
pub trait AgentAdapter: Send + Sync {
    fn id(&self) -> AgentId;
    fn discover(&self) -> Vec<PathBuf>;                                   // 候选可执行路径（4.3.7）
    fn spawn_args(&self, req: &SpawnRequest) -> Vec<OsString>;
    fn resume_args(&self, req: &SpawnRequest, sid: &str) -> Vec<OsString>;
    fn parse_line(&self, line: &str, st: &mut ParseState) -> Vec<AgentEvent>;
    fn map_exit(&self, code: Option<i32>, stderr_tail: &str, st: &ParseState) -> Option<AgentEvent>;
}

pub struct AgentSession {
    pub process_run_id: Uuid,        // 每次 Agent 进程启动分配；日志文件 logs/<log_key>/<process_run_id>.log
    pub session_id: Option<String>,  // claude：我方 UUID；codex：thread.started.thread_id
    pub events: Pin<Box<dyn Stream<Item = AgentEvent> + Send>>,
    pub cancel: CancelHandle,        // 杀整棵进程树
    pub exit: JoinHandle<ExitInfo>,  // exit_code、duration、stderr_tail
}
```

`AgentService::start(req)`：按 `req` 中的 agent 选适配器 → 分配 `process_run_id` → `platform::proc::spawn_tree(argv, cwd, env)`（4.3.5）→ 写 prompt 到 stdin 后关闭 → 逐行读 stdout 交给 `parse_line` → 事件汇入 `events` 流；进程退出时调用 `map_exit` 按优先级表（4.3.5）产出至多一个终止事件（`Completed` 或 `Error`；取消则为 `Stopped`）。`resume(sid, req)` 同上，但用 `resume_args`。一个 `AgentSession` 对应"一次回合"（一条 prompt），续聊 / 续阶段即新建一个 AgentSession 并传入 `resume`。原始 stdout 与 stderr 逐行经 `Redactor`（8.3）后写入 `<app_data>/logs/<log_key>/<process_run_id>.log`，"查看日志"读的就是这份脱敏文本（评审 P1-9、P1-16）。

对话事件的落库时机（评审 P1-3）：工具事件（`ToolCallStart` / `ToolCallEnd` / `FileChange` / `Unknown`）到达即脱敏入库（`chat_events`，含 `process_run_id`）；`TextDelta` 只在内存缓冲，回合结束时把气泡最终文本与一次 `chat_messages` 更新（`status = done / stopped / error`，`content`，`process_run_id`）一并写入；启动时 `store::recover_messages` 把残留的 `pending / streaming` 置为 `error`（码 `INTERRUPTED`），气泡不再永久"思考中"。

#### 4.3.2 统一事件模型 `AgentEvent`

```rust
#[serde(tag = "type", rename_all = "snake_case")]
pub enum AgentEvent {
    SessionStarted { session_id: String, model: Option<String> },
    TextDelta      { text: String, kind: TextKind },                                  // Text 或 Reasoning
    ToolCallStart  { call_id: String, tool: ToolKind, target: String, detail: Option<String> },
    ToolCallEnd    { call_id: String, ok: bool, exit_code: Option<i32>, output: Option<String> },
    FileChange     { call_id: Option<String>, path: String, op: FileOp, diff: Option<String> }, // Add / Update / Delete
    Completed      { session_id: Option<String>, final_text: Option<String>, turns: Option<u32>, cost_usd: Option<f64> },
    Error          { code: String, message: String, fatal: bool },
    Stopped        { reason: String },                                                  // 取消或超时后进程已回收（评审 P1-1）
    Unknown        { raw: String },                                                   // 降级原文（NFR-6）
}
pub enum ToolKind { ReadFile, WriteFile, Command, Other }
```

`output` 截断到 4KB（全文写日志）；`Unknown.raw` 截断到 8KB；二者与 `Error.message` 入库、落盘前都经 `Redactor`（8.3）。工具卡片 = `ToolCallStart` + 对应 `ToolCallEnd`（按 `call_id` 配对），文件改动卡片由 `FileChange` 生成。回合终止事件只有三种之一：`Completed`、`Error{fatal}`、`Stopped`；前端据此把气泡或阶段标记为 完成 / 失败 / 已停止（4.10.2）。

#### 4.3.3 Claude Code（`claude -p --output-format stream-json`）→ `AgentEvent` 逐字段映射

| 行特征 | AgentEvent | 字段映射 |
|--------|------------|----------|
| `type` 为 `system` 且 `subtype` 为 `init` | SessionStarted | `session_id` ← `session_id`（与我方 UUID 不一致时以我方为准并记日志）；`model` ← `model` |
| `type` 为 `assistant`，`message.content[]` 中 `type` 为 `text` | TextDelta（Text） | `text` ← 该块 `text`（整块，非逐字） |
| `type` 为 `stream_event`，`event.delta.type` 为 `text_delta`（需 `--include-partial-messages`） | TextDelta（Text） | `text` ← `event.delta.text`；开启 partial 后 assistant 消息里的 text 块不再发射（已由 delta 覆盖，ParseState 按块 id 记录），tool_use 块仍发射 |
| `type` 为 `assistant`，`content[]` 中 `type` 为 `tool_use` | ToolCallStart | `call_id` ← `id`；`tool` ← 按下表映射 `name`；`target` ← Bash 的 `input.command` 或文件工具的 `input.file_path`，其余 ← `name`；`detail` ← `input.description` |
| `tool_use` 的 `name` 属于 Edit / Write / MultiEdit / NotebookEdit | FileChange（与 ToolCallStart 同时发出，先 FileChange） | `path` ← `input.file_path`；`op` ← Write 且无旧内容判 Add，否则 Update（判据待核实，VA-3）；`diff` ← 由 old_string / new_string 拼接 |
| `type` 为 `user`，`content[]` 中 `type` 为 `tool_result` | ToolCallEnd | `call_id` ← `tool_use_id`；`ok` ← `is_error` 取反；`exit_code` ← 从 `content` 文本匹配 `Exit code N`（VA-3）；`output` ← `content` 前 4KB |
| `type` 为 `result`，`subtype` 为 `success` | Completed | `final_text` ← `result`（仅用于状态块解析与一致性校验；气泡文本以 delta 拼接为准，多步回合下二者不等，评审 P2-9）；`turns` ← `num_turns`；`cost_usd` ← `total_cost_usd`；`session_id` ← `session_id` |
| `type` 为 `result`，`subtype` 为其他（error_max_turns 等） | Error（fatal） | `code` ← `AGENT_TURN_FAILED`，若 `subtype`、`is_error` 或 `result` 文本命中 `AUTH_ERROR_PATTERNS`（4.3.5）则 ← `AGENT_NOT_LOGGED_IN`；`message` ← `subtype` 加 `result` 前 2KB |
| 其余 `type` 或字段缺失 | Unknown | `raw` ← 整行 |
| 进程非 0 退出且 stderr 命中 `AUTH_ERROR_PATTERNS` | Error（fatal，经 `map_exit`） | `code` ← `AGENT_NOT_LOGGED_IN`；`message` ← stderr 尾部 2KB；本回合已有 Error 时只升级错误码（4.3.5 优先级表） |

工具名映射：Read → ReadFile；Edit / Write / MultiEdit / NotebookEdit → WriteFile；Bash / PowerShell → Command；其余（Glob、Grep、WebFetch、Task、TodoWrite 等）→ Other。

#### 4.3.4 Codex（`codex exec --json`）→ `AgentEvent` 逐字段映射

| 行特征（`msg.type` 或顶层 `item` 事件） | AgentEvent | 字段映射 |
|--------|------------|----------|
| `msg.type` 为 `thread.started` | SessionStarted | `session_id` ← `thread_id` |
| `msg.type` 为 `agent_message`，或 `item.type` 为 `agent_message` 的 `item.completed` | TextDelta（Text） | `text` ← `message` 或 `item.text` |
| `msg.type` 为 `agent_reasoning`，或 `item.type` 为 `reasoning` | TextDelta（Reasoning） | `text` ← `text` |
| `msg.type` 为 `exec_command_begin`，或 `item.type` 为 `command_execution` 的 `item.started` | ToolCallStart（Command） | `call_id` ← `call_id` 或 `item.id`；`target` ← `command` 数组以空格拼接；`detail` ← `cwd` |
| `msg.type` 为 `exec_command_end`，或 `command_execution` 的 `item.completed` | ToolCallEnd | `exit_code` ← `exit_code`；`ok` ← `status` 为 Completed 且退出码 0；`output` ← `aggregated_output` 或 stdout 加 stderr 尾部 4KB |
| `msg.type` 为 `patch_apply_begin` / `patch_apply_end`，或 `item.type` 为 `file_change` | FileChange | `path` ← `changes` 的键；`op` ← 其 `type`（add / delete / update）；`diff` ← `diff`；End 事件再发一条 ToolCallEnd（`ok` ← `success`） |
| `msg.type` 为 `turn.failed`，或顶层 `type` 为 `error` | Error（fatal） | `message` ← `error.message` 或 `message`；命中 `AUTH_ERROR_PATTERNS` 时 `code` ← `AGENT_NOT_LOGGED_IN` |
| `msg.type` 为 token_count / task_started 等 | 不发射 | 写日志 |
| 其余或解析失败 | Unknown | `raw` ← 整行 |

两套事件命名（`msg.type` 与 `item.*`）同时支持，具体以 0.180.0 录制夹具为准（VA-5）。`Completed.final_text` 取 `-o <file>`（`--output-last-message`，已核实 `--help`）写出的最后一条消息：状态块从这里解析（评审 P2-9）；该文件缺失时回退为本回合 delta 拼接文本。

#### 4.3.5 跨平台进程管理（`platform::proc`）

| 项 | macOS | Windows |
|----|-------|---------|
| 启动 | tokio Command 经 process-wrap `ProcessGroup::leader()` 包装（新进程组 + 会话首进程） | 经 process-wrap `JobObject` 包装（`KILL_ON_JOB_CLOSE`，禁止 breakaway） |
| 取消 | `killpg(pgid, SIGTERM)` → 等待 1s → `killpg(pgid, SIGKILL)` → `child.wait()` 回收（总计小于 2s，AC-3.4） | `TerminateJobObject` → `child.wait()` 回收 |
| 超时 | `tokio::time::timeout` 到期 → 同取消流程，最后事件为 `Error{code: TIMEOUT, fatal: true}` | 同左 |
| 僵尸与残留 | 取消后必 `wait()`；`KillOnDrop` 兜底；`app_state` 登记所有活动会话，退出钩子逐个 cancel | Job 句柄随进程对象 Drop 关闭 → 整树结束 |
| 退出码语义 | 0 且末事件 Completed → 正常；否则 `map_exit` 产出 Error | 同左 |
| stderr | 单独任务读取，仅写日志文件；不作为事件（避免噪音），仅在失败时截尾放入 Error | 同左 |

环境变量策略（`platform::env::EnvPolicy::for_agent`，评审 P1-5）：**保留**（名称匹配大小写不敏感）`PATH`、`HOME`、`USERPROFILE`、`USER`、`LOGNAME`、`TMPDIR`、`TEMP`、`TMP`、`LANG`、`LC_*`、`HTTP_PROXY`、`HTTPS_PROXY`、`ALL_PROXY`、`NO_PROXY`、`APPDATA`、`LOCALAPPDATA`、`SHELL`、`COMSPEC`、`PATHEXT`、`SystemRoot`、`windir`、`ProgramData`、`ProgramFiles*`、`OS`、`NUMBER_OF_PROCESSORS`、`TERM`、`COLORTERM`、`XDG_*_HOME`——走代理的用户与中文编码环境不被剥坏；按 agent 放行凭证相关前缀（claude：`ANTHROPIC_*`、`CLAUDE_*`；codex：`OPENAI_*`、`CODEX_*`）；其余一律不透传（含 `*TOKEN*`、`*SECRET*`、`*PASSWORD*`、`AWS_*`、`GITHUB_*`、`NPM_*`）；显式设置 `NO_COLOR=1`、`GIT_TERMINAL_PROMPT=0`。工作台从不读取、不记录这些变量的值；代理 URL 中的 userinfo 在日志中脱敏（8.3）。单测断言代理、TMPDIR、LANG 变量透传且凭证变量不透传。

终止事件与错误码（评审 P1-1）：

- `AUTH_ERROR_PATTERNS`（`agent::login`，可测试常量）：`not logged in`、`not authenticated`、`invalid api key`、`unauthorized`、`authentication_error`、`HTTP 401`、`login required`。
- 未登录判定同时看三处：stdout 的 `result` 行（`subtype`、`is_error`、`result` 文本）、`turn.failed` 的 `error.message`、stderr 尾部；任一命中且回合失败 → `AGENT_NOT_LOGGED_IN`（AC-2.2）。
- `map_exit` 优先级表，保证同一回合至多一个终止事件：

| 条件（自上而下取第一条命中） | 动作 |
|------|------|
| 本回合已发射 `Stopped`（取消或超时） | 返回 None |
| 本回合已有 `Error` | 仅当命中 `AUTH_ERROR_PATTERNS` 且原码为 `AGENT_TURN_FAILED` 或 `AGENT_FAILED` 时升级为 `AGENT_NOT_LOGGED_IN`，否则返回 None |
| 退出码 0 且已有 `Completed` | 返回 None |
| 退出码 0 但无 `Completed`（输出被截断） | `Error{AGENT_FAILED, fatal}` |
| 超时 | 先发射 `Stopped{reason: timeout}`，再 `Error{TIMEOUT, fatal}` |
| 可执行文件不存在 | `Error{AGENT_NOT_FOUND, fatal}` |
| 命中 `AUTH_ERROR_PATTERNS` | `Error{AGENT_NOT_LOGGED_IN, fatal}` |
| 其他非 0 退出 | `Error{AGENT_FAILED, fatal}` |

取消路径：`cancel()` 先标记取消，再杀进程树并 `wait()`，最后发射 `Stopped{reason: cancelled}`；之后到达的任何解析事件一律丢弃。

#### 4.3.6 两档权限模式：按"平台 × CLI"的实际能力降级（评审 P1-19）

`platform::sandbox::capability(agent_id, platform) -> SandboxCapability { Available, Unavailable }` 是一张静态矩阵，探测结果随 `AgentStatus.sandbox` 返回；前端在 Agent 选择器与启动弹层用醒目横幅提示（文案键 `agent.sandboxUnavailable`，zh-CN 为"当前平台无命令沙箱，命令不受限"），`start_run` 前须用户确认。有效行为矩阵：

| 平台 | CLI | 工作区内自动：参数 | 工作区内自动：有效行为 | 完全自动：参数 |
|------|-----|-------------------|------------------------|----------------|
| macOS | claude | `--permission-mode acceptEdits --allowedTools Read,Glob,Grep,Edit,Write,MultiEdit,NotebookEdit,Bash,WebFetch,WebSearch --settings <app_data>/agents/claude/settings.json`（文件内容 `{"sandbox":{"enabled":true}}`，字段待核实 VA-1） | 文件编辑自动放行；Bash 在 claude 沙箱内运行（写限 cwd、无网络），越界被拒并记录 | `--dangerously-skip-permissions` |
| Windows | claude | 同上，但 settings 文件不含 `sandbox`（Windows 可用性待核实 VA-15） | 文件编辑自动放行；**命令不受限**（横幅提示）；VA-15 证实可用后改回含 sandbox | 同上 |
| macOS | codex | `--sandbox workspace-write -c approval_policy="never"`（待核实 VA-2） | 写限 cwd；越界命令被拒（`status` 为 Declined 或 Failed）并记录 | `--dangerously-bypass-approvals-and-sandbox` |
| Windows | codex | 沙箱可用（VA-15，一次性提权配置后）→ 同 macOS；不可用 → `--sandbox danger-full-access -c approval_policy="never"` | 可用：同 macOS；不可用：**命令不受限**（横幅提示） | 同上 |

设置一律经 `--settings <app 数据目录内的文件路径>` 传入（评审 P1-8）：JSON 内联到 argv 在 Windows 上会被 `claude.cmd` 的 `%*` 二次展开改写，而 `-p` 模式对无效 settings 静默忽略，沙箱会在无提示下丢失。该文件是 NFR-3 允许写入范围内新增的唯一路径（`<app_data>/agents/<id>/settings.json`）。运行记录保存 `effectivePermission` 与 `sandbox`（AC-11.3）；参数生成单测按平台分表断言。

两家通用参数：claude `--print --output-format stream-json --include-partial-messages --session-id <uuid>`（续聊改为 `--resume <uuid>`）、`--model <m>`；codex `exec --json --skip-git-repo-check -C <cwd> -o <app_data>/logs/<logKey>/<process_run_id>.last.txt -`（续聊为 `exec resume <sid> --json --skip-git-repo-check -C <cwd> -o … -`）、`--model <m>`。`Isolation::ContextDir` 不追加任何受限开关（评审 P1-6：`--restricted` 会忽略用户 settings.json，apiKeyHelper、BASE_URL 等网关配置随之失效，副作用大于收益）；codex 在 context_dir 下仍是 workspace-write（写限隔离目录）。

dsh（DeepSeek Harness）参数：`dsh headless --patch <app_data>/dsh/headless.patch.yml --json [--session-id <sid>] --permission-mode <preset> -`，prompt 由末尾 `-` 读 stdin，工作目录取进程 cwd。要点（0.4.0-rc 实机核实）：
- **凭据**：headless profile 默认禁用凭据存储 / authorization / DeepSeek account，只用启动环境里的密钥。patch 叠加这三项 `disabled: false` 以使用 GUI 或 CC Switch 保存的登录（dsh-headless README「凭据」列出的正式方式）；patch 文件由 `dsh::ensure_patch_file` 在 `<app_data>/dsh/` 写出，内容变化时才重写。
- **模型**：没有 `--model` 参数，经 patch 覆盖 `agent-default-model`；`--patch` 对 `config` 是整体替换，必须连同 provider 一起给出。约定设置里填 `provider/model` 指定自定义供应商（如 CC Switch 写入的 `cc-switch-deep-seek/deepseek-flash`），只填模型名则用出厂默认 `deepseek-official`。模型名只取第一行并加引号，杜绝向 patch 注入条目。
- **参数顺序**：`--patch` 是 dsh 启动器层的 flag，必须排在 `--json` 等 app 参数之前，否则被当作 app 的未知选项（exit 1）。
- **会话**：新会话不传 id，由 `session` 事件回报 `session-<uuid>`；续聊 `--session-id <sid>`，未知 id 在运行前失败（`error` 事件、exit 1、无 `final`）。
- **权限**：`workspace_auto` → `--permission-mode workspace-write`，`full_auto` → `danger-full-access`。headless 没有审批通道，越权升级得到 `SANDBOX_ESCALATION_UNAVAILABLE` 而不会挂起。
- **事件流**：按行 JSON，`session` 开头、`final` 收口，其间 `status` / `text` / `thinking` / `tool_call` / `tool_result`；文本在步骤提交时整块到达。`final.reason.kind == completed` → `Completed`，否则 `Error`（鉴权错误映射 `AGENT_NOT_LOGGED_IN`）；轮次外失败只有 `error` 事件。文件变更只在 `tool_result.status == completed` 时记为 `FileChange`（沙箱拒绝的写入不算）。

#### 4.3.7 CLI 跨平台发现与探测

1. 设置中显式路径（`agents.<id>.path`），优先级最高。
2. `which::which("claude")` / `which("codex")` / `which("dsh")`：在 PATH 中查找；Windows 上按 PATHEXT 依次尝试 `.COM`、`.EXE`、`.CMD` 等（已核实 which 源码）。agent id 到命令名的映射见 `cli_find::cli_name`（`deepseek` → `dsh`）；Windows 上不再把 npm 生成的无扩展名 sh shim 当作可执行文件（`is_file()` 为真却报 os error 193）。
3. npm 全局 bin：`npm config get prefix`（3s 超时）→ `<prefix>/bin/<name>`（macOS）或 `<prefix>/<name>.cmd`（Windows）。
4. 固定候选：`/usr/local/bin`、`/opt/homebrew/bin`、`~/.local/bin`、`~/.npm-global/bin`、`%APPDATA%\npm\<name>.cmd`。
5. 取第一个存在且可执行者；执行 `.cmd` 依赖 Rust std 对批处理的内建转义（BatBadBut 缓解，VA-7），prompt 走 stdin 故用户文本不进 argv。

探测（`AgentService::detect_all`，评审 P2-17）："版本 + 登录态"共 4 个子进程**并行**执行，共享同一个 5s deadline（`tokio::time::timeout` 包住整组），到点未返回的项 `login = unknown`、`version = null` 并在后台重试一次；因此 AC-2.1 的 5s 预算不受单个慢 CLI 拖累。版本：`<exe> --version` 解析版本号。登录态（`agent/login.rs`，需求方本机已实测定案）：claude 执行 `claude auth status --json`，解析 JSON 的 `loggedIn` 布尔值；codex 执行 `codex login status`，输出为纯文本 "Not logged in" 或 "Logged in using …" 且**退出码恒为 0**，必须解析文本（以 "Logged in" 开头且不含 "Not logged in" 为已登录），不能信退出码。dsh 没有 `login status` 可查，不起子进程，按 headless 的凭据来源判定：启动环境 `DEEPSEEK_API_KEY` → `$DSH_HOME/.env` → `~/.dsh/.credentials.yaml`（`refs` 下任一非空密钥，含 CC Switch 写入的自定义供应商密钥；或 DeepSeek 账号登录记录），文本级检查、不读取具体值。枚举：`login: 'yes' | 'no' | 'unknown'`（已核实 VA-6）。结果缓存到 `agents_status` 表，选择器显示"未检测到 / 未登录 / 版本号"。

### 4.4 流水线引擎

#### 4.4.1 定义类型与状态转换

```rust
// src-tauri/src/pipeline/definition.rs（TOML 中 kind 专属字段平铺在阶段表内，手写 Deserialize 按 kind 分派）
pub struct PipelineDefinition { pub meta: Meta, pub stages: Vec<Stage> }
pub struct Meta { pub id: String, pub name: String, pub version: String, pub max_fix_rounds: u32, pub enabled: bool }
pub struct Stage {
    pub id: String, pub name: String, pub kind: StageKind,
    pub ui_group: Option<String>,            // X9
    pub entry: Entry,                        // X11：Normal 或 OnFail（正常路径跳过，只能经 on_fail 进入）
    pub inputs: Vec<String>,                 // 项目相对路径，支持 glob，"?" 结尾为可选
    pub outputs: Vec<String>,
    pub on_fail: Option<OnFail>,             // X1；target 为更早的阶段，或更晚的 entry = on_fail 修复阶段
    pub continue_on_fail: bool,              // X2：失败只记录不阻断
    pub when: Vec<Condition>,                // X8 / X14：GitRepo、OutputsCommitted
    pub timeout_secs: Option<u64>,           // 默认 agent 1800，command 600
    pub gates: Option<GateSpec>,             // agent / command 的后置门禁
    pub per_task: Option<PerTask>,           // X12：逐任务机械验证（4.4.12），仅 agent 阶段
}
pub struct OnFail { pub target: String, pub max_rounds: Option<u32>, pub on_exhausted: ExhaustPolicy }  // None → meta.max_fix_rounds
pub enum ExhaustPolicy { Pause, Trip }
pub struct PerTask { pub task_file: String, pub commands: Vec<String>, pub max_fix_rounds: u32 }  // commands 取项目命令键 build / lint / test
pub enum StageKind {
    Agent      { prompt: String, session: SessionRef, isolation: Isolation, max_clarifications: u32 },   // X3
    Command    { command: String, shell: Option<ShellKind>, cwd: Cwd },                                     // Cwd: Project 或 Worktree
    Gate       { gate: GateSpec },
    Checkpoint { document: String, summary: Vec<SummarySource>, reject_targets: Vec<RejectTarget>, accept_blocked: bool }, // X5
    Review     { prompt: String, target: String, max_rounds: u32 },                                          // X4
}
pub enum SessionRef { New, Reuse(String) }          // Reuse 只允许指向同一 isolation 模式的更早 agent 阶段（评审 P1-7）
pub struct RejectTarget { pub id: String, pub label: String, pub target: String, pub reset_rounds: bool, pub requires_text: bool }
pub enum SummarySource { Doc { path: String, heading: String, level: Option<u8> }, Run { part: String } }
// TOML 写法："doc:docs/01-srs.md#功能需求"（任意级别关键词）或 "doc:docs/01-srs.md@3:已按默认值处理的假设"（限定标题级别，P0-2）

// src-tauri/src/pipeline/engine.rs：状态转换是纯函数，副作用以 Effect 交给 actor 执行
pub enum StageOutcome { Passed, Failed(Feedback), Skipped(SkipReason), NeedInput(Vec<String>), TaskDone(String) }
pub struct SkipReason { pub code: SkipCode, pub params: serde_json::Value }
pub enum SkipCode { ConditionNotMet, CommandNotConfigured, OutputsNotCommitted, UserSkippedGate }
pub enum AttentionAction { RetryStage, SkipGate, TreatAsClarification, TreatAsDone }
pub enum RunCommand { Start, Outcome(StageOutcome), Answer(String), Checkpoint { action_id: String, text: String },
                      Attention { action: AttentionAction, text: Option<String> }, ResetBreaker(String), Cancel, Rollback(String) }
pub enum Effect { Persist, Emit { event: String, payload: serde_json::Value }, SpawnStage { stage_id: String, attempt: u32, repair: Option<Feedback> },
                  EvaluateGate(String), RunCommand(String), OpenCheckpoint(String), StopAgent, StopCommand(String), CommitSnapshot(String) }
pub fn transition(state: &RunState, def: &PipelineDefinition, cmd: RunCommand) -> (RunState, Vec<Effect>);
```

一个运行对应一个 RunActor（tokio 任务）：接收 `RunCommand`，调用 `transition`，按顺序执行 Effects（先落库再发事件，落库经 DB 线程 6.3）。每个 RunActor 持有该运行各阶段的 CLI 会话 id（`run_stages.cli_session_id`）、当前 Agent 会话与命令进程的句柄，"同阶段重入即续同一会话"与"取消时杀干净"由它保证。任何 resume 点（续聊、回传修复、检查点回退、断点续跑）若 CLI 报会话不存在或不可续，一律新建会话重发完整提示词并附上累计反馈，记录 `run_events{kind: session_recreated}`（评审 P1-7 的兜底推广到所有 resume 点）。

#### 4.4.2 阶段执行流程

1. 前置：`entry = "on_fail"` 的阶段在正常路径直接略过（状态保持 Pending，不产生 Skipped 记录，评审 P1-20）；`when` 全部求值（`git_repo` 用 `gitx::is_repo(root)`，`outputs_committed` 见 4.4.7），任一为假 → `Skipped{CONDITION_NOT_MET{condition}}`，按阶段类型写入 `gate_results` 或 `command_runs` 的跳过码，进入线性后继。
2. 按类型执行：
   - agent / review：`prompt::assemble`（4.4.3）→ 落库 `input_manifest_json` → 隔离准备 → `AgentService::start`（首次）或 `resume`（重入且 `session` 为本阶段或 `reuse:<id>`）→ 事件透传为 `agent://event`（sessionKey 为 `run:<runId>:<stageId>`）→ 等待终止事件 → `status_block::parse`（4.4.4）→ 有 `per_task` 时先走 4.4.12 → context_dir 模式把 `outputs` 拷回项目 → worktree 运行且本阶段有 `outputs` 则 `CommitSnapshot`（4.8）→ 评估 `gates` → Passed 或 Failed。
   - command：渲染 `command`；结果为空串 → `Skipped{COMMAND_NOT_CONFIGURED}` 并写 `command_runs.skipped_code`，同时发 `command://finished` 与一条 `gate_results` 记录（X8）；否则 `CommandRunner::run` → 退出码 0 为 Passed，否则 Failed（反馈 = 输出尾部 200 行）；超时 600s → Failed(TIMEOUT)。
   - gate：`GateRunner::evaluate` → 发 `gate://result` → Passed 或 Failed（反馈 = 问题码与参数列表，经前端 i18n 渲染后回传）。
   - checkpoint：构造 `CheckpointPayload`（4.4.7）→ 运行状态 WaitingCheckpoint → 等待 `resolve_checkpoint`。
3. 结果转换（契约：线性 + 回边，不支持前向跳转，评审 P1-20 / 需求方裁定 2）：Passed 与 Skipped → 线性后继；Failed 且 `continue_on_fail` → 记录后线性后继；Failed 且有 `on_fail` 且未耗尽 → `rounds["<from>-><target>"] += 1`，跳到 `target` 并携带 Feedback 重入（`target` 是更早的阶段，即回边；或更晚的 `entry = on_fail` 修复阶段，进入后沿线性顺序继续，例如 test 失败 → fix → build → lint → unittest → test）；Failed 耗尽 → `on_exhausted` 为 Pause 则 NeedsAttention、为 Trip 则 Tripped；Failed 且无 `on_fail` → NeedsAttention。
4. 每次状态变化：先经 DB 线程落库（`runs`、`run_stages`、`run_events`），再 emit（崩溃后以数据库为准）。
5. 取消（评审 P1-2）：`cancel_run` → Effect `StopAgent`（若有活动 Agent 会话）与 `StopCommand(stage_id)`（`CommandRunner` 的进程句柄在启动时登记到 RunActor，取消时杀整棵命令进程树并 `wait`）；排队中的运行没有进程，直接 `Queued → Cancelled`。

修复反馈消息固定格式（Agent 可读、日志可查；属提示词文本，不是 UI 文案）：

```
[修复指令] 阶段 "<阶段名>" 第 <k> 次未通过（上限 <N>）。
问题：
1. <问题 1>
2. <问题 2>
请修复后重新产出 <outputs>，并以状态块收尾（STATUS: DONE）。
```

#### 4.4.3 提示词组装与输入清单

`prompt::assemble(stage, def, ctx) -> PromptPlan`，提示词结构：

```
[阶段] <stage.name>（流水线 <def.name> v<version>，阶段 <id>，第 <attempt> 次尝试）
[规则] <stage.prompt 渲染结果：{{skill:…}} 与 {{input:…}} 在此内联>
[输入材料] <path>（sha256 前 12 位，N 字节）…；context_dir 模式下为当前目录内的相对路径
[任务] 产出：<outputs 列表>，写入项目目录的这些路径
[收尾契约] 最后一条消息必须以状态块结束（4.4.4）
[工作台约定] 本流程由 SpecPilot 工作台驱动：不要调用 skill 仓库的 orchestrator/specpilot.py；门禁、命令执行与轮次计数由工作台持有。
```

输入清单 `InputManifest` 落库到 `run_stages.input_manifest_json`，并在 `get_run` 的追溯信息中展示（AC-8.14）：

```rust
pub struct InputManifest {
    pub mode: Isolation, pub cwd: PathBuf, pub attempt: u32,
    pub files: Vec<InputFile { origin: Project 或 Skill 或 Run, path: String, sha256: String, bytes: u64, optional_missing: bool }>,
    pub prompt_sha256: String, pub prompt_chars: usize, pub skill_commit: String,
    pub dir_listing: Option<Vec<String>>,   // 仅 context_dir：隔离目录的完整文件列表，即"工作台提供的输入只有这些"的证据
}
```

模板路径边界（评审 P1-10，需求方裁定 15）：`{{input:<rel>}}` 的 `rel` 经 `platform::paths::resolve_in_root(project_root, rel)` 规范化后必须位于项目根内，`{{skill:<rel>}}` 经 `resolve_in_root(skill_snapshot_dir, rel)` 后必须位于 skill 快照目录内；校验期报 `PATH_OUTSIDE_PROJECT` / `PATH_OUTSIDE_SKILL`，运行期（含拷入隔离目录前的每一步）同样校验，越界即拒绝。渲染器只做字符串替换，不执行任何表达式。

隔离规则（`Isolation`）——如实描述引擎保证与不保证的范围（评审 P1-6，需求方裁定 11）：

| 模式 | 适用阶段 | cwd | 机制与保证范围 |
|------|----------|-----|----------------|
| project | bootstrap、requirements、design、tasks、code、fix、test（T2）、retro | 项目根（并行运行为 worktree） | Agent 需要读写项目代码与产物 |
| context_dir | review、freeze | `<app_data>/runs/<runId>/ctx/<stageId>/`（按阶段稳定、不按 attempt，评审 P1-18） | 引擎把 `inputs` 逐个拷入（保留相对路径；重入时覆盖刷新 inputs、保留 outputs），清单记录 `dir_listing` 与 attempt；产出由引擎从隔离目录拷回项目 `docs/`。**引擎保证的是：工作台提供的输入只有清单文件、cwd 为隔离目录、其他阶段的对话不进入该会话（AC-8.5、AC-8.6 的字面承诺）。不保证 Agent 无法读取项目绝对路径**：codex 沙箱只限制写；claude 不加 `--restricted`（会忽略用户 settings.json）。阶段 4 的冻结用例应断言"输入清单"，而不是"访问不到源码" |

#### 4.4.4 阶段结束判定协议（状态块）

```
<<<SPECPILOT_STATUS
STATUS: DONE          （DONE、NEED_INPUT、BLOCKED、TASK_DONE 四选一；TASK_DONE 仅 per_task 阶段，见 4.4.12）
SUMMARY: 一句话
QUESTIONS:            （仅 NEED_INPUT，每行以 "Q: " 开头，1～5 条）
TASK: T3              （仅 TASK_DONE：本次完成的任务 ID）
OUTPUTS: docs/01-srs.md, ...
FINDINGS: 0           （仅 review 阶段：未处理发现数；发现明细用 Markdown 表 F-1…列在正文）
>>>
```

- 解析位置：claude 的 `result.result`、codex 的 `-o` 文件（都是"最后一条消息"）；二者缺失时回退为本回合 delta 拼接文本中最后一个匹配的块。取 `STATUS`、`QUESTIONS`、`TASK`、`FINDINGS`、`SUMMARY`。
- `DONE` → 评估后置门禁；`NEED_INPUT` → 4.4.6；`BLOCKED` → Failed（反馈 = SUMMARY）；review 阶段 `FINDINGS > 0` 或正文存在 `F-n` 行 → 发现回传 target 阶段，发现列表持久化到 `run_events{kind: review_findings}`（评审 P2-7，"全部处理"的核对以该列表为准）。
- 无状态块兜底（评审 P1-17，按需求方裁定 10）：进程正常退出且声明 `outputs` 全部存在 → 视为 DONE（`end_status = fallback_done`，门禁 Tab 显示"未找到状态块，按产物存在判定"）；否则**不判 Failed、不消耗修复额度、不计入 on_fail 轮次**——运行转为 NeedsAttention，`attention.kind = no_status_block`，`attention.lastMessage` 保存 Agent 最后一条消息，面板展示该消息与两个按钮：`treat_as_clarification`（"这是澄清问题（我来回答）"，必填回答；计入该阶段澄清轮次，超上限按 4.4.6 自动继续）与 `treat_as_done`（"这是完成（继续跑门禁）"）；另可 `retry_stage` 或 `cancel_run`。

#### 4.4.5 门禁失败自动回传（≤2 次）与待人工介入

门禁 Failed 且阶段有 `on_fail` → `rounds["<from>-><target>"] += 1` → 不超过上限则 resume 该阶段的会话并追加修复反馈（同一 CLI 会话 id）；界面显示"已回传修复（第 k/2 次）"。超过上限 → NeedsAttention。

待人工介入（NeedsAttention）统一由 `resolve_attention(runId, action, text)` 处理，`RunDto.attention` 说明原因与可用动作（前端据此渲染按钮，文案全部来自 i18n）：

| `attention.kind` | 来源 | 可用 `AttentionAction` |
|-------------------|------|------------------------|
| `on_fail_exhausted{stageId, edge, rounds}` | 门禁 / 命令回传次数用尽（pause） | `RetryStage`（计数再 +1，再试一次）、`SkipGate{reason}`（写 `gate_results.passed = 0` 且 `skipped = USER_SKIPPED_GATE{reason}`，继续）、取消 |
| `no_status_block{stageId, lastMessage}` | 无状态块且产物缺失（4.4.4） | `TreatAsClarification{text}`、`TreatAsDone`、`RetryStage`、取消 |
| `task_validation_exhausted{stageId, taskId}` | 逐任务验证修复超限（4.4.12） | `RetryStage`、`SkipGate{reason}`、取消 |
| `review_not_resolved{stageId, rounds}` | 评审发现未全部处理且轮次耗尽 | `RetryStage`、取消 |
| `internal_error{message}` | 不可恢复错误以外的可恢复故障（如隔离目录拷贝失败） | `RetryStage`、取消 |

状态不允许的动作 → `RUN_STATE_INVALID`；`SkipGate` 的 `reason` 为空 → `VALIDATION_FAILED`。

#### 4.4.6 澄清（≤2 轮）

`NEED_INPUT` → `clarify[stage] += 1` → 未超过 `max_clarifications` → 阶段状态 WaitingInput（运行保持 Running，`RunDto.waitingFor = clarification`，评审 P2-14：不新增 SRS 状态表之外的运行状态），发 `clarify://pending`（问题列表、`round`、`max`），卡片显示"第 n/2 轮"；`answer_clarification(text)` → resume 同一会话，消息为 `[回答] <text>` → 回到 Executing。超过上限 → 引擎自动发送"仍有缺口按默认值处理，并登记到 SRS 7.2 假设表，然后继续产出"，卡片注明"剩余缺口按默认值处理"，并把 `require_assumptions = true` 传给该阶段门禁（规则 G1-5）。4.4.4 的 `TreatAsClarification` 走同一条路径并同样计入澄清轮次。

#### 4.4.7 检查点载荷与确认 / 修改

```ts
interface CheckpointPayload {   // 完整字段定义见 9.2.1
  runId: string; stageId: string;
  summaries: { title: string; markdown: string; missing: boolean }[];
  actions: { id: string; kind: 'confirm' | 'reject' | 'accept_blocked'; requiresText: boolean; enabled: boolean }[];
  blocked: { tcId: string; affectedReqs: string; reason: string; unblockCondition: string }[];
}
```

| 检查点 | 摘要块（`[[stages.summary]]`） | 动作（`[[stages.reject_targets]]` 均为回边） |
|--------|-------------------------------|------|
| cp1 | 功能清单与验收标准 ← `doc:docs/01-srs.md#功能需求`；按默认值处理的假设 ← `doc:docs/01-srs.md@3:已按默认值处理的假设`（锚定三级标题，评审 P0-2）；当前环境无法验证的 NFR ← `doc:docs/01-srs.md#无法验证`；场景走查 ← `doc:docs/01-srs.md#场景走查` | `confirm`（确认）、`revise`（要求修改，必填意见 → 回到 requirements，沿用会话 A） |
| cp2 | 交付清单 ← `run:deliverables`（docs 产物存在性与大小、git status 摘要、worktree 分支）；报告结论 ← `doc:docs/06-test-report.md#执行概要`；NFR 验证结果 ← `doc:docs/06-test-report.md#非功能需求验证`（缺失时回退 04 的 `#非功能需求验证安排`）；两分钟验收路径 ← `run:acceptance_path`（01-srs 场景走查表每行一条，可复制；为空时取 04 中验证方式含"界面用例"的前 5 条）；UI 人工检查清单 ← `run:ui_checklist`（04 用例清单中验证方式或失效检测点含"界面"或"人工"的用例：ID、步骤、预期） | `accept`（验收通过；存在未处置 BLOCKED 时 `enabled = false`）、`new_requirement`（不通过·新需求，必填意见 → requirements）、`new_defect`（不通过·新缺陷，必填意见 → test，`reset_rounds = true`）、`rerun_blocked`（补跑 BLOCKED，评审 P2-6 → test，消息"仅补跑以下 BLOCKED 用例并更新报告"，轮次不变）、`accept_blocked`（经 `resolve_checkpoint(runId, 'accept_blocked')`，`enabled = blocked 非空且未接受`，评审 P2-1） |

章节关键词未命中时该块 `missing = true`（前端渲染"未在文档中找到对应章节"），不报错。`resolve_checkpoint(runId, actionId, text)`：`requiresText` 为真而 `text` 为空 → `VALIDATION_FAILED`；reject 目标阶段重入时把意见作为该阶段会话的新输入；confirm 后进入线性后继（cp1 后是 `tag_srs`，cp2 后是 `tag_delivered`）。

tag 规则（评审 P0-1 / P1-11，需求方裁定 4）：tag 阶段是 `when = ["git_repo", "outputs_committed"]` 的 command 阶段，名称含运行 id：`srs-baseline-{{run.date}}-{{run.id.short}}`、`delivered-{{run.date}}-{{run.id.short}}`，**禁止 `-f`**；`outputs_committed` 由引擎求值：到此刻所有 Passed 阶段的 `outputs` 都已被 git 跟踪且无未提交改动（`git ls-files --error-unmatch` 加 `git status --porcelain -- <paths>` 为空）。worktree 运行因快照提交（4.8）必然满足；主工作区运行若产物未提交 → 阶段 Skipped 并记录 `OUTPUTS_NOT_COMMITTED{stageIds}`（界面显示"产物未提交，未打 tag"），不静默。同一运行重复确认导致同名 tag 已存在时命令失败仅记录（`continue_on_fail`）。

冻结产物保护（评审 P2-11）：活动运行中已 Passed 且带 `outputs` 的阶段产物列入 `RunDto.frozenOutputs`；编辑器对这些路径只读（Tab 显示锁图标），后端 `write_file` 同时拒绝（`FILE_FROZEN`）；`resolve_checkpoint(confirm)` 时比对冻结产物 mtime，与 `run_stages.outputs_json` 记录不一致（经 Git 面板或外部工具改动）→ 先重跑该阶段门禁，通过才继续，否则回到 NeedsAttention。

#### 4.4.8 修复循环与熔断

- 触发：`test` 阶段门禁 `report.require_no_failures` 失败 → 反馈为 4.4.11 的缺陷表 → `on_fail = fix(5, trip)` → `rounds["test->fix"] += 1` → 进入 `fix`（`entry = on_fail`，`reuse:code`）resume 会话 C，消息 = 缺陷表 + "修复后为每个缺陷回填复现用例（04 变更记录登记）"。
- 回归（线性 + 回边，无前向跳转）：`fix` 完成后沿线性顺序进入 `build` → `lint` → `unittest`（回归命令，非 0 则回传会话 C，上限 3 次）→ `test`（项目根新会话 T2 续，SRS 4.2 已同步修改）全量重跑并更新报告 → 再解析。内置定义的线性顺序因此是 code → tasks_check → fix（entry = on_fail）→ build → lint → unittest → test（4.6.3）。
- 展示：阶段条"测试"节点显示"第 n/5 轮"；流水线视图顶部显示趋势表（报告第 6 节解析）；连续两轮同一用例的"根因/修复策略"文本相同 → `run_events{kind: whack_a_mole_hint}`，面板黄色提示"修复可能在打地鼠"，仍按规则到 5 轮。
- 熔断：第 5 次失败 → Tripped，不再 spawn；BreakerPanel 展示各轮趋势、未通过用例、根因分析（来自上一份报告的缺陷表，载荷见 9.2.1 `BreakerPayload`）。`reset_breaker(guidance)` → `rounds = 0`、`tripped = false`、`last_guidance` 写库，重新进入 `fix` 并把指引作为首段输入。轮次只存于 SQLite（`runs.rounds_json`），不向项目目录写任何状态文件（评审 P2-10 / 需求方裁定 3）。

#### 4.4.9 BLOCKED 处置

- 解析（4.4.11）得到未处置 BLOCKED 列表（第 4 节"处置"列为空或仅为占位符）。`test` 阶段不因 BLOCKED 失败（SRS：阻塞不计失败）。
- `final` 门禁若问题全部为 `BLOCKED_UNHANDLED` → 引擎不回退编码，而是进入 cp2 并携带 `blocked` 列表；"验收通过"禁用，用户三选：`accept_blocked`（"接受该范围未验证"）、`rerun_blocked`（"补跑"→ 回到 test，评审 P2-6）、取消运行（"暂不验收"）。
- `resolve_checkpoint(runId, 'accept_blocked')`：`ReportParser::mark_blocked_accepted(docs/06-test-report.md, tc_ids, run_id, date)` 在第 4 节对应 TC 行的"处置"列写入文档契约文本 → 写 `blocked_acceptances` → 重跑 gate final → 通过 → cp2 的"验收通过"启用。门禁对处置列的识别规则见 GF-7。
- 文档契约文本（需求方裁定 9，评审 P1-14 的唯一例外）：`gate::report::DOC_BLOCKED_ACCEPTED` 是单一常量，格式 `用户已接受（运行 {run_id}，{date}）`，写回器与 GF-7 解析器共用；它是写进项目 `docs/` 的内容，不是 UI 文案，因此不进 i18n 树、以中文存在于代码常量中，并在注释中标注"文档契约文本"。

#### 4.4.10 中断恢复

- 落库：`runs.status`、`current_stage_id`、`rounds_json`、`clarify_json`、`tripped`；`run_stages` 每次尝试新增一行（`UNIQUE(run_id, stage_id, attempt)`，评审 P2-8），记录 `status / attempt / cli_session_id / end_status / input_manifest_json / started_at / finished_at`。阶段开始即写 `Executing`，结束写 Passed / Failed / Skipped；`RunDto` 取最新 attempt，追溯信息列出全部尝试。
- 启动时 `store::recover_interrupted_runs`：Running 与 Queued → Interrupted；WaitingCheckpoint、Tripped、NeedsAttention 原样保留；阶段级 WaitingInput（澄清）保留并可恢复卡片；同时 `recover_messages` 把对话中残留的 pending / streaming 消息置为 `error{INTERRUPTED}`（4.3.1）。
- 续跑 `resume_run`：先核对已完成阶段的 `outputs` 是否存在，缺失 → 返回缺失清单（界面标红并提供 `rollback_run(runId, stageId)` 回退到上一阶段）；通过 → 重新排队 → RunActor 从 `current_stage_id` 开始：阶段上次为 Executing（进行中断掉）→ agent 阶段用保存的 CLI 会话 id resume 并发送"继续完成本阶段任务；若产物已存在请核对后以状态块收尾"，会话不可续（CLI 报错）→ 新会话重发完整提示词并记录 `session_recreated`；command / gate 阶段直接重跑。已完成阶段（含冻结的 SRS 与用例）不重新生成（AC-8.12）。

#### 4.4.11 06-test-report 解析（`gate::report`）

```rust
pub struct TestReport {
    pub round: Option<u32>, pub conclusion: Option<String>,
    pub counts: Option<Counts { total: u32, passed: u32, failed: u32, blocked: u32 }>,
    pub rows: Vec<CaseRow { tc_id: String, source: String, result: CaseResult, detail: String }>,   // Pass、Fail、Blocked、Unrecognized
    pub blocked: Vec<BlockedRow { tc_id: String, affected: String, reason: String, unblock_condition: String, disposition: String }>,
    pub defects: Vec<Defect { id: String, source_tc: String, repro: String, expected: String, actual: String, root_cause: String, severity: String, status: String }>,
    pub trend: Vec<TrendRow { round: u32, executed: u32, passed: u32, failed: u32, blocked: u32, new_defects: u32, closed: u32 }>,
    pub nfr_results: Vec<NfrRow { nfr: String, method: String, result: String, verdict: String }>,
}
```

| 节（按二级标题关键词定位） | 规则 |
|-----------------------------|------|
| 执行概要 | `轮次` 取"第 N 轮"；`用例总数：X ｜ 通过：Y ｜ 失败：Z ｜ 阻塞：W` 按中文全角分隔符解析；`结论` 为 `- **结论**：` 后的文本 |
| 功能用例执行结果（关键词"执行结果"） | 表格行 `TC-xx`：结果列首个符号 ✅ 为 Pass、❌ 为 Fail、🚫 为 Blocked，其他为 Unrecognized（计入 failed 以外但标记"结果列无法识别"）；详情列提取 `BUG-\d+` |
| 阻塞用例清单（关键词 BLOCKED） | 仅首列为 `TC-` 的行算阻塞；"（无）"等占位行忽略；`disposition` 为处置列 |
| 缺陷列表 | `BUG-\d+` 行全部字段；关闭判据：状态含"已关闭" |
| 各轮次趋势（关键词"趋势"） | 数字列解析为 TrendRow |
| 非功能需求验证（关键词"非功能"） | 存在则解析 NfrRow，供 cp2 摘要 |

回传编码会话的缺陷表 = 缺陷列表中来源用例属于本轮失败集合且未关闭的行；缺陷列表为空而结果表有 ❌ 时，由结果表合成（`id = TC-xx`，`expected = "见 04 用例"`，`actual = 详情列`）。通过率 = Y / (Y + Z)，BLOCKED 不计入（与模板口径一致）。

#### 4.4.12 逐任务机械验证（AC-8.7 字面，X12；D4 反转，需求方裁定 1）

agent 阶段声明 `[stages.per_task]`（`task_file`、`commands`、`max_fix_rounds`）时，编码阶段按任务逐个闭环，而不是全部完成后再验证一次：

1. 任务集 = `task_file`（内置为 `docs/03-tasks.md`）表格中首列为 `T\d+` 的行。
2. Agent 每完成一个任务，以 `STATUS: TASK_DONE` 加 `TASK: T3` 的状态块收尾（4.4.4）；引擎收到后立即按 `commands` 顺序真实执行项目命令（`build`、`lint`、`test`；未配置的项按 X8 记 `COMMAND_NOT_CONFIGURED`，不静默），采集退出码写 `command_runs`（`stage_id` 带任务号，如 `code#T3`）。
3. 全部退出码 0 → resume 同一会话，消息 `[继续] 任务 T3 验证通过，继续下一任务`；任一非 0 → `task_rounds["code#T3"] += 1`，不超过 `max_fix_rounds`（2）时 resume 并发送 `[修复指令] 任务 T3 验证失败（第 k/2 次）` 加输出尾部；超过 → NeedsAttention（`task_validation_exhausted{taskId}`，4.4.5）。未通过验证的任务不得进入下一任务：后续 `TASK_DONE` 若报告的任务不在任务集或跳过了未通过的任务 → 反馈"任务 T2 尚未通过验证"。
4. Agent 以 `STATUS: DONE` 收尾时，引擎核对任务集中每个 ID 都已报告并通过验证；缺失 → NeedsAttention（`task_validation_exhausted{taskId: null, missing: [...]}`），不进入后续阶段。
5. 全部任务通过后，线性后继 `tasks_check`（03 无 ☐）→ `build` → `lint` → `unittest` 作为阶段末的**全量运行一次**（SRS 状态图 C5 → S6 "全部任务完成，最终全量运行全绿"）。

逐任务计数与 on_fail 轮次是两套计数：前者存在 `runs.rounds_json` 的 `code#T3` 键下，不影响熔断轮次；状态机单测覆盖"逐任务推进、非 0 回传 ≤ 2 次、通过才进入下一任务、全部完成后全量运行"。

### 4.5 Rust 门禁（`gate`）

#### 4.5.1 公共 Markdown 解析（`gate::markdown`，宽容、只依赖模板结构特征）

| 函数 | 行为 | 与 specpilot.py 的关系 |
|------|------|------------------------|
| `read_doc(docs, rel, problems)` | 文件缺失 → `Problem{MISSING_FILE, params{path}}` 并返回 None | 相同（问题改为码加参数，评审 P1-14） |
| `extract_section(text, keyword, level: Option<u8>)` | 第一个标题级别为 `level`（None 为任意级别，且至少 `##`）且含 keyword 的标题行起，到下一个级别不深于它的标题行止；`level = Some(3)` 时严格锚定三级子节（评审 P0-2） | Python 只有 `level = None` 的行为，保留并扩展 |
| `table_rows(section)` | 以竖线开头且结尾的行按未转义竖线切分并 trim，跳过分隔行 | 相同 |
| `requirement_ids(srs)` | 表格首列完全匹配 `FR-\d+` 或 `NFR-\d+` 的集合 | 相同 |
| `acceptance_ids(srs)` | 全文 `AC-\d+(\.\d+)?` 集合 | 新增 |
| `task_ids(tasks)` | 表格首列 `T\d+` 的集合（供 4.4.12 与 G3-9） | 新增 |
| `self_check_unchecked(text)` | `- [ ]` 行数 | 新增（自检勾选） |
| `has_unchecked_task(text)` | 含 `☐` | 相同 |
| 换行 | 解析前统一 `\r\n` 为 `\n` | Python splitlines 等价 |

#### 4.5.2 声明式门禁规格

```rust
pub struct GateSpec {
    pub required_files: Vec<String>,
    pub required_headings: Vec<HeadingRule { file: String, keywords: Vec<String> }>,
    pub non_empty_columns: Vec<ColumnRule { file: String, id_pattern: String, min_cols: usize, label: String }>,
    pub non_empty_sections: Vec<SectionRule { file: String, level: u8, keyword: String }>,   // 仅 ctx.require_assumptions 时评估（G1-5）
    pub coverage: Option<CoverageSpec {
        matrix_file: String, check_missing_rows: bool, check_ac: bool,
        check_interfaces: Option<InterfaceRule { design_file: String, design_heading: String }>, check_assertion_column: bool,
        task_map_file: Option<String>,                                  // "任务与需求对照"核对（G3-9）
    }>,
    pub report: Option<ReportSpec { file: String, require_conclusion: bool, require_no_failures: bool, require_blocked_handled: bool, readme_if_from_scratch: bool, require_not_tripped: bool }>,
    pub unchecked_tasks_file: Option<String>,
    pub self_check_files: Vec<String>,
}
pub struct GateContext { pub root: PathBuf, pub docs: PathBuf, pub tripped: bool, pub require_assumptions: bool }   // 无 lite 路径（v1 只有完整级，需求方裁定 3）
pub struct Problem { pub code: String, pub params: serde_json::Value, pub file: String, pub line: Option<u32> }   // 码 + 结构化参数，文案在前端 i18n（评审 P1-14）
pub struct GateReport { pub passed: bool, pub problems: Vec<Problem>, pub skipped: Option<SkipReason> }
pub fn evaluate(spec: &GateSpec, ctx: &GateContext) -> GateReport;   // 四道内置门禁 = 四个 GateSpec 实例，同一评估器
```

`Problem.code` 取值与前端文案键的对应：`MISSING_FILE{path}`、`MISSING_HEADING{file, keyword}`、`EMPTY_COLUMN{file, id, label}`、`EMPTY_SECTION{file, keyword}`、`MISSING_TABLE{file, keyword}`、`REQ_NOT_MENTIONED{file, id}`、`COVERAGE_GAP{row}`、`COVERAGE_ROW_MISSING{id}`、`INTERFACE_UNCOVERED{name}`、`ASSERTION_EMPTY{tc}`、`TASK_MAP_MISSING{id}`、`TASK_UNCHECKED{count}`、`CONCLUSION_MISSING{}`、`CONCLUSION_NEGATIVE{text}`、`REPORT_INCONSISTENT{failed}`、`BLOCKED_UNHANDLED{count, tcIds}`、`TRIPPED{}`、`README_MISSING{}`、`SELF_CHECK_UNCHECKED{file, count}`；前端 `t('gate.<code>', params)` 渲染，冻结用例据此断言码与参数而不是中文串。

#### 4.5.3 规则表与反例

gate 1（SRS 完整性，`requirements` 阶段后）

| 规则 | 检查 | 反例（应报的 `Problem` 码与参数） |
|------|------|--------------------|
| G1-1 必需文件 | `docs/01-srs.md` 存在 | 缺失 → `MISSING_FILE{path: docs/01-srs.md}` |
| G1-2 必需章节 | 二级及以上标题含：项目概述、用例、业务流程、功能需求、非功能需求、系统边界、待确认 | 只有功能需求无"非功能需求" → `MISSING_HEADING{file: 01-srs.md, keyword: 非功能需求}` |
| G1-3 FR 列非空 | 首列 FR-n 的表格行至少 5 列且末列非空 | FR-3 行末列为空 → `EMPTY_COLUMN{file: 01-srs.md, id: FR-3, label: 验收标准}` |
| G1-4 NFR 列非空 | 首列 NFR-n 的行至少 4 列且末列非空 | 验证方式为空 → `EMPTY_COLUMN{id: NFR-2, label: 验证方式}` |
| G1-5 假设表（仅 `ctx.require_assumptions`，即澄清耗尽时） | **锚定三级标题**：`extract_section(text, "已按默认值处理的假设", Some(3))` 取标题级别为 3 且含该关键词的子节（模板原文 `### 7.2 已按默认值处理的假设`），区间到下一个级别不深于 3 的标题止，因此不会把 7.1 待确认表算进来（评审 P0-2，需求方裁定 5）；子节内至少 1 行表格数据行 | 7.1 有行、7.2 为空 → `EMPTY_SECTION{file: 01-srs.md, keyword: 已按默认值处理的假设}` |

gate 2（设计覆盖，`design` 阶段后）

| 规则 | 检查 | 反例 |
|------|------|------|
| G2-1 必需文件 | 01-srs.md、02-design.md | 缺 02 → `MISSING_FILE{path: docs/02-design.md}` |
| G2-2 对照表存在 | 02 全文含"需求覆盖对照表" | 无 → `MISSING_TABLE{file: 02-design.md, keyword: 需求覆盖对照表}` |
| G2-3 逐条落点 | SRS 每个 FR / NFR 在对照表首列出现（词边界，FR-10 不算覆盖 FR-1） | 表中缺 FR-12 → `REQ_NOT_MENTIONED{file: 02-design.md, id: FR-12}` |
| G2-4 自检勾选 | 02 的 `- [ ]` 行数为 0 | 有未勾选 → `SELF_CHECK_UNCHECKED{file: 02-design.md, count}` |

gate 3（编码前一致性，`freeze` 阶段后；v1 只有完整级路径，无 lite 变更分支）

| 规则 | 检查 | 反例 |
|------|------|------|
| G3-1 必需文件 | 03-tasks.md、04-test-cases.md | 缺 → `MISSING_FILE{path}` |
| G3-2 需求可追溯 | SRS 每个 FR / NFR 在 04 全文出现 | FR-7 未出现 → `REQ_NOT_MENTIONED{file: 04-test-cases.md, id: FR-7}` |
| G3-3 矩阵节存在 | 04 含标题"覆盖矩阵"的章节 | 无 → `MISSING_TABLE{file: 04-test-cases.md, keyword: 覆盖矩阵}` |
| G3-4 缺口行 | 矩阵行含 "—"、❌ 或"缺口" | `FR-3 … — … ❌ 缺口` → `COVERAGE_GAP{row: FR-3}` |
| G3-5 整行缺失（修正 ③） | SRS 每个 FR / NFR 必须有首列匹配的矩阵行，且用例列非空非 "—"，覆盖列无 ❌ | 矩阵根本没有 FR-7 行 → `COVERAGE_ROW_MISSING{id: FR-7}` |
| G3-6 AC 级覆盖 | SRS 出现的每个 AC-x.y 在矩阵首列出现 | AC-8.13 无行 → `COVERAGE_ROW_MISSING{id: AC-8.13}` |
| G3-7 接口覆盖 | 02 "接口定义"表首列每个接口名在 04 用例清单节出现（词边界） | `send_message` 无引用 → `INTERFACE_UNCOVERED{name: send_message}` |
| G3-8 断言强度 | 04 用例清单每行末列非空 | TC-07 末列为空 → `ASSERTION_EMPTY{tc: TC-07}` |
| G3-9 任务对照（`tasks` 阶段后复用） | 03 "任务与需求对照"含 SRS 每个 FR / NFR | 缺 NFR-3 → `TASK_MAP_MISSING{id: NFR-3}` |
| G3-10 自检勾选 | 03、04 的 `- [ ]` 为 0 | 有未勾选 → `SELF_CHECK_UNCHECKED{file, count}` |

gate final（收敛核对，`final` 阶段）

| 规则 | 检查 | 反例 |
|------|------|------|
| GF-1 必需文件 | 00～06 七个文件 | 缺 05 → `MISSING_FILE{path: docs/05-dev-doc.md}` |
| GF-2 任务全勾选 | 03 不含 `☐` | T3 为 ☐ → `TASK_UNCHECKED{count}` |
| GF-3 覆盖矩阵 | 同 G3-4、G3-5 | 见上 |
| GF-4 结论存在 | 06 有 `- **结论**：` 行 | 无 → `CONCLUSION_MISSING{}` |
| GF-5 结论肯定（修正 ①） | 结论含肯定短语（"可交付"或"全部通过"）且不含否定标记（不可交付、不得交付、进入修复循环、存在失败、存在 BLOCKED、需补环境补跑、用户决策） | "存在失败用例，进入修复循环（第 2/5 轮），当前不可交付" → `CONCLUSION_NEGATIVE{text}`（Python 因子串"可交付"误放行） |
| GF-6 结论与事实一致（修正 ①） | 06 结果表无 ❌ 行；概要数字与结果表行数一致 | 结论写可交付但结果表有 ❌ → `REPORT_INCONSISTENT{failed}` |
| GF-7 BLOCKED 已处置（修正 ②） | 第 4 节每条 TC- 行的处置列以 `DOC_BLOCKED_ACCEPTED` 的固定前缀 `用户已接受（运行 ` 开头（精确前缀匹配，与写回器共用常量，评审 P1-14），或含补跑结果（✅ 或 ❌，06 模板规定的处置写法） | 处置为空 → `BLOCKED_UNHANDLED{count, tcIds}`；处置"用户已接受（运行 r-20270101-1，2027-01-01）" → 通过（Python 一律阻断） |
| GF-8 熔断未解除 | `ctx.tripped` 为假 | 为真 → `TRIPPED{}` |
| GF-9 README | 05 含"从零新建"且项目根无 README.md → 报 | `README_MISSING{}` |
| GF-10 自检勾选 | 06 的 `- [ ]` 为 0 | 有未勾选 → `SELF_CHECK_UNCHECKED{file: 06-test-report.md, count}` |

四个已知缺陷的修正对照：

| 缺陷 | Python 行为 | Rust 行为 | 反例夹具（`tests/fixtures/docs/`） |
|------|-------------|-----------|----------|
| ① 结论"不可交付"放过 | `"可交付" in 结论` 子串匹配 | 先否定标记、再肯定短语，并核对结果表（GF-5、GF-6） | `final_conclusion_negative/`：结论"当前不可交付" |
| ② BLOCKED 无接受通路 | 第 4 节任何 TC- 行都阻断 | 处置列以文档契约前缀开头或含补跑结果即视为处置（GF-7），接受文本由 `resolve_checkpoint('accept_blocked')` 写回 | `final_blocked_accepted/`：处置列"用户已接受（运行 r-20270101-1，2027-01-01）" |
| ③ 矩阵整行缺失不报 | 只扫描已存在的缺口行 | 按 SRS 编号逐条核对矩阵行（G3-5、G3-6） | `gate3_missing_row/`：删除等价夹具的 FR-7 行 |
| ④ 轮次被单次成功清零 | `test` 子命令退出码 0 即 `rounds = 0` | 轮次由引擎持有，只在失败评估时 +1、只在 reset 与新循环实例清零（7.3）；命令成功不触碰 | 状态机测试：第 2 轮失败后 build 成功，断言 rounds 仍为 2 |

#### 4.5.4 对齐测试（AC-8.13）

- 夹具：`src-tauri/tests/fixtures/docs/` 下自编等价夹具（不复制 skill 仓库文件，遵守 constitution）；每道门禁一个正例目录、每条规则一个反例目录、四个缺陷各一个反例目录；G1-5 的反例夹具为"7.1 有行、7.2 为空"（评审 P0-2）。
- 对齐：测试读取环境变量 `SPECPILOT_SKILL_DIR`（指向本地或 CI checkout 的 skill 仓库）时额外对 `examples/todo-cli/docs` 跑四道门禁，断言 `passed = true` 且 `problems` 为空（与 `specpilot.py gate 1/2/3/final` 的通过结论一致），并补一例"真实 SRS 清空 7.2 后 G1-5 报 `EMPTY_SECTION`"；未设置时跳过并在报告中注明。CI 矩阵 checkout 公开 skill 仓库并设置该变量，因此对齐测试在 CI 真实执行（评审 P2-13）。
- `ctx.tripped` 由调用方传入（运行中来自 `runs.tripped`；独立测试夹具显式给定 `false`，对应 todo-cli 无状态文件时 Python 的行为）。

### 4.6 自定义流水线：TOML 契约与内置定义

#### 4.6.1 TOML schema（SRS 4.3 契约加 11.1 的扩展点）

```toml
[meta]
id = "my-pipeline"              # ^[a-z0-9][a-z0-9-]{1,63}$，与文件名 <id>.toml 一致
name = "我的流水线"
version = "0.1.0"
max_fix_rounds = 3              # on_fail 缺省轮次上限
enabled = true

[[stages]]
id = "requirements"             # 唯一
name = "需求分析"
kind = "agent"                  # agent、command、gate、checkpoint、review
ui_group = "requirements"       # 阶段条分组（可选，缺省 = id）
session = "new"                 # "new" 或 "reuse:<stage-id>"（同一 isolation 模式）
isolation = "project"           # "project" 或 "context_dir"
max_clarifications = 2          # 0 = 不允许 NEED_INPUT
timeout_secs = 1800
inputs = ["docs/00-constitution.md", "docs/lessons.md?"]   # "?" 结尾为可选；规范化后必须位于项目根内
prompt = """
{{skill:references/01-srs-template.md}}
项目约束：
{{input:docs/00-constitution.md}}
需求：{{requirement}}
"""
outputs = ["docs/01-srs.md"]
on_fail = { target = "requirements", max_rounds = 2, on_exhausted = "pause" }

[stages.gates]
required_files = ["docs/01-srs.md"]
required_headings = [{ file = "docs/01-srs.md", keywords = ["项目概述", "功能需求"] }]
non_empty_columns = [{ file = "docs/01-srs.md", id_pattern = "FR-\\d+", min_cols = 5, label = "验收标准" }]

[[stages]]
id = "confirm"
name = "确认需求"
kind = "checkpoint"
document = "docs/01-srs.md"
accept_blocked = false
[[stages.summary]]
title = "按默认值处理的假设"
from = "doc:docs/01-srs.md@3:已按默认值处理的假设"   # @3: 限定三级标题
[[stages.reject_targets]]
id = "revise"
label = "要求修改"
target = "requirements"          # 回边
requires_text = true
reset_rounds = false

[[stages]]
id = "design-review"
name = "对抗式评审"
kind = "review"
inputs = ["docs/01-srs.md", "docs/02-design.md"]
prompt = "仅依据当前目录中的两份文档，输出评审发现表（F-1 起）。"
target = "design"
max_rounds = 2

[[stages]]
id = "test"
name = "单元测试"
kind = "command"
command = "{{project.commands.test}}"
cwd = "project"               # project 或 worktree
when = ["git_repo"]           # 可选条件；不满足则 Skipped 并记录
on_fail = "requirements"      # 字符串简写 = { target, max_rounds = meta.max_fix_rounds }

[[stages]]
id = "fix"
name = "修复"
kind = "agent"
entry = "on_fail"             # 正常路径跳过，只能经 on_fail 进入；可位于 on_fail 来源之后
session = "reuse:code"
prompt = "根据以下失败输出修复代码。"
inputs = []
```

#### 4.6.2 校验（`pipeline::validate`，AC-9.2）与启动前 preflight

| 规则 | 错误码 | 定位 |
|------|--------|------|
| TOML 可解析 | `PIPELINE_INVALID`（TOML 错误） | 行、列、字段路径 |
| `meta.id` 格式与文件名一致；阶段 id 唯一 | `DUPLICATE_STAGE_ID`、`INVALID_ID` | 字段路径 |
| `on_fail.target`、`reject_targets.target`、`review.target` 引用存在的阶段 | `DANGLING_STAGE_REF` | 字段路径 |
| `on_fail.target` 位于来源阶段之后时，目标必须是 `entry = "on_fail"` 的阶段（修复阶段）；否则只能是回边。**不存在任何前向跳转字段**（评审 P1-20，需求方裁定 2） | `INVALID_ON_FAIL_TARGET` | 字段路径 |
| `entry = "on_fail"` 的阶段必须被至少一个 `on_fail.target` 引用（否则不可达） | `UNREACHABLE_STAGE` | 字段路径 |
| `reuse:<id>` 指向更早的 agent 阶段，且 isolation 模式与本阶段相同（跨 cwd 续聊不可靠，评审 P1-7） | `INVALID_SESSION_REF` | 字段路径 |
| 变量名属于 4.6.4 的集合；`{{input:…}}` 列于 `inputs` 且规范化后位于项目根内；`{{skill:…}}` 规范化后位于 skill 目录内（评审 P1-10，需求方裁定 15） | `UNKNOWN_VAR`、`VARS_MISSING`、`PATH_OUTSIDE_PROJECT`、`PATH_OUTSIDE_SKILL` | 模板内偏移换算行号 |
| 至少一个 agent 阶段 | `NO_AGENT_STAGE` | 文档级 |
| `kind=gate` 必须有 `[stages.gates]`；`kind=command` 必须有 `command`；`kind=checkpoint` 必须有 `document`；`per_task` 只能用于 agent 阶段 | `MISSING_FIELD` | 字段路径 |

返回 `ValidationError{code, line, col, field_path, params}`；前端按 `code` 取中文说明并定位到表单字段或源码行。`list_pipelines` 只返回 `enabled` 且校验通过的项（AC-9.5）。

启动前 preflight（`start_run` 内，评审 P1-13，需求方裁定 8）：解析定义中引用的全部 `{{skill:…}}` 路径，逐个在本次运行的 Skill 快照中检查存在性；缺失 → `SKILL_FILES_MISSING{files: [...], version: <commit>}`，错误列明缺失文件并指向当前 skill 版本。模板清单不硬编码在应用里：skill 新增或改名模板时，只有引用它的定义受影响（评审 P1-13）。

#### 4.6.3 内置 SpecPilot 定义（`src-tauri/pipelines/specpilot.toml`，`include_str!` 嵌入，只读，`id = "specpilot"`、`version = "1.0.0"`、`max_fix_rounds = 2`）

| # | id | kind | entry | 会话 / 隔离 | 输入 | 产出 | 门禁 | on_fail | ui_group |
|---|----|------|-------|--------------|------|------|------|---------|----------|
| 1 | bootstrap | agent | normal | new / project | 需求、`{{skill:SKILL.md}}`、AGENTS.md?、README*?、.github/workflows/*?、docs/lessons.md? | docs/00-constitution.md | required_files 00 | bootstrap(2, pause) | bootstrap |
| 2 | requirements | agent | normal | new / project，澄清 2 轮 | 00-constitution、lessons?、01 模板 | docs/01-srs.md | gate 1（G1-1～G1-5） | requirements(2, pause) | requirements |
| 3 | cp1 | checkpoint | normal | document 01-srs | 摘要 4 块（4.4.7） | — | — | reject revise → requirements | cp1 |
| 4 | tag_srs | command | normal | `git tag srs-baseline-{{run.date}}-{{run.id.short}}`，when `[git_repo, outputs_committed]`，continue_on_fail | — | — | — | — | cp1 |
| 5 | design | agent | normal | new / project | 01-srs、02 模板 | docs/02-design.md | gate 2（G2-1～G2-4） | design(2, pause) | design |
| 6 | review | review | normal | new / context_dir | 01-srs、02-design | 发现表（状态块 FINDINGS） | — | target design(2)，耗尽 → NeedsAttention | review |
| 7 | tasks | agent | normal | reuse:design / project | 02-design、03 模板 | docs/03-tasks.md | required_files 03；task_map（G3-9）；self_check 03 | tasks(2, pause) | tasks |
| 8 | freeze | agent | normal | new / context_dir | 01-srs、02-design、04 模板 | docs/04-test-cases.md | gate 3（G3-1～G3-8、G3-10） | freeze(2, pause) | freeze |
| 9 | code | agent | normal | new / project，per_task{task_file: 03-tasks, commands: [build, lint, test], max_fix_rounds: 2} | 02-design、03-tasks、`{{run.case_ids}}`、coding-checklist | 05-dev-doc.md | —（逐任务验证见 4.4.12） | — | code |
| 10 | tasks_check | gate | normal | — | — | — | unchecked_tasks 03；required_files 05 | code(2, pause) | code |
| 11 | fix | agent | **on_fail** | reuse:code / project | 缺陷表（引擎注入） | — | — | — | code |
| 12 | build | command | normal | `{{project.commands.build}}` | — | — | — | code(3, pause) | code |
| 13 | lint | command | normal | `{{project.commands.lint}}` | — | — | — | code(3, pause) | code |
| 14 | unittest | command | normal | `{{project.commands.test}}` | — | — | — | code(3, pause) | code |
| 15 | test | agent | normal | **new / project**（会话 T2，项目根） | 04-test-cases、06 模板、项目命令 | docs/06-test-report.md | report：require_no_failures | fix(5, trip) | test |
| 16 | final | gate | normal | — | 全部产物 | — | gate final（GF-1～GF-10） | code(2, pause)；问题全为 BLOCKED_UNHANDLED 时进入 cp2 | test |
| 17 | cp2 | checkpoint，accept_blocked | normal | document 06 | 摘要 5 块（4.4.7） | — | — | new_requirement → requirements；new_defect → test（reset_rounds）；rerun_blocked → test（轮次不变） | cp2 |
| 18 | tag_delivered | command | normal | `git tag delivered-{{run.date}}-{{run.id.short}}`，when `[git_repo, outputs_committed]`，continue_on_fail | — | — | — | — | cp2 |
| 19 | retro | agent | normal | new / project | `{{run.summary}}`、lessons.md?、05-dev-doc | docs/lessons.md | required_files lessons | retro(1, pause) | retro |

说明：线性顺序是 code → tasks_check → fix（entry = on_fail）→ build → lint → unittest → test——首次通过时 fix 被略过，build / lint / unittest 即编码阶段末的全量运行；test 失败经回边进入 fix，完成后沿线性顺序重跑回归命令再回到 test，不需要任何前向跳转（评审 P1-20 / P0-1）。第 12～14 阶段的命令为空时按 X8 显式记录 `COMMAND_NOT_CONFIGURED`；tag 规则见 4.4.7；启动前的"非 git 仓库是否初始化"由启动弹层用 `check_git_repo` 预检并询问，不作为阶段。

#### 4.6.4 模板变量（`pipeline::template`）

| 变量 | 来源 | 缺失处理 |
|------|------|----------|
| `{{skill:<rel>}}` | 运行期快照 `runs/<runId>/skill/<rel>` 全文内联，记入清单（origin = Skill）；`rel` 规范化后必须位于快照目录内 | 校验期 `PATH_OUTSIDE_SKILL` / `VARS_MISSING`；启动前 preflight 报 `SKILL_FILES_MISSING`；运行期快照损坏 → 阶段 Failed |
| `{{input:<rel>}}` | 项目文件全文内联；支持 glob，多匹配按路径排序拼接；`?` 结尾为可选；`rel` 规范化后必须位于项目根内 | 越界 → `PATH_OUTSIDE_PROJECT`；必填缺失 → 校验报错；可选缺失 → 省略并在清单标记 |
| `{{project.name}}` | 项目记录 | — |
| `{{project.commands.build}}`、`lint`、`test` | 项目命令配置（探测或手改） | 未配置渲染为空串 → command 阶段 Skipped 并记录 |
| `{{requirement}}` | 运行需求原文 | — |
| `{{run.id}}`、`{{run.id.short}}`、`{{run.date}}`、`{{run.summary}}`、`{{run.case_ids}}` | 运行记录；`id.short` 为去掉 `r-` 的运行 id（如 `20270101-1`），`date` 为 `YYYYMMDD`，summary 为引擎生成的各阶段耗时、尝试次数、轮次、命令结果表，case_ids 为 04 用例清单的"ID + 来源需求"表（供编码阶段引用，评审 P2-16） | — |

渲染器只做字符串替换，不执行任何表达式；未知变量在校验期报 `UNKNOWN_VAR`。变量集合只保留内置定义实际使用的项（需求方裁定 3）。`preview_template` 用当前项目与样例需求渲染，返回渲染结果与输入清单（AC-9.4）。

### 4.7 Skill 源管理（`skill`）

| 项 | 设计 |
|----|------|
| 目录布局 | 检出目录 `<app_data>/skills/spec-pilot/`（含 .git）；临时目录 `<app_data>/skills/.tmp-<时间戳>/`（启动时清理残留，评审 P1-4）；运行快照 `<app_data>/runs/<runId>/skill/`（只复制 `.agents/skills/spec-pilot/`） |
| 拉取 `pull_skill` | 按镜像顺序（默认 Gitee `master` → GitHub `main`，设置可改）执行"探测 → 克隆 → 校验 → 原子替换"；克隆到临时目录成功后整目录替换，避免半克隆状态；`pull_skill` 与 `pin_for_run` 共用 `SkillManager` 内的互斥锁，替换目录的窗口内不会拷出半成品快照（评审 P1-4） |
| 超时（两级） | 可达性探测 `TcpStream::connect_timeout(host:443)` 5s，失败立即切换并记录 `SKILL_MIRROR_UNREACHABLE{mirror}`；下载 `-c http.lowSpeedLimit=1 -c http.lowSpeedTime=15`（15s 无进度中止）加总体 20s；每镜像最多 25s，Gitee 不可达时 5s 内切换、GitHub 成功后总耗时小于 30s（AC-7.2）；更新拉取总体放宽到 120s（可达后的大仓库下载超时与连接超时分开） |
| git 调用 | `git -c core.askPass= clone --depth 1 --single-branch --branch <branch> <url> <dir>`，环境 `GIT_TERMINAL_PROMPT=0`；使用 4.3.5 的 EnvPolicy（代理变量保留） |
| 结构校验 | 只要求 `SKILL.md` 存在（AC-7.5 字面，评审 P1-13，需求方裁定 8）；缺失 → `SKILL_INVALID_DIR{missing: [SKILL.md]}`。模板与清单文件的存在性不在这里硬编码，交给 4.6.2 的 preflight 按定义引用逐个校验 |
| 版本 | `git rev-parse --short HEAD` 与 `git log -1 --format=%cs` → 顶栏"a1b2c3 · Gitee"；本地目录源以内容 sha256 前 7 位代替 commit，显示"本地 · /path" |
| 更新检查 `check_skill_update` | `git ls-remote <url> <branch>`（10s）与本地 HEAD 比较 → `update_available` 或 `up_to_date`；更新走与首次拉取相同的"克隆到临时目录 + 原子替换" |
| 版本锁定 `pin_for_run` | 运行启动时把当前源（检出目录或本地目录）复制为快照并记录 commit；所有 `{{skill:…}}` 只读快照，运行期间更新 Skill 不影响进行中的运行（AC-7.6）；随后执行 preflight（4.6.2） |
| 本地目录源 `set_skill_source` | 校验同"结构校验"（路径指向含 SKILL.md 的目录）；缺 `SKILL.md` → 标红并拒绝启用（AC-7.5） |
| 离线 | 已有检出或本地目录即可用，不发起网络请求（AC-7.4）；仅"拉取 / 检查更新"联网 |

### 4.8 worktree 并行与调度

| 项 | 设计 |
|----|------|
| 调度器 `scheduler` | `Semaphore(max_parallel)`（默认 3，设置 `general.max_parallel`，对后续启动的运行生效）+ 运行注册表 `HashMap<RunId, RunHandle{cancel_tx, status}>`；许可只在 Running 期间持有（含阶段级等待澄清），到检查点、熔断、待介入、中断时释放，继续时重新取许可（可能再次显示"排队中"）；排队中的运行可直接取消（7.1） |
| 隔离互不串扰 | 每运行独立 RunActor；所有事件与 DTO 带 `run_id`；Agent 会话 cwd 为各自根目录 |
| 同项目第二个运行 | `start_run` 发现该项目有活动运行且 `useWorktree = true` → `WorktreeManager::create`；非 git 项目 → `GIT_NOT_REPO`，弹层提供"初始化 Git"（`git_init`）后重试（AC-10.4） |
| 分支与路径 | 分支 `workbench/<runId>`（如 `workbench/r-20270101-2`）；路径 `<app_data>/worktrees/<项目路径哈希>/<runId>`（D2：不放在项目目录内，主工作区 `git status` 无新增改动） |
| 创建 | `git worktree add -b <branch> <path> HEAD`（基于主工作区当前 HEAD，不含未提交改动，弹层明确提示） |
| 定位与恢复 | `runs.worktree_path` 持久化；`git worktree list --porcelain` 核对，缺失时 `git worktree add <path> <branch>` 重建 |
| 运行期 | worktree 运行的所有阶段以 worktree 路径为项目根；选中该运行时代码区文件树、终端 cwd、Git 面板切到 worktree |
| 快照提交（评审 P0-1 / P1-11，需求方裁定 4） | **仅 worktree 运行**：引擎在每个声明了 `outputs` 且已 Passed 的阶段结束后，于 worktree 内执行 `git add -A` 后 `git commit -m "specpilot(<stage-id>): <阶段名>"`（无变更则跳过并记录 `snapshot_commit{stage, skipped: no_changes}`）；遵守项目 `.gitignore`，不提交任何引擎状态文件（工作台不向项目目录写状态文件，6.4）；Agent 自己做的提交保持原样。由此分支必然有提交，`--ff-only` 合并不再空转。**主工作区运行绝不自动提交**，tag 阶段据 `outputs_committed` 决定打 tag 还是记 `OUTPUTS_NOT_COMMITTED`（4.4.7） |
| 合并入口 | Git 面板"分支"区列出 `workbench/*` 与运行状态；`git_merge_ff(projectId, branch)` 先 `git rev-list --count HEAD..<branch>`，为 0 → `GIT_NOTHING_TO_MERGE`（分支没有新提交）；`--ff-only` 成功 → merged；非快进 → 试探 `git merge --no-commit --no-ff`，冲突则 `git diff --name-only --diff-filter=U` 列出冲突文件并 `git merge --abort`，无冲突则完成合并提交；主工作区有未提交改动 → `GIT_FAILED`；前端二次确认（4.9.4） |
| 清理 | `cleanup_worktree(runId, deleteBranch)` → `git worktree remove --force` 与可选 `git branch -D`；取消运行时保留 worktree 供查看；项目打开时对账并清理已删除运行的 worktree |
| 退化 | 非 git 项目第二个运行被拒绝并提示；跨项目并行不需要 git |

### 4.9 工作区

#### 4.9.1 文件树（`workspace::tree`）

- 遍历：`ignore::WalkBuilder(root)`，`.hidden(!show_hidden)`、`.git_ignore(true)`、`.global_git_ignore(true)`、`.parents(true)`、`.require_git(false)`（非 git 项目也遵循 .gitignore）、`.ignore(true)`；默认只额外隐藏 `.git` 与 `node_modules`（SRS AC-4.1 字面，评审 P2-4），不硬编码 `target` / `dist` / `build`——其余交给 .gitignore 与"显示隐藏文件"开关。
- 执行：`spawn_blocking` 中单次遍历，输出 `FileEntryDto{path, isDir, size, mtimeMs}`（相对路径、`/` 分隔）按路径排序；前端构建树并只渲染可见节点（`@tanstack/react-virtual`）；缓存键为 `(projectId, showHidden)`，结构性变更后 1s 内重遍一次。
- 预算：1 万文件遍历不超过 1.2s（8.1.1）。

#### 4.9.2 读写、监听与快速打开

| 项 | 设计 |
|----|------|
| 读 `read_file` | 边界检查（8.3）→ 大小超过 2MB → `FILE_TOO_LARGE`；前 8KB 含 NUL 或非法 UTF-8 → `FILE_BINARY`；否则返回内容（`\r\n` 归一为 `\n`）、原换行风格 `eol`、`mtimeMs`、按扩展名推断的 `language` |
| 写 `write_file` | 边界检查 → 路径属于活动运行的冻结产物（`RunDto.frozenOutputs`，4.4.7）→ `FILE_FROZEN` → `expectedMtime` 与磁盘不一致 → `FILE_MODIFIED_ON_DISK`；原文件为 crlf 则写回 CRLF，新文件跟随平台（constitution：读取兼容 CRLF，写出跟随平台） |
| 监听 `workspace::watch` | `notify::recommended_watcher` 递归监听当前代码区根目录；事件在后端先过与文件树相同的 `ignore` 匹配器（`ignore::Ignore::matched_path_or_any_parents`，命中 .gitignore 的路径不发），再 200ms 合并为 `workspace://changed{changes[{path, kind: created 或 modified 或 removed}]}`；前端据此**立即**增量更新树（满足 AC-4.7 的 1s），对已打开且无未保存改动的 Tab 自动重载、对有未保存改动的 Tab 显示"文件已在磁盘上修改"横幅（AC-4.5）；结构性变更触发的节流重遍历（1s 内一次）结果到达后以其为准覆盖增量结果（评审 P2-5） |
| 快速打开 | 前端对 `WorkspaceStore.entries` 的文件路径做子序列匹配（文件名权重高于目录），输入防抖 50ms，≥2 字符触发，回车打开首个结果（AC-4.8）；`@` 补全复用同一索引 |

#### 4.9.3 命令运行器与项目命令探测（`commands`）

```rust
pub struct CommandSpec { pub argv: Vec<OsString>, pub shell: Option<ShellKind>, pub cwd: PathBuf, pub env: EnvPolicy, pub timeout: Duration, pub label: String, pub run_id: Option<String>, pub stage_id: Option<String> }
pub enum ShellKind { PosixLogin /* $SHELL -lc */, Cmd /* cmd.exe /C */, Pwsh /* pwsh -NoProfile -Command */, None /* 直接 exec argv */ }
pub struct CommandResult { pub exit_code: Option<i32>, pub duration: Duration, pub skipped: Option<SkipReason>, pub output_path: PathBuf, pub tail: String }
```

- 执行：`platform::proc::spawn_tree`（进程组 / Job Object），stdout 与 stderr 两个读取任务，50ms 或 16KB 合并发 `command://output`，同时经 `Redactor` 追加到 `<app_data>/logs/<logKey>/cmd-<commandId>.log`；结束发 `command://finished` 并写 `command_runs`（命令、cwd、开始时间、退出码、耗时，AC-11.1）。超时 → 杀进程树，`exit_code = None`，反馈标注 TIMEOUT。进程句柄在启动时登记到 RunActor，`cancel_run` 时经 `StopCommand` 杀整棵命令进程树并 `wait`（评审 P1-2）。
- 平台 shell：command 阶段默认 `Cmd`（Windows）或 `PosixLogin`（macOS，登录 shell 以加载用户的 PATH）；定义里 `shell = "pwsh"` 可显式指定。
- 命令为空：渲染后 `argv` 为空 → 不执行，写 `command_runs.skipped_code = COMMAND_NOT_CONFIGURED` 并发 `command://finished`，阶段 Skipped（X8；SRS 7.2-8 澄清：纯文档仓库允许全空，不得静默跳过）；界面文案由前端按码渲染。自定义流水线的 command 阶段写出具体命令时仍要求退出码 0。

项目命令探测 `detect`（`set_project_commands` 可手改，保存在 `projects.commands_json`，SRS 7.2-7）：

| 清单文件 | build | lint | test |
|----------|-------|------|------|
| package.json | `npm run build`（仅当 scripts.build 存在） | `npm run lint`（仅当存在） | `npm test`（仅当 scripts.test 存在） |
| Cargo.toml | `cargo build` | `cargo clippy -- -D warnings` | `cargo test` |
| pyproject.toml 或 setup.py | 无 | `ruff check`（仅当配置了 ruff） | `pytest`（依赖含 pytest）否则 `python -m unittest discover`（存在 tests 目录时） |
| go.mod | `go build ./...` | `go vet ./...` | `go test ./...` |
| Makefile | `make build`（有目标） | `make lint`（有目标） | `make test`（有目标） |

按上表顺序取第一个命中的清单；全部未命中 → 三项为空（合法状态，设置页显示"未配置"）。表中的 `python` / `pytest` 是目标项目自己的测试命令，不是工作台的运行时依赖（工作台不依赖 Python，constitution）。

#### 4.9.4 Git 面板（`gitx`）

| 操作 | git 命令 | 确认 | 结果 |
|------|----------|------|------|
| 状态 | `git status --porcelain=v1 -z` | 否 | 解析为新增 / 修改 / 删除 / 未跟踪 / 重命名（`GitChange`）；非 git → `GIT_NOT_REPO` → 空态与"初始化 Git" |
| diff | `git diff HEAD --no-color -- <path>`（与 HEAD 比，已 `git add` 的文件也能看到差异，评审 P1-12 / 裁定 14）；未跟踪文件读全文按新增渲染 | 否 | 统一 diff 文本 |
| 提交 | `git add -A` 后 `git commit -m <msg>` | 是（列出文件） | 短哈希；发 `git://changed` |
| 放弃 | `git restore --source=HEAD --staged --worktree -- <path>`（同时还原暂存区与工作区到 HEAD，裁定 14）；未跟踪文件删除 | 是（未跟踪文件的删除在确认框中单独列出） | 发 `git://changed` |
| 初始化 | `git init` | 是 | 刷新面板 |
| 分支 | `git for-each-ref refs/heads/workbench --format=...` 加 `git worktree list --porcelain` | 否 | 分支与运行状态 |
| 合并 | 4.8 | 是 | merged 或 conflict |
| 清理 worktree | `git worktree remove --force`、`git branch -D` | 是 | 刷新 |

所有 git 调用环境 `GIT_TERMINAL_PROMPT=0`、`GIT_OPTIONAL_LOCKS=0`，超时 30s；合并冲突只列出不自动解决（AC-5.5）。git 封装单测含"已暂存文件"夹具：`git add` 后 diff 仍显示差异、放弃后暂存区一并还原（评审 P1-12）。

#### 4.9.5 终端（`terminal`）

- shell：macOS 取 `$SHELL`（缺省 `/bin/zsh`）加 `-l`；Windows 取 `pwsh`（存在）否则 `powershell.exe`，参数 `-NoLogo`。cwd 为当前项目根；`cwdRunId` 存在则为该运行的 worktree（AC-6.1）。每个项目一个终端会话（SRS 7.2-10），`terminalKey = "<projectId>:<main 或 runId>"`。
- I/O：`portable_pty::native_pty_system().openPTY(PtySize)` → `slave.spawn_command(cmd)`；reader 线程读 master，经流式 UTF-8 解码后 50ms 合并发 `terminal://output`；`terminal_write` 写 master writer；`terminal_resize` 调 `master.resize(PtySize{rows, cols, 0, 0})`。前端 xterm 配 `@xterm/addon-fit` 自动适配并上报尺寸。
- 清理：关闭项目或退出应用 → `child.kill()`；macOS 对子进程会话组发 SIGHUP 再 SIGKILL 并 `wait`；Windows 在 spawn 后立即把子进程加入 `KILL_ON_JOB_CLOSE` 的 Job Object（`platform::windows.rs`，约 30 行 `windows-sys` 调用，VA-8），关闭句柄即整树结束；pty 启动失败 → `PTY_SPAWN_FAILED` 显示"无法启动终端：<原因>"。清理测试分 `#[cfg(unix)]`（`pgrep`）与 `#[cfg(windows)]`（`tasklist` 加 Job 句柄断言）两套，CI 矩阵两边都执行（评审 P2-15）。

#### 4.9.6 Windows 路径规范（`platform::paths`，评审 P1-21 / 裁定 20）

| 规则 | 设计 |
|------|------|
| 规范化函数 | `normalize(p: &Path) -> PathBuf`：Windows 上 `canonicalize` 后去掉 `\\?\` 前缀，UNC 路径 `\\?\UNC\server\share` 还原为 `\\server\share`，盘符统一为大写；macOS 解析符号链接（`/tmp` → `/private/tmp`）。所有进入数据库、DTO、git / cmd / claude 参数的路径都先经它处理 |
| 等价比较 | `same_path(a, b)`：Windows 比较时不区分大小写并把 `/` 视为 `\`；macOS 按字节比较。`projects.path` 的唯一性、`resolve_in_root` 的前缀检查、冻结产物匹配都用它 |
| 边界检查 | `resolve_in_root(root, rel)`：拒绝绝对路径与 `..`；对已存在的路径取 `canonicalize`，新建文件取父目录；规范化后 `same_path(root, 前缀)` 失败 → `PATH_OUTSIDE_PROJECT`（或 `PATH_OUTSIDE_SKILL`） |
| DTO 边界 | 相对路径在 DTO 中一律用 `/` 分隔；写回文件系统时由 `Path` 处理 |
| 测试 | `#[cfg(windows)]`：UNC 路径、`\\?\` 前缀、盘符大小写不敏感的等价比较、`projects` 表去重；`#[cfg(unix)]`：符号链接逃逸 |

### 4.10 前端架构

#### 4.10.1 视图与路由

- 无路由库：`UiStore.view` 取 `welcome` 或 `workbench`，`workbench.center` 取 `chat` 或 `pipeline`，设置页为覆盖层（`Ctrl+,`），与 SRS 3.2 页面流转图一一对应。
- 组件树：`App → (WelcomeView | Workbench{ TopBar, LeftNav, Center{ChatView | PipelineView}, CodeArea{FileTree, EditorTabs, MarkdownPreview}, BottomPanel{RunTab, GateTab, TerminalTab, GitTab}, InputBar }, SettingsView, LaunchDialog, ConfirmDialog, Toast }`。
- PipelineView：`StageBar`（按 `ui_group` 聚合为 SRS 4.2 的 11 个节点，checkpoint 节点显示 👤，门禁节点显示 ✓ 或 ✗ 与轮次）、`AgentLive`（该运行的 `agent://event` 流渲染，与对话气泡同一套 ToolCard / MarkdownView）、`CheckpointPanel`、`BreakerPanel`、`ClarifyCard`、`AttentionPanel`（待人工介入：按 `RunDto.attention.kind` 渲染按钮，含"这是澄清问题（我来回答）/ 这是完成（继续跑门禁）"，4.4.5）、`TracePanel`（追溯信息）。`entry = on_fail` 的阶段在阶段条上以灰色显示，不计入进度。
- 启动弹层与 Agent 选择器：`AgentStatus.sandbox = unavailable` 时显示醒目横幅（`t('agent.sandboxUnavailable')`），需确认后才可开始（4.3.6）。
- PipelineEditor（设置页"流水线"）：表单与源码双模式，`format_pipeline` 与 `parse_pipeline` 保证切换同步（9.2），校验错误按码取中文说明并定位到字段。
- 文件预览 Tab：单击以斜体标题打开（预览），双击或开始编辑后固定；`Ctrl+W` 关闭；10 个 Tab 切换用编辑器实例池保持小于 100ms；活动运行的冻结产物（`RunDto.frozenOutputs`）以锁图标标示且只读（4.4.7）。

#### 4.10.2 事件订阅与流式批处理

- `lib/events.ts` 的 `subscribe<T>(name, handler)` 封装 `listen`，返回取消函数；每个 store 在初始化时订阅自己关心的事件，卸载时取消。
- `lib/stream.ts` 的 `createBatcher(flushMs = 33)`：事件先入队列，每 33ms（约 30Hz）或队列超过 64 条时 flush；flush 时按 `seq` 去重排序、把同一气泡的 `text_delta` 拼接后一次性写入 store，再由 React 渲染（NFR-2 的端到端延迟不超过 300ms 预算由此保证）。
- 卡片配对：`ToolCallStart` 以 `call_id` 建卡，`ToolCallEnd` 更新状态与退出码，`FileChange` 单独成卡；`Unknown` 渲染"未识别事件"原文卡；`Error` 渲染红色错误卡附"查看日志"（经 `read_agent_log(processRunId)` 读取脱敏后的日志）；`Stopped` 把气泡或阶段标记为"已停止"并保留已生成内容（`chat_messages.status = stopped`，评审 P1-1）；`Completed` 标记完成。
- 滚动：仅在用户位于底部时自动跟随；长会话用 `@tanstack/react-virtual`。

#### 4.10.3 Markdown 与 CodeMirror

- Markdown：`react-markdown` + `remark-gfm`（表格、任务列表）+ `rehype-highlight`（代码块按语言高亮），不启用 `rehype-raw`（Agent 输出不可信，禁止原始 HTML）；链接经 `@tauri-apps/plugin-opener` 打开，`capabilities/default.json` 把 opener 的 scope 限定为 `http://` 与 `https://`（`file:`、自定义协议一律拒绝并在点击时提示，评审 P1-10 / 裁定 15）；流式期间每 100ms 重渲染一次，未闭合的代码块先按纯文本显示，闭合后高亮；`docs/*.md` 的预览切换复用同一组件，Mermaid 块按代码块显示（AC-4.3）。
- CodeMirror：`EditorState` 扩展集 = 基础（行号、括号匹配、搜索、自动补全、历史）+ 按扩展名懒加载的语言包（ts / tsx / js → lang-javascript 的 tsx 或 ts；rs → lang-rust；py → lang-python；md → lang-markdown；json → lang-json；html → lang-html；css → lang-css；toml / yaml / sh → legacy-modes 的 StreamLanguage）+ 主题（从 CSS 变量生成 light / dark 两套 `EditorView.theme`）+ 快捷键（Mod-s 保存、Mod-w 关闭）+ `updateListener` 维护 dirty 状态；字号来自设置（10～20）。
- 保存：`Ctrl+S` → `write_file`；冲突（`FILE_MODIFIED_ON_DISK`）→ 横幅"重新加载 / 保留我的修改"。

#### 4.10.4 i18n、主题、快捷键与三态反馈

- i18n：`src/i18n/zh-CN.ts` 导出 `as const` 文案树，`t(key, params)` 类型安全；组件内不出现中文字面量，`scripts/check-i18n.mjs` 在 CI 扫描 JSX 文本节点；**后端只返回错误码 / 状态码与结构化参数**（`AppError.code`、`Problem.code`、`SkipCode`、`ValidationError.code`、`attention.kind`），中文文案全部在前端：`t('error.<code>')`、`t('gate.<code>', params)`、`t('skip.<code>', params)`（需求方裁定 9，评审 P1-14）；唯一例外是写进项目文档的 `DOC_BLOCKED_ACCEPTED` 常量（4.4.9）。`check-i18n.mjs` 同时断言 `ErrorCode` / `Problem.code` / `SkipCode` 的每个取值都在 i18n 树里有键（评审 P2-2）。`en-US.ts` 以 `typeof zhCN` 约束，v1 显示"English（即将支持）"。
- 主题：`data-theme` 属性加 `tokens.css` 变量（system 时监听 `prefers-color-scheme`），切换立即生效。
- 设置结构：`agents{claude, codex, deepseek}`（model、permission、path；dsh 的 model 可写 `provider/model`）、`skill_source{kind, url, branch, dir}`、`mirror_order[]`、`appearance{theme, editorFontSize}`、`general{maxParallel}`、`language`；修改即 `update_settings`。
- 快捷键：单一 `lib/hotkeys.ts` 注册表（与 SRS 3.2 一致）：Ctrl+Enter 发送、Ctrl+. 停止、Ctrl+S 保存、Ctrl+W 关闭 Tab、Ctrl+K 快速打开、Ctrl+反引号 终端、Ctrl+, 设置、Esc 关闭弹层。
- 三态：`AsyncState<T> = { status: 'idle' 或 'loading' 或 'success' 或 'error', data?, error? }`；`<AsyncBadge>`（进行中）、`<ErrorCard>`（失败，带重试与错误码文案）、`<EmptyState>`（空态，文案来自 i18n）；所有 store 异步动作都写入 `AsyncState`，vitest 校验每个异步字段的类型。

## 5. 关键流程时序图

### 5.1 UC-3 与 Agent 对话（流式 + 停止）

```mermaid
sequenceDiagram
    autonumber
    participant U as 用户
    participant V as ChatView
    participant CS as ChatStore
    participant IPC as Tauri IPC
    participant AS as AgentService
    participant CL as claude 子进程
    U->>V: 输入消息，Ctrl+Enter
    V->>CS: send(text)
    CS->>CS: 乐观入列用户消息，建 pending 气泡（小于 300ms）
    CS->>IPC: invoke send_message(session_id, text)
    IPC->>AS: start(SpawnRequest)
    AS->>CL: spawn（进程组 或 Job Object，prompt 走 stdin）
    AS-->>IPC: ok(message_id)
    IPC-->>CS: resolved
    loop 每行 JSON
        CL->>AS: stream-json 行
        AS->>AS: parse_line 得 AgentEvent
        AS-->>CS: emit agent://event（seq 递增）
    end
    CS->>CS: 增量入缓冲，每 33ms flush 一次
    CS-->>V: 气泡增量渲染 与 工具卡片
    alt 正常完成
        CL->>AS: result 事件 且 退出码 0
        AS-->>CS: emit Completed
        CS->>V: 气泡结束，输入框恢复可用
    else 用户点停止
        U->>V: 点击 停止（Ctrl+.）
        V->>IPC: invoke stop_message(session_id, message_id)
        IPC->>AS: cancel()
        AS->>CL: SIGTERM 进程组，1s 后 SIGKILL，wait 回收
        AS-->>CS: emit Stopped
        CS->>V: 气泡标记 已停止，保留已生成内容
    else 非零退出
        CL->>AS: 退出码 非0 与 stderr 尾部
        AS-->>CS: emit Error（映射错误码）
        CS->>V: 红色错误卡片 与 查看日志
    end
```

### 5.2 UC-5 阶段驱动 + 门禁 + 检查点（含 UC-6）

```mermaid
sequenceDiagram
    autonumber
    participant U as 用户
    participant RV as LaunchDialog 与 PipelineView
    participant EN as PipelineEngine RunActor
    participant DB as Store SQLite
    participant SK as SkillPin
    participant AG as AgentService
    participant GT as GateRunner
    U->>RV: 需求 + Agent + 流水线，点 开始
    RV->>EN: start_run(req)
    EN->>SK: pin_for_run(run_id) 快照 skill
    EN->>DB: 插入 run 与 run_stages（状态 Queued）
    EN-->>RV: run://updated（排队中 到 进行中）
    loop 阶段序列
        EN->>EN: assemble(stage) 渲染模板，生成输入清单
        EN->>DB: 记录 input_manifest，阶段状态 running
        EN->>AG: 新会话 spawn（cwd 为项目根 或 隔离目录）
        AG-->>EN: AgentEvent 流（透传为 run 级事件）
        EN->>EN: 解析状态块 DONE 或 NEED_INPUT
        opt NEED_INPUT 且 澄清轮次 小于 2
            EN-->>U: 澄清问题卡片（第 n/2 轮）
            U->>EN: answer_clarification(text)
            EN->>AG: resume 同一 CLI 会话 + 回答
        end
        EN->>GT: evaluate(stage.gates)
        GT-->>EN: GateReport（Problem 码加参数）
        EN->>DB: gate_results 落库，emit gate://result
        alt 未通过 且 修复次数 未超上限
            EN->>AG: resume 同一会话 + 问题列表（已回传修复 第 k/2 次）
        else 未通过 且 次数用尽
            EN->>DB: 状态 NeedsAttention，等待 resolve_attention
        else 无状态块 且 产物缺失
            EN->>DB: 状态 NeedsAttention（no_status_block），不消耗修复额度
            EN-->>U: AttentionPanel：Agent 最后一条消息 + 两个按钮
            U->>EN: resolve_attention(treat_as_done 或 treat_as_clarification)
        else 通过 且 后继为 checkpoint
            EN->>DB: 状态 WaitingCheckpoint
            EN-->>U: 检查点面板（四块摘要 + 全文入口）
            U->>EN: resolve_checkpoint(confirm 或 revise + 意见)
            alt revise
                EN->>AG: resume 阶段1会话 + 意见，回到需求分析
            else confirm
                EN->>EN: tag_srs 阶段（产物已提交才打 tag，否则记 OUTPUTS_NOT_COMMITTED），进入设计阶段
            end
        end
    end
```

### 5.3 UC-7 缺陷修复循环与熔断

```mermaid
sequenceDiagram
    autonumber
    participant EN as PipelineEngine
    participant AG as AgentService 会话T2 与 会话C
    participant RP as ReportParser
    participant CM as CommandRunner
    participant DB as Store
    participant U as 用户
    EN->>AG: 测试阶段，项目根新会话 T2 执行冻结用例并产出 06-test-report.md
    EN->>RP: parse(报告)
    RP-->>EN: TestReport（failed 列表、blocked 列表、trend）
    loop 轮次 n = 1 到 4（每轮 +1）
        EN->>DB: rounds 加 1，emit run://updated（第 n/5 轮）
        EN->>AG: 修复阶段（经 on_fail 进入），resume 会话 C + 缺陷表
        EN->>CM: 回归命令 build / lint / test（未配置则记 COMMAND_NOT_CONFIGURED）
        CM-->>EN: 退出码（非 0 则回传会话 C）
        EN->>AG: 回归，resume 会话 T2 全量重跑并更新报告
        EN->>RP: parse(报告)
    end
    alt 第 5 轮仍有 失败行
        EN->>DB: status = Tripped，tripped = true
        EN-->>U: 熔断面板（趋势 / 未通过用例 / 根因），不再向 Agent 发指令
        U->>EN: reset_breaker(guidance)
        EN->>DB: rounds = 0，tripped = false，last_guidance
        EN->>AG: 修复阶段 resume 会话 C + 新指引
    else 无失败行
        EN->>EN: 进入收敛核对 gate final
    end
```

### 5.4 UC-9 Skill 拉取与镜像兜底

```mermaid
sequenceDiagram
    autonumber
    participant U as 用户
    participant SM as SkillManager
    participant NET as TCP 探测 443
    participant GIT as git CLI
    U->>SM: pull_skill()
    loop 镜像顺序 Gitee master 到 GitHub main
        SM->>NET: connect(host 443, 超时 5s)
        alt 探测失败
            SM->>SM: 记录错误，emit skill://status switching
        else 可达
            SM->>GIT: clone --depth 1 --branch 到临时目录（lowSpeed 15s，总 20s）
            alt 失败 或 结构校验失败
                SM->>SM: 记录错误，删除临时目录，切换下一镜像
            else 成功
                SM->>SM: 原子替换 skills/spec-pilot，读取 commit 与日期
                SM-->>U: emit ready（来源 / commit / 日期）
            end
        end
    end
    opt 全部镜像失败
        SM-->>U: emit failed（每个镜像的错误摘要）
    end
```

### 5.5 UC-11 同项目 worktree 并行

```mermaid
sequenceDiagram
    autonumber
    participant U as 用户
    participant RV as LaunchDialog
    participant SC as Scheduler
    participant WT as WorktreeManager
    participant GIT as git CLI
    participant E1 as RunActor A（主工作区）
    participant E2 as RunActor B（worktree）
    U->>RV: 同项目再次启动运行
    RV->>SC: active_runs(project_id) 非空
    RV-->>U: 提示将使用 worktree（分支 workbench/r-20270101-2）
    U->>RV: 确认，开始
    RV->>SC: start_run(req, use_worktree = true)
    SC->>WT: create(project, run_id)
    WT->>GIT: worktree add -b workbench/r-20270101-2 appData/worktrees/项目哈希/r-20270101-2 HEAD
    GIT-->>WT: Worktree（path, branch）
    SC->>E2: 取得并发许可（上限 3），以 worktree 路径为项目根启动
    par run A 继续
        E1->>E1: 在主工作区执行，所有事件带 run_id = A
    and run B 执行
        E2->>E2: 在 worktree 内执行，所有事件带 run_id = B
        E2->>GIT: 每个产出阶段 Passed 后 git add -A 且 commit（specpilot 阶段名）
    end
    U->>SC: cancel_run(B)
    SC->>E2: cancel（杀 Agent 与命令进程树，状态 Cancelled，worktree 保留供查看）
    E1->>E1: 不受影响
```

### 5.6 FR-5 Git 面板提交

```mermaid
sequenceDiagram
    autonumber
    participant U as 用户
    participant GP as GitPanel
    participant GX as gitx
    participant GIT as git CLI
    participant WS as WorkspaceStore
    U->>GP: 打开 Git 改动 Tab
    GP->>GX: git_status(project_id)
    GX->>GIT: git status --porcelain=v1 -z
    GIT-->>GX: NUL 分隔条目
    GX-->>GP: GitChange 列表（path、status）
    U->>GP: 点击文件
    GP->>GX: git_diff(project_id, path)
    GX->>GIT: git diff HEAD --no-color -- path（未跟踪文件直接读全文）
    GX-->>GP: 统一 diff 文本
    U->>GP: 提交，输入信息
    GP-->>U: 确认框（列出将提交的文件）
    U->>GP: 确认
    GP->>GX: git_commit(project_id, message)
    GX->>GIT: git add -A，然后 git commit -m
    GX->>WS: emit git://changed
    GX-->>GP: 短哈希
    GP-->>U: 轻提示 已提交 abc1234
```

### 5.7 FR-6 内置终端

```mermaid
sequenceDiagram
    autonumber
    participant U as 用户
    participant TV as TerminalView xterm
    participant TM as TerminalManager
    participant PTY as portable-pty
    participant SH as 默认 shell
    U->>TV: 打开 终端 Tab（Ctrl+反引号）
    TV->>TM: terminal_open(project_id, cwd_run_id)
    TM->>PTY: openPTY(size) 然后 spawn_command(shell -l, cwd)
    PTY->>SH: 启动
    TM-->>TV: terminal_key
    loop 输出
        SH-->>PTY: 字节流
        PTY-->>TM: reader 线程读取
        TM-->>TV: emit terminal://output（50ms 合并，UTF-8 流式解码）
        TV->>TV: xterm.write
    end
    TV->>TM: terminal_write(terminal_key, data) 键盘输入
    TM->>PTY: writer.write_all
    TV->>TM: terminal_resize(terminal_key, cols, rows)
    TM->>PTY: master.resize(PtySize)
    U->>TV: 关闭项目 或 退出应用
    TM->>PTY: kill 子进程，Job Object 关闭 或 进程组 SIGHUP
    TM->>TM: wait 回收，emit terminal://closed
```

## 6. 数据库设计

### 6.1 E-R 图

```mermaid
erDiagram
    PROJECTS ||--o{ CHAT_SESSIONS : "拥有"
    PROJECTS ||--o{ RUNS : "拥有"
    CHAT_SESSIONS ||--o{ CHAT_MESSAGES : "包含"
    CHAT_MESSAGES ||--o{ CHAT_EVENTS : "包含"
    RUNS ||--o{ RUN_STAGES : "包含"
    RUNS ||--o{ GATE_RESULTS : "产生"
    RUNS ||--o{ COMMAND_RUNS : "产生"
    RUNS ||--o{ RUN_EVENTS : "记录"
    RUNS ||--o{ BLOCKED_ACCEPTANCES : "登记"
    PROJECTS {
        INTEGER id PK
        TEXT path UK
    }
    CHAT_SESSIONS {
        TEXT id PK
        INTEGER project_id FK
    }
    CHAT_MESSAGES {
        INTEGER id PK
        TEXT session_id FK
    }
    CHAT_EVENTS {
        INTEGER id PK
        INTEGER message_id FK
    }
    RUNS {
        TEXT id PK
        INTEGER project_id FK
    }
    RUN_STAGES {
        INTEGER id PK
        TEXT run_id FK
    }
    GATE_RESULTS {
        INTEGER id PK
        TEXT run_id FK
    }
    COMMAND_RUNS {
        INTEGER id PK
        TEXT run_id FK
    }
    RUN_EVENTS {
        INTEGER id PK
        TEXT run_id FK
    }
    BLOCKED_ACCEPTANCES {
        INTEGER id PK
        TEXT run_id FK
    }
    SETTINGS {
        TEXT key PK
    }
    AGENTS_STATUS {
        TEXT agent_id PK
    }
    SKILL_SOURCES {
        INTEGER id PK
    }
```

图中只标主键与外键，完整字段见 6.2；`SETTINGS`、`AGENTS_STATUS`、`SKILL_SOURCES` 为独立表（运行以文本列记录所用 Skill commit，不设外键，以保证源切换后历史可读）。

### 6.2 表结构明细

| 表 | 字段 | 类型 | 约束与索引 | 说明 |
|----|------|------|-----------|------|
| projects | id | INTEGER | PK 自增 | |
| projects | path | TEXT | UNIQUE | 规范化绝对路径（`platform::paths::normalize`：macOS 解析符号链接；Windows 去 `\\?\` 前缀、还原 UNC、盘符大写，4.9.6） |
| projects | name | TEXT | NOT NULL | 目录名 |
| projects | commands_json | TEXT | 可空 | `{build,lint,test}`，允许全空（纯文档仓库） |
| projects | last_opened_at | INTEGER | INDEX DESC | 最近项目排序（AC-1.2） |
| settings | key | TEXT | PK | 键：`agents`、`skill_source`、`mirror_order`、`appearance`、`general`、`language` |
| settings | value_json | TEXT | NOT NULL | JSON 文档，结构见 4.10.4 |
| settings | updated_at | INTEGER | | |
| agents_status | agent_id | TEXT | PK | claude / codex / deepseek |
| agents_status | exe_path、version、login_state、sandbox | TEXT | | 探测缓存；`login_state` 取 yes / no / unknown；`sandbox` 取 available / unavailable（4.3.6） |
| agents_status | checked_at | INTEGER | | |
| skill_sources | id | INTEGER | PK | |
| skill_sources | kind | TEXT | NOT NULL | `remote` 或 `local` |
| skill_sources | url、branch | TEXT | | remote 用 |
| skill_sources | dir | TEXT | | local 用 |
| skill_sources | commit、commit_date | TEXT | | 远程 commit 短哈希与日期；local 为内容哈希 |
| skill_sources | is_active | INTEGER | UNIQUE WHERE is_active = 1 | 唯一激活源 |
| skill_sources | last_error_code、last_error_params | TEXT | | 最近失败的错误码与参数（JSON），不是中文文案（评审 P1-14） |
| chat_sessions | id | TEXT | PK | UUID |
| chat_sessions | project_id | INTEGER | FK projects | |
| chat_sessions | agent_id | TEXT | NOT NULL | 会话绑定一个 Agent（SRS 7.2-11） |
| chat_sessions | cli_session_id | TEXT | | `--resume` / `exec resume` 用 |
| chat_sessions | title、model、permission | TEXT | | |
| chat_sessions | created_at | INTEGER | INDEX | |
| chat_messages | id | INTEGER | PK 自增 | |
| chat_messages | session_id | TEXT | FK chat_sessions, INDEX | |
| chat_messages | role | TEXT | | user / assistant / error |
| chat_messages | content | TEXT | | 最终文本 |
| chat_messages | status | TEXT | | pending / streaming / done / stopped / error（启动时残留的 pending 与 streaming 置 error，评审 P1-3） |
| chat_messages | error_code | TEXT | 可空 | status 为 error 时的错误码（如 `INTERRUPTED`、`AGENT_NOT_LOGGED_IN`） |
| chat_messages | process_run_id | TEXT | INDEX | 对应日志 `logs/chat-<sessionId>/<process_run_id>.log`（评审 P1-16） |
| chat_messages | created_at | INTEGER | | |
| chat_events | id | INTEGER | PK 自增 | |
| chat_events | message_id | INTEGER | FK chat_messages, INDEX | |
| chat_events | seq | INTEGER | UNIQUE(message_id, seq) | 顺序与去重 |
| chat_events | event_json | TEXT | | 序列化 AgentEvent（已脱敏），原始输出可展开 |
| runs | id | TEXT | PK | `r-YYYYMMDD-n` |
| runs | project_id | INTEGER | FK projects, INDEX | |
| runs | title、requirement | TEXT | | 标题取需求前 20 字 |
| runs | status | TEXT | INDEX | RunStatus（7.1） |
| runs | pipeline_id、pipeline_version | TEXT | | AC-11.3 |
| runs | pipeline_snapshot | TEXT | | 启动时 TOML 全文，保证可复现 |
| runs | agent_id、model、permission | TEXT | | |
| runs | effective_permission、sandbox | TEXT | | 实际生效的档位与沙箱能力（4.3.6，AC-11.3） |
| runs | skill_source、skill_commit、skill_snapshot_dir | TEXT | | 版本锁定（AC-7.6） |
| runs | current_stage_id | TEXT | | 断点 |
| runs | rounds_json | TEXT | | 计数 `{"<from>-><target>": n, "<stage>#<taskId>": n}`：on_fail 边与逐任务验证两套（7.3、4.4.12） |
| runs | clarify_json | TEXT | | 每阶段澄清轮次 |
| runs | attention_json | TEXT | 可空 | NeedsAttention 时的 `{kind, stageId, taskId, rounds, lastMessage, missing}`（4.4.5） |
| runs | tripped | INTEGER | DEFAULT 0 | |
| runs | last_guidance | TEXT | | 熔断后的新指引 |
| runs | worktree_path、worktree_branch | TEXT | | 并行运行 |
| runs | created_at、updated_at、finished_at | INTEGER | | |
| run_stages | id | INTEGER | PK 自增 | |
| run_stages | run_id、stage_id、attempt | TEXT, INTEGER | FK runs, UNIQUE(run_id, stage_id, attempt) | 每次尝试一行（评审 P2-8） |
| run_stages | status | TEXT | | Pending / Executing / WaitingInput / Passed / Failed / Skipped |
| run_stages | agent_id、cli_session_id | TEXT | | 阶段会话 id（AC-8.4 同会话、AC-8.12 续跑） |
| run_stages | input_manifest_json | TEXT | | 输入清单（AC-8.14） |
| run_stages | outputs_json、end_status、summary | TEXT | | 产物与 mtime、DONE / NEED_INPUT / TASK_DONE / fallback_done / no_status_block、一句话摘要 |
| run_stages | started_at、finished_at | INTEGER | | |
| gate_results | id | INTEGER | PK 自增 | |
| gate_results | run_id、stage_id | TEXT | FK runs, INDEX | |
| gate_results | gate_kind | TEXT | | gate1 / gate2 / gate3 / gate_final / custom |
| gate_results | passed | INTEGER | | 1 通过 0 未通过 |
| gate_results | problems_json | TEXT | | `Problem{code, params, file, line}` 列表（码加参数） |
| gate_results | skipped_code、skipped_params_json | TEXT | | 非 null 表示显式跳过（如 `COMMAND_NOT_CONFIGURED`、`OUTPUTS_NOT_COMMITTED`、`USER_SKIPPED_GATE`），不静默 |
| gate_results | created_at、duration_ms | INTEGER | | |
| command_runs | id | INTEGER | PK 自增 | |
| command_runs | run_id、stage_id | TEXT | FK runs, INDEX | stage_id 可带任务号（`code#T3`） |
| command_runs | command、cwd | TEXT | | AC-11.1 |
| command_runs | exit_code | INTEGER | | |
| command_runs | output_path | TEXT | | 日志文件 `logs/<logKey>/cmd-<id>.log`（已脱敏） |
| command_runs | skipped_code、skipped_params_json | TEXT | | 命令为空或条件不满足时的记录 |
| command_runs | started_at、finished_at | INTEGER | | |
| run_events | id | INTEGER | PK 自增 | |
| run_events | run_id | TEXT | FK runs, INDEX | |
| run_events | ts、kind、payload_json | | | 审计与追溯（轮次变化、检查点决策、回传） |
| blocked_acceptances | id | INTEGER | PK | |
| blocked_acceptances | run_id | TEXT | FK runs | |
| blocked_acceptances | tc_ids_json、reason | TEXT | | 用户接受的 BLOCKED 范围 |
| blocked_acceptances | accepted_at | INTEGER | | |

大对象不入库：命令输出、Agent 原始输出写 `<app_data>/logs/<logKey>/`（已脱敏）；skill 快照在 `<app_data>/runs/<run-id>/skill/`；删除运行或会话时级联删除对应目录。

### 6.3 访问策略、迁移与损坏策略

- 连接策略（评审 P1-4）：rusqlite `Connection` 非 `Sync`，默认 `busy_timeout = 0`，多个 RunActor、对话与 UI 并发写会得到 `SQLITE_BUSY`。设计：`store::Db` 在启动时创建**单一 DB 线程**持有唯一 `Connection`（`WAL` + `foreign_keys=ON` + `busy_timeout=5000`），其他任务经 `Db::call(move |tx| ...)` 把闭包投递到 mpsc 队列串行执行并经 oneshot 取回结果；所有"先落库再发事件"的写入都经该线程，天然串行、无锁竞争。单测：3 个 RunActor 并发各写 1000 条 `run_events`，断言无错误且计数正确。
- 模式版本用 `PRAGMA user_version`；迁移脚本按序号存放在 `src/store/migrations/v<N>.sql`（`include_str!` 嵌入），启动时在事务内逐个应用。
- 打开流程：`PRAGMA quick_check`；失败则不清空：把文件改名为 `specpilot.db.corrupt-<时间戳>`，新建空库，并在界面弹出非阻塞错误卡（文案键 `error.DB_CORRUPTED`，附备份路径；NFR-4）。
- 迁移前自动复制到 `<app_data>/backups/specpilot-v<N>.db`；迁移失败 → 还原备份、以只读模式打开并提示；新版本一律向后兼容读取旧数据，不做破坏性迁移。
- v1 为初始模式（user_version = 1），无存量数据；上述流程由单测覆盖"伪造损坏文件"与"旧版本文件"两类夹具。

### 6.4 与项目目录 `docs/` 的关系

- 项目目录中的 `docs/` 是 Agent 的产物；工作台只做两类写入：从隔离目录拷回声明产物（4.4.3）、把 BLOCKED 接受写回 `06-test-report.md` 第 4 节（4.4.9）。worktree 运行另有引擎的快照提交（`git commit`，不改文件内容，4.8）。
- **不写 `docs/.pipeline-state.json`**（评审 P2-10 / 需求方裁定 3，撤销原 D1）：轮次、熔断与历史只存于 SQLite（`runs.rounds_json`、`tripped`、`run_events`），项目目录不出现任何引擎状态文件，Git 改动面板与 Agent 的提交都不会把它带入仓库。内置提示词要求 Agent 不要调用 skill 仓库的 `orchestrator/specpilot.py test`（其"成功即清零"会与引擎计数冲突）；即使 Agent 自行生成了该文件，工作台也不读取、不覆盖。

## 7. 状态图

### 7.1 运行状态（RunStatus）

```mermaid
stateDiagram-v2
    state "排队中 Queued" as Queued
    state "进行中 Running" as Running
    state "等待确认 WaitingCheckpoint" as WaitingCp
    state "待人工介入 NeedsAttention" as Attention
    state "已熔断 Tripped" as Tripped
    state "已中断 Interrupted" as Interrupted
    state "已取消 Cancelled" as Cancelled
    state "已交付 Delivered" as Delivered
    state "失败 Failed" as Failed
    [*] --> Queued : start_run
    Queued --> Running : 取得并发许可
    Running --> WaitingCp : 到达 checkpoint 阶段
    WaitingCp --> Queued : resolve_checkpoint（释放许可后重新排队）
    Running --> Attention : on_fail 次数超上限（pause）或 无状态块且产物缺失
    Running --> Tripped : on_fail 次数达上限（trip）
    Attention --> Queued : resolve_attention（retry、skip_gate、treat_as_clarification、treat_as_done）
    Tripped --> Queued : reset_breaker(guidance)
    Running --> Interrupted : 应用退出或崩溃（启动时标记）
    Queued --> Interrupted : 应用退出
    Interrupted --> Queued : resume_run
    Running --> Cancelled : cancel_run
    Queued --> Cancelled : cancel_run（无进程，直接取消）
    WaitingCp --> Cancelled : cancel_run
    Attention --> Cancelled : cancel_run
    Tripped --> Cancelled : cancel_run
    Interrupted --> Cancelled : cancel_run
    Running --> Delivered : 末阶段复盘通过
    Running --> Failed : 不可恢复错误 INTERNAL_ERROR
```

澄清等待不是运行级状态（SRS 3.2 状态表没有"等待澄清"，评审 P2-14）：阶段处于 WaitingInput 时运行保持 Running，`RunDto.waitingFor = clarification` 供界面渲染卡片；许可在此期间仍持有。

### 7.2 阶段状态（StageStatus，每次尝试）

```mermaid
stateDiagram-v2
    state "待执行 Pending" as P
    state "执行中 Executing" as E
    state "等待输入 WaitingInput" as W
    state "通过 Passed" as OK
    state "失败 Failed" as F
    state "已跳过 Skipped" as S
    [*] --> P
    P --> E : 引擎进入该阶段
    E --> W : NEED_INPUT
    W --> E : 用户回答 或 默认值继续（同一会话）
    E --> OK : DONE 且 后置门禁通过
    E --> F : 超时 或 错误 或 门禁未通过
    E --> S : when 条件不满足 或 命令为空
    F --> E : on_fail 回边修复后重入
    OK --> [*]
    F --> [*] : 次数用尽交运行层处置
    S --> [*]
```

### 7.3 修复回边的轮次规则

- `rounds[edge]` 由 Rust 引擎持有（`runs.rounds_json`），`edge = "<from>-><target>"`（如 `test->fix`、`build->code`；拥有该 `on_fail` 的阶段评估失败时 +1，评审 P2-3）；任何命令成功都不触碰它（修正 ④）。
- `on_exhausted = pause`：`rounds` 不超过 `max_rounds` 时跟随回边；超过 → 运行 NeedsAttention（SpecPilot 门禁修复：2 次）。
- `on_exhausted = trip`：`rounds` 小于 `max_rounds` 时跟随回边；达到 → 运行 Tripped（SpecPilot 测试回边 5：第 1～4 轮失败回传修复，第 5 轮失败熔断）。
- 清零只发生在两处：`reset_breaker(guidance)`；CP2 选择"新缺陷"回到测试阶段（新的修复循环实例）。
- 逐任务验证的计数（`code#T3`，4.4.12）与 on_fail 轮次互不影响。

## 8. 非功能性设计

### 8.1 NFR 逐条对策

| 需求编号 | 类别 | 设计对策 |
|----------|------|----------|
| NFR-1 | 跨平台 | 路径一律 `PathBuf`，分隔符仅在 DTO 边界统一为 `/`；Windows 路径规范化集中在 `platform/paths.rs`（去 `\\?\` 前缀、UNC、盘符大小写不敏感等价比较，4.9.6）；读取兼容 CRLF、写出保留原文件换行风格、新文件跟随平台；app 数据目录用 `app.path().app_data_dir()`；Windows：`.cmd` 经 which + PATHEXT 解析、项目命令经 `cmd.exe /C`、终端为 PowerShell、进程树用 Job Object、pty 用 ConPTY、文件监听用 ReadDirectoryChangesW；Claude 设置经 `--settings <文件路径>` 而非内联 JSON（4.3.6）；无 WSL 依赖；CI 双平台矩阵 |
| NFR-2 | 性能 | 预算表见 8.1.1；冷启动：窗口先显示、Agent 探测与 Skill 检查异步；文件树：`ignore` 单次遍历 + 扁平 DTO + 虚拟化；流式：事件 33ms 批处理 + 增量追加，流式中代码块不即时高亮；命令输出 50ms 或 16KB 合并；长列表全部虚拟化 |
| NFR-3 | 安全 | 不读取不保存 CLI 凭证；子进程环境变量白名单（4.3.5，保留代理与编码变量、剥离无关凭证）；所有落盘 sink（日志、`chat_events`、工具输出、`Unknown.raw`）经同一 `Redactor`（8.3）；模板路径边界 `resolve_in_root`（4.4.3）；文件读写边界同函数；Markdown 渲染禁用原始 HTML；opener 只放行 http/https；联网仅 SkillManager；危险操作（放弃更改、删除会话、完全自动、合并、删除未跟踪文件）走 `ConfirmDialog` 二次确认；允许写入范围 = app 数据目录（含 `<app_data>/agents/`、`logs/`、`runs/`、`worktrees/`、`skills/`、`pipelines/`、`backups/`）与当前项目目录（仅 `docs/` 产物拷回、BLOCKED 写回、worktree 内的 git 提交） |
| NFR-4 | 可靠性 | 子进程故障只产生 `Error` 事件；RunActor 任务 panic 由监视任务捕获并置运行 Failed（INTERNAL_ERROR）；取消覆盖 Agent 与命令进程、排队中运行（4.4.2）；取消后必 `wait()`；启动时 `recover_interrupted_runs` 与 `recover_messages`（4.3.1）；状态先落库再发事件，经 DB 线程串行（6.3）；数据库损坏备份不清空；Agent 任何 resume 失败走 `session_recreated` |
| NFR-5 | 可维护性与质量 | fmt / clippy / tsc / eslint 零告警为 CI 门槛；核心模块每个公共函数三类用例（8.2）；覆盖率 `cargo llvm-cov` 与 `vitest --coverage`，核心模块不低于 70% |
| NFR-6 | 兼容容错 | 解析器逐行、按字段存在性分支；未知 `type`、缺字段、非 JSON 行一律 `Unknown{raw}`；两家 CLI 各维护录制夹具，升级 CLI 时先重录夹具再改映射表 |
| NFR-7 | 国际化 | `src/i18n/zh-CN.ts` 为唯一文案源，`t(key, params)` 类型安全；后端只返回错误码 / 状态码与结构化参数，不返回中文（唯一例外是写入项目文档的 `DOC_BLOCKED_ACCEPTED` 常量）；`scripts/check-i18n.mjs` 扫描 JSX 文本节点中的 CJK 字符并校验每个错误码、问题码、跳过码都有 i18n 键（CI 执行）；`en-US.ts` 以 `typeof zhCN` 约束键集合 |
| NFR-8 | 可用性 | 快捷键表（4.10.4）集中注册；所有异步操作用 `AsyncState` 与 `<AsyncBadge>`、`<ErrorCard>`、`<EmptyState>` 呈现三态；vitest 检查每个 store 的异步字段均为 `AsyncState` 类型 |

#### 8.1.1 性能预算（macOS 实测为准，Windows 由实机验证）

| 场景 | 预算 | 实现手段 |
|------|------|----------|
| 冷启动到可交互 | 不超过 3s | 窗口先显示；DB 打开小于 100ms；Agent 探测与 Skill 检查异步并显示"检测中" |
| 1 万文件文件树 | 遍历不超过 1.2s，渲染不超过 0.6s，合计不超过 2s | `spawn_blocking` 中 `ignore` 遍历；DTO 仅含路径 / 是否目录 / 大小 / mtime；`@tanstack/react-virtual` 只渲染可见节点 |
| Agent 流式端到端 | 不超过 300ms | 事件 33ms 合并、增量渲染单气泡、不重排整列表 |
| 快速打开 | 200ms 内出结果 | 前端对扁平路径列表做子序列匹配，输入防抖 50ms |
| 命令输出 | 不阻塞 UI | 50ms 或 16KB 合并、运行 Tab 虚拟化、自动滚动仅在用户位于底部时生效 |

### 8.2 测试策略

| 对象 | 层 | 方法与夹具 |
|------|----|-----------|
| CLI 事件解析 | cargo test | `tests/fixtures/claude/*.jsonl`、`tests/fixtures/codex/*.jsonl` 录制夹具（含"多步回合"夹具，评审 P2-9）+ 人工构造的损坏行、未知 type；断言映射后的 AgentEvent 序列；非 JSON 行返回 Unknown；取消后终止事件为 Stopped |
| 参数生成与登录判定 | cargo test | 两家 × 两档权限 × 平台（macOS / Windows 分表）× 新会话 / 续聊的 argv 向量；`AUTH_ERROR_PATTERNS` 命中与不命中；`map_exit` 优先级表逐行；claude `--settings` 为文件路径；codex 登录态按文本解析（"Not logged in" 退出码 0 判未登录） |
| 环境变量策略 | cargo test | 代理、TMPDIR、LANG、LC_* 透传；凭证变量（`GITHUB_TOKEN` 等）不透传；日志中代理 userinfo 被脱敏 |
| 脱敏层 | cargo test | 夹具含 `sk-ant-…`、`ghp_…`、`Bearer …`、`ANTHROPIC_API_KEY=…`、代理 userinfo；断言日志文件、`chat_events`、`ToolCallEnd.output`、`Unknown.raw` 均已脱敏 |
| 进程管理 | cargo test（`#[cfg(unix)]` 与 `#[cfg(windows)]` 两套，CI 矩阵都跑） | unix：启动 `sh -c "sleep 30 & sleep 30"` 后 cancel，2s 内 `pgrep` 为空；windows：`tasklist` 加 Job 句柄断言；超时路径 |
| 数据库并发 | cargo test | 3 个 RunActor 并发各写 1000 条 `run_events`，无 `SQLITE_BUSY` 且计数正确（6.3）；损坏文件与旧版本文件夹具 |
| 门禁 | cargo test | `tests/fixtures/docs/` 自编等价夹具（正例 + 每条规则反例 + 四缺陷反例 + G1-5"7.1 有行、7.2 为空"）；环境变量 `SPECPILOT_SKILL_DIR` 指向 CI checkout 的 skill 仓库时额外跑 `examples/todo-cli` 全量对齐（4.5.4） |
| 06 报告解析 | cargo test | 报告夹具：✅、❌、🚫、占位行"（无）"、处置列 `DOC_BLOCKED_ACCEPTED` 前缀与补跑结果 |
| 状态机 | cargo test | 纯函数 `transition(state, command)` 表驱动：逐任务推进与非 0 回传 ≤ 2 次（4.4.12）；5 轮熔断 → reset；门禁 2 次修复 → NeedsAttention；无状态块 → NeedsAttention 且不计轮次；checkpoint 五种去向；`entry = on_fail` 阶段正常路径略过；命令成功不清零轮次 |
| 调度与取消 | cargo test | 并发上限 2 时第 3 个排队；取消排队中运行；取消命令阶段运行（`StopCommand`）；取消一个不影响其他（评审 P1-2） |
| 模板渲染与 TOML 校验 | cargo test | 变量缺失、glob、可选输入；`{{input:../../x}}` 与 `{{skill:../../x}}` 越界；重复 id、悬空引用、前向 on_fail 指向非 on_fail 阶段、不可达的 on_fail 阶段、跨 isolation 的 reuse、无 agent 阶段 |
| Skill 源 | cargo test | 本地 bare 仓库充当镜像（`git init --bare` 并推送）；首个 URL 错误 → 切换；离线读快照；本地目录缺 `SKILL.md`；缺模板只在 preflight 报 `SKILL_FILES_MISSING`；启动清理 `.tmp-*` |
| worktree 与 git 封装 | cargo test | 临时仓库：创建 / 定位 / 清理、非 git 退化、快照提交后 `rev-list` 计数、ff 合并与冲突、`GIT_NOTHING_TO_MERGE`、tag 名含运行 id 且无 `-f`、已暂存文件的 diff 与放弃 |
| 路径与平台 | cargo test（`#[cfg(unix)]` 与 `#[cfg(windows)]`） | 越界路径、`..`、符号链接逃逸（unix）；UNC、`\\?\` 前缀、盘符大小写不敏感等价（windows）；CRLF 往返、二进制与超 2MB 文件 |
| 命令探测 | cargo test | 各生态清单文件夹具目录；全空配置允许 |
| Agent 探测 | cargo test | 慢 CLI 夹具（`sleep 10` 伪造 `--version`）：5s deadline 后 `login = unknown` 且总耗时不超预算（评审 P2-17） |
| 前端 | vitest | store 事件批处理（假定时器）、事件到卡片映射（含 Stopped）、i18n 键完整性（错误码 / 问题码 / 跳过码全覆盖）、硬编码扫描、模糊匹配、空态与错误态渲染、表单 / 源码切换同步 |

### 8.3 安全与日志

- 脱敏层 `redact.rs::Redactor`（评审 P1-9）：**所有落盘 sink 共用同一实例**——应用日志、Agent 原始 stdout / stderr 日志（`logs/<logKey>/<process_run_id>.log`）、命令输出日志、`chat_events.event_json`、`run_events.payload_json`、`ToolCallEnd.output`、`Unknown.raw`、`Error.message`；入盘前逐段处理。模式（可测试常量表）：`sk-ant-[A-Za-z0-9_-]+`、`sk-[A-Za-z0-9]{20,}`、`ghp_[A-Za-z0-9]+`、`gho_…`、`Bearer <token>`、`ANTHROPIC_API_KEY=`、`OPENAI_API_KEY=`、`"api_key": "…"`、`"authorization": "…"`、`token=…`、代理 URL 中的 `scheme://user:pass@`（userinfo 替换为 `[redacted]`）、`ANTHROPIC_*` / `OPENAI_*` 环境变量的值。路径保留（本地文件）。日志查看器展示的就是脱敏后的文本；脱敏单测夹具见 8.2。
- 应用日志写 `<app_data>/logs/app/specpilot.log`（按天轮转，保留 7 天），级别 info。
- 子进程环境：见 4.3.5；命令阶段与 Agent 阶段共用 `EnvPolicy`；脱敏先于 EnvPolicy 的任何调试输出。
- 文件与模板边界：`platform::paths::resolve_in_root(root, rel)`（4.9.6）→ 拒绝绝对路径与 `..` → 规范化 → 等价前缀检查，否则 `PATH_OUTSIDE_PROJECT` / `PATH_OUTSIDE_SKILL`；`read_file` / `write_file` 用项目根，`{{input:}}` 用项目根，`{{skill:}}` 与隔离目录拷贝用 skill 快照目录。
- 外链：opener 插件 scope 仅 `http://`、`https://`。

## 9. 接口定义

### 9.1 错误模型

```rust
#[derive(Debug, Serialize, thiserror::Error)]
#[error("{message}")]
pub struct AppError {
    pub code: ErrorCode,                 // 序列化为 SCREAMING_SNAKE 字符串
    pub message: String,                 // 开发者可读英文说明，界面不直接显示
    #[serde(skip_serializing_if = "Option::is_none")]
    pub details: Option<serde_json::Value>,
}
```

| 错误码 | 含义 | details 参数 |
|--------|------|-------------|
| AGENT_NOT_FOUND、AGENT_NOT_LOGGED_IN、AGENT_FAILED、AGENT_BUSY | Agent 不可用、未登录、回合失败、会话忙 | `agentId`、`processRunId` |
| PROJECT_NOT_FOUND、SESSION_NOT_FOUND、RUN_NOT_FOUND、PIPELINE_NOT_FOUND、LOG_NOT_FOUND | 资源不存在（含日志文件） | 对应 id |
| RUN_STATE_INVALID | 当前运行状态不允许该操作（如未熔断时 reset、非等待确认时 confirm） | `status`、`action` |
| SKILL_NOT_READY、SKILL_PULL_FAILED、SKILL_INVALID_DIR、SKILL_FILES_MISSING、SKILL_MIRROR_UNREACHABLE | Skill 未拉取、全部镜像失败、目录缺 SKILL.md、preflight 缺模板、单个镜像不可达 | `mirrors[]`、`missing[]`、`files[]`、`version`、`mirror` |
| PIPELINE_INVALID、PIPELINE_READ_ONLY、VALIDATION_FAILED | 定义校验失败（details 带逐条 `ValidationError`）、内置只读、入参校验 | `errors[]`、`field` |
| DUPLICATE_STAGE_ID、INVALID_ID、DANGLING_STAGE_REF、INVALID_ON_FAIL_TARGET、UNREACHABLE_STAGE、INVALID_SESSION_REF、UNKNOWN_VAR、VARS_MISSING、NO_AGENT_STAGE、MISSING_FIELD（`ValidationError.code`，与 `ErrorCode` 同一空间，评审 P2-2） | 流水线定义的结构校验 | `stageId`、`target`、`var`、`field`、`line`、`col` |
| PATH_OUTSIDE_PROJECT、PATH_OUTSIDE_SKILL | 文件读写或模板路径越界 | `path` |
| FILE_TOO_LARGE、FILE_BINARY、FILE_MODIFIED_ON_DISK、FILE_FROZEN、IO_ERROR | 文件操作（含冻结产物只读，4.4.7） | `path`、`size` |
| GIT_NOT_REPO、GIT_CONFLICT、GIT_NOT_FF、GIT_NOTHING_TO_COMMIT、GIT_NOTHING_TO_MERGE、GIT_FAILED | git 相关（`GIT_NOTHING_TO_MERGE`：分支没有新提交，评审 P0-1） | `branch`、`files[]` |
| WORKTREE_FAILED | worktree 创建 / 定位失败 | `runId` |
| PTY_SPAWN_FAILED | 终端启动失败 | `reason` |
| TIMEOUT、CANCELLED、INTERRUPTED | 超时、取消、应用退出时未收敛的对话消息 | |
| DB_CORRUPTED、INTERNAL_ERROR | 数据库损坏（`backupPath`）、内部错误 | |

所有错误码都是 `ErrorCode` 枚举的 SCREAMING_SNAKE 值；前端 `lib/ipc.ts` 的 `unwrap` 把 reject 转为 `AppError`，界面显示 `t('error.<code>', details)`，缺键时回退到通用"操作失败"文案并附 `message` 供复制。

### 9.2 Tauri commands（全表）

| 命令 | 入参 | 出参 | 错误码 | 说明 |
|------|------|------|--------|------|
| list_projects | 无 | `ProjectDto[]`（含 `exists`、`name`、`path`、`lastOpenedAt`） | | 最近项目按 last_opened_at 排序 |
| open_project | `path: string` | `ProjectDto` | IO_ERROR、VALIDATION_FAILED | 打开或加入最近项目，更新 last_opened_at |
| remove_recent_project | `projectId: number` | void | PROJECT_NOT_FOUND | 移除失效条目 |
| check_git_repo | `projectId` | `{isRepo: boolean}` | | 启动流水线前判断是否询问初始化 |
| detect_project_commands | `projectId` | `ProjectCommands`（build、lint、test，均可空） | | 4.9.3 探测 |
| set_project_commands | `projectId, commands` | void | VALIDATION_FAILED | 允许全空 |
| list_agents | 无 | `AgentStatus[]`（id、installed、path、version、login、settings） | | 读缓存并触发后台刷新 |
| refresh_agents | 无 | `AgentStatus[]` | | 立即探测（5s 预算） |
| set_agent_settings | `agentId, settings{model?, permission, path?}` | void | AGENT_NOT_FOUND、VALIDATION_FAILED | |
| list_sessions | `projectId` | `ChatSessionDto[]` | | |
| create_session | `projectId, agentId` | `ChatSessionDto` | AGENT_NOT_FOUND | |
| list_messages | `sessionId` | `ChatMessageDto[]`（含事件块） | SESSION_NOT_FOUND | |
| send_message | `sessionId, text` | `{messageId: number}` | SESSION_NOT_FOUND、AGENT_NOT_FOUND、AGENT_BUSY、VALIDATION_FAILED | 立即返回，内容走事件 |
| stop_message | `sessionId, messageId` | void | SESSION_NOT_FOUND | 杀进程树 |
| delete_session | `sessionId` | void | SESSION_NOT_FOUND | 级联删除消息与事件 |
| get_skill_status | 无 | `SkillStatus` | | |
| pull_skill | 无 | `SkillStatus` | SKILL_PULL_FAILED | 进度走 `skill://status` |
| check_skill_update | 无 | `{state: up_to_date 或 update_available, remoteCommit?}` | SKILL_PULL_FAILED | |
| set_skill_source | `source{kind, url?, branch?, dir?}` | `SkillStatus` | SKILL_INVALID_DIR、VALIDATION_FAILED | |
| list_pipelines | `projectId` | `PipelineSummary[]`（id、name、version、enabled、builtin、valid、errors） | | 启动弹层只列 enabled 且 valid |
| get_pipeline | `id` | `{id, name, builtin, toml}` | PIPELINE_NOT_FOUND | |
| save_pipeline | `toml: string` | `PipelineSummary` | PIPELINE_INVALID、PIPELINE_READ_ONLY | 保存前校验，错误带行号与字段路径 |
| set_pipeline_enabled | `id, enabled` | void | PIPELINE_NOT_FOUND | |
| duplicate_pipeline | `sourceId, newId, newName` | `PipelineSummary` | PIPELINE_NOT_FOUND、PIPELINE_INVALID | "复制为新定义" |
| validate_pipeline | `toml, projectId` | `{ok, errors: ValidationError[]}` | | 表单 / 源码切换与保存共用；skill 文件存在性由 `start_run` 的 preflight 用本次快照校验（4.6.2） |
| format_pipeline | `model: PipelineFormModel` | `{toml: string}` | VALIDATION_FAILED | 表单 → 源码 |
| parse_pipeline | `toml` | `{model?, errors[]}` | | 源码 → 表单（有错则留在源码模式） |
| preview_template | `pipelineId, stageId, projectId, requirement` | `{rendered, inputs: InputFileDto[]}` | VALIDATION_FAILED | AC-9.4 预览 |
| start_run | `req: StartRunRequest` | `{runId: string}` | SKILL_NOT_READY、SKILL_FILES_MISSING、AGENT_NOT_FOUND、PIPELINE_INVALID、GIT_NOT_REPO、WORKTREE_FAILED | `useWorktree=true` 且非 git → GIT_NOT_REPO；preflight 校验 `{{skill:…}}` 后才创建运行 |
| list_runs | `projectId` | `RunDto[]` | | |
| get_run | `runId` | `RunDetailDto`（run、stages 全部尝试、trace） | RUN_NOT_FOUND | 追溯信息 |
| cancel_run | `runId` | void | RUN_NOT_FOUND | 杀 Agent 与命令进程树；排队中运行直接取消 |
| resume_run | `runId` | void | RUN_STATE_INVALID | 从断点续跑 |
| rollback_run | `runId, stageId` | void | RUN_STATE_INVALID、VALIDATION_FAILED | 回退到上一阶段 |
| answer_clarification | `runId, text` | void | RUN_STATE_INVALID、VALIDATION_FAILED | |
| resolve_checkpoint | `runId, actionId, text` | void | RUN_STATE_INVALID、VALIDATION_FAILED | actionId 来自 CheckpointPayload（含 `accept_blocked`、`rerun_blocked`） |
| resolve_attention | `runId, action: AttentionAction, text?` | void | RUN_STATE_INVALID、VALIDATION_FAILED | 待人工介入的统一入口：retry_stage、skip_gate、treat_as_clarification、treat_as_done（4.4.5） |
| reset_breaker | `runId, guidance` | void | RUN_STATE_INVALID、VALIDATION_FAILED | |
| list_command_runs | `runId` | `CommandRunDto[]` | RUN_NOT_FOUND | 运行 Tab |
| read_command_output | `commandId, offset` | `{chunk, eof}` | | 分页读日志（已脱敏） |
| read_agent_log | `processRunId, offset` | `{chunk, eof}` | LOG_NOT_FOUND | Agent 回合日志（已脱敏）；对话与运行的 ErrorCard 都用它（评审 P1-16） |
| list_gate_results | `runId` | `GateResultDto[]` | RUN_NOT_FOUND | 门禁 Tab，可复制 |
| cleanup_worktree | `runId, deleteBranch` | void | WORKTREE_FAILED | 前端二次确认 |
| list_tree | `projectId, showHidden` | `FileEntryDto[]` | | |
| read_file | `projectId, relPath` | `FileContentDto`（content、eol、mtimeMs、language） | PATH_OUTSIDE_PROJECT、FILE_TOO_LARGE、FILE_BINARY、IO_ERROR | |
| write_file | `projectId, relPath, content, expectedMtime?` | `{mtimeMs}` | PATH_OUTSIDE_PROJECT、FILE_MODIFIED_ON_DISK、FILE_FROZEN、IO_ERROR | mtime 不一致 → 冲突；冻结产物只读 |
| git_status | `projectId` | `GitStatusDto` | GIT_NOT_REPO | |
| git_diff | `projectId, path` | `{diff, isUntracked}` | GIT_NOT_REPO | 与 HEAD 比较 |
| git_commit | `projectId, message` | `{shortHash}` | GIT_NOT_REPO、GIT_NOTHING_TO_COMMIT、GIT_FAILED | 前端先弹确认 |
| git_discard | `projectId, path` | void | GIT_NOT_REPO、GIT_FAILED | 前端先弹确认（未跟踪文件删除单独列出） |
| git_init | `projectId` | void | IO_ERROR | |
| git_branches | `projectId` | `{current, workbench: BranchDto[]}` | GIT_NOT_REPO | |
| git_merge_ff | `projectId, branch` | `{result: merged 或 conflict, shortHash?, conflictedFiles[]}` | GIT_NOT_REPO、GIT_NOTHING_TO_MERGE、GIT_CONFLICT、GIT_NOT_FF | 先 `rev-list` 判无新提交；前端先弹确认 |
| terminal_open | `projectId, cwdRunId?` | `{terminalKey}` | PTY_SPAWN_FAILED | cwdRunId 存在则 cwd 为 worktree |
| terminal_write、terminal_resize、terminal_close | `terminalKey`（resize 另带 cols、rows；write 带 data） | void | | |
| get_settings | 无 | `SettingsDto` | | |
| update_settings | `patch: SettingsPatch` | `SettingsDto` | VALIDATION_FAILED | 修改即保存 |

#### 9.2.1 DTO 定义（评审 P1-15 / 需求方裁定 17；字段名、类型、可空性以此为准，前端 `src/lib/types.ts` 与后端 serde 一一对应）

```ts
// ---- 枚举（后端序列化为这些字符串）----
type AgentId = 'claude' | 'codex' | 'deepseek';
type PermissionMode = 'workspace_auto' | 'full_auto';
type LoginState = 'yes' | 'no' | 'unknown';
type SandboxCapability = 'available' | 'unavailable';
type RunStatus = 'queued' | 'running' | 'waiting_checkpoint' | 'needs_attention' | 'tripped' | 'interrupted' | 'cancelled' | 'delivered' | 'failed';
type StageStatus = 'pending' | 'executing' | 'waiting_input' | 'passed' | 'failed' | 'skipped';
type StageKindName = 'agent' | 'command' | 'gate' | 'checkpoint' | 'review';
type StageEntry = 'normal' | 'on_fail';
type SkipCode = 'CONDITION_NOT_MET' | 'COMMAND_NOT_CONFIGURED' | 'OUTPUTS_NOT_COMMITTED' | 'USER_SKIPPED_GATE';
type AttentionKind = 'on_fail_exhausted' | 'no_status_block' | 'task_validation_exhausted' | 'review_not_resolved' | 'internal_error';
type AttentionAction = 'retry_stage' | 'skip_gate' | 'treat_as_clarification' | 'treat_as_done';
type SkillState = 'not_ready' | 'pulling' | 'switching' | 'ready' | 'failed';

// ---- 项目与 Agent ----
interface ProjectCommands { build: string | null; lint: string | null; test: string | null }        // 全空合法
interface ProjectDto { id: number; path: string; name: string; exists: boolean; lastOpenedAt: number | null; isGitRepo: boolean | null; commands: ProjectCommands | null }
interface AgentSettings { model: string | null; permission: PermissionMode; path: string | null }
interface AgentStatus { id: AgentId; installed: boolean; path: string | null; version: string | null; login: LoginState; sandbox: SandboxCapability | null; settings: AgentSettings; checkedAt: number | null }

// ---- 对话 ----
interface ChatSessionDto { id: string; projectId: number; agentId: AgentId; cliSessionId: string | null; title: string; model: string | null; permission: PermissionMode; createdAt: number; messageCount: number }
interface ChatMessageDto { id: number; sessionId: string; role: 'user' | 'assistant' | 'error'; content: string; status: 'pending' | 'streaming' | 'done' | 'stopped' | 'error'; errorCode: string | null; processRunId: string | null; createdAt: number; events: AgentEvent[] }

// ---- Skill 与流水线 ----
interface MirrorError { url: string; branch: string; code: string; params: Record<string, unknown> }
interface SkillStatus { state: SkillState; source: { kind: 'remote'; url: string; branch: string; mirror: 'gitee' | 'github' | null } | { kind: 'local'; dir: string } | null; commit: string | null; commitDate: string | null; update: 'unknown' | 'up_to_date' | 'update_available'; errors: MirrorError[] }
interface ValidationError { code: string; line: number | null; col: number | null; fieldPath: string | null; params: Record<string, unknown> }
interface PipelineSummary { id: string; name: string; version: string; enabled: boolean; builtin: boolean; valid: boolean; errors: ValidationError[] }

// ---- 运行 ----
interface StartRunRequest { projectId: number; requirement: string; pipelineId: string; agentId: AgentId; model: string | null; permission: PermissionMode; useWorktree: boolean; title: string | null; confirmSandboxUnavailable: boolean }
interface SkipInfo { code: SkipCode; params: Record<string, unknown> }
interface Attention { kind: AttentionKind; stageId: string | null; taskId: string | null; edge: string | null; rounds: number | null; lastMessage: string | null; missing: string[] | null; actions: AttentionAction[] }
interface StageDto { stageId: string; name: string; kind: StageKindName; entry: StageEntry; status: StageStatus; attempt: number; endStatus: string | null; rounds: number | null; maxRounds: number | null; gatePassed: boolean | null; skipped: SkipInfo | null; summary: string | null; taskId: string | null; cliSessionId: string | null }
interface StageGroupDto { id: string; kind: 'work' | 'checkpoint'; stages: StageDto[] }
interface RunDto { id: string; projectId: number; title: string; status: RunStatus; pipelineId: string; pipelineVersion: string; agentId: AgentId; model: string | null; permission: PermissionMode; effectivePermission: PermissionMode | null; sandbox: SandboxCapability | null; skillCommit: string | null; skillSource: 'remote' | 'local' | null; currentStageId: string | null; waitingFor: 'clarification' | null; rounds: number; maxRounds: number; tripped: boolean; worktreePath: string | null; worktreeBranch: string | null; frozenOutputs: string[]; attention: Attention | null; groups: StageGroupDto[]; createdAt: number; updatedAt: number; finishedAt: number | null }
interface Problem { code: string; params: Record<string, unknown>; file: string | null; line: number | null }
interface GateResultDto { id: number; runId: string; stageId: string; attempt: number; gateKind: 'gate1' | 'gate2' | 'gate3' | 'gate_final' | 'custom'; passed: boolean; problems: Problem[]; skipped: SkipInfo | null; createdAt: number; durationMs: number | null }
interface CommandRunDto { id: number; runId: string; stageId: string; command: string; cwd: string; startedAt: number; finishedAt: number | null; exitCode: number | null; durationMs: number | null; skipped: SkipInfo | null; outputPath: string }
interface InputFileDto { origin: 'project' | 'skill' | 'run'; path: string; sha256: string; bytes: number; optionalMissing: boolean }
interface AttemptInfo { attempt: number; startedAt: number | null; finishedAt: number | null; cliSessionId: string | null; inputs: InputFileDto[]; endStatus: string | null; sessionRecreated: boolean }
interface TraceStage { stageId: string; name: string; attempts: AttemptInfo[] }
interface RunEventDto { id: number; ts: number; kind: string; payload: Record<string, unknown> }
interface TraceInfo { pipeline: { id: string; version: string; snapshotSha256: string }; skill: { source: string; commit: string | null; date: string | null }; agent: { id: AgentId; model: string | null; permission: PermissionMode; effectivePermission: PermissionMode | null; sandbox: SandboxCapability | null }; stages: TraceStage[]; gateResults: GateResultDto[]; commands: CommandRunDto[]; events: RunEventDto[] }
interface RunDetailDto { run: RunDto; stages: StageDto[]; trace: TraceInfo }

// ---- 检查点与熔断 ----
interface SummaryBlock { title: string; markdown: string; missing: boolean }                 // title 来自定义（数据，非 UI 文案）
interface CheckpointAction { id: string; label: string; kind: 'confirm' | 'reject' | 'accept_blocked'; requiresText: boolean; enabled: boolean }
interface BlockedCase { tcId: string; affectedReqs: string; reason: string; unblockCondition: string; disposition: string | null }
interface CheckpointPayload { runId: string; stageId: string; documentPath: string; summaries: SummaryBlock[]; actions: CheckpointAction[]; blocked: BlockedCase[]; rounds: number | null; maxRounds: number | null }
interface TrendRow { round: number; executed: number; passed: number; failed: number; blocked: number; newDefects: number; closed: number }
interface CaseRow { tcId: string; source: string; result: 'pass' | 'fail' | 'blocked' | 'unrecognized'; detail: string }
interface Defect { id: string; sourceTc: string; repro: string; expected: string; actual: string; rootCause: string; severity: string; status: string }
interface BreakerPayload { runId: string; rounds: number; maxRounds: number; trend: TrendRow[]; failedCases: CaseRow[]; defects: Defect[]; lastGuidance: string | null }

// ---- 工作区与 Git ----
interface FileEntryDto { path: string; isDir: boolean; size: number | null; mtimeMs: number | null }
interface FileContentDto { path: string; content: string; eol: 'lf' | 'crlf' | 'mixed'; mtimeMs: number; language: string; readOnly: boolean }
interface GitChange { path: string; status: 'added' | 'modified' | 'deleted' | 'untracked' | 'renamed'; staged: boolean; oldPath: string | null }   // 原名 FileChange，与 AgentEvent::FileChange 撞名，评审 P1-15
interface GitStatusDto { isRepo: boolean; branch: string | null; changes: GitChange[]; conflicted: string[] }
interface BranchDto { name: string; runId: string | null; runStatus: RunStatus | null; worktreePath: string | null; aheadCount: number }
interface GitMergeResult { result: 'merged' | 'conflict'; shortHash: string | null; conflictedFiles: string[] }

// ---- 设置 ----
interface SettingsDto { agents: Record<AgentId, AgentSettings>; skill_source: { kind: 'remote'; url: string; branch: string } | { kind: 'local'; dir: string } | null; mirror_order: { url: string; branch: string }[]; appearance: { theme: 'system' | 'light' | 'dark'; editorFontSize: number }; general: { maxParallel: number }; language: 'zh-CN' }
```

### 9.3 events（全表）

| 事件 | 载荷 | 触发 |
|------|------|------|
| `agent://event` | `{sessionKey, seq, event: AgentEvent}`，sessionKey 为 `chat:<messageId>` 或 `run:<runId>:<stageId>`；终止事件为 `completed`、`error`（fatal）或 `stopped` | 每条解析后的 AgentEvent（已脱敏） |
| `run://updated` | `{run: RunDto}`（含 `attention`、`waitingFor`、`frozenOutputs`、轮次） | 运行状态、阶段、轮次变化 |
| `run://stage` | `{runId, stage: StageDto}` | 阶段状态变化 |
| `gate://result` | `{runId, result: GateResultDto}` | 每次门禁评估（含 `skipped` 码） |
| `command://output` | `{runId, commandId, stream, chunk}` | 命令输出（50ms 或 16KB 合并，已脱敏） |
| `command://finished` | `{runId, commandId, exitCode, durationMs, skipped}` | 命令结束或显式跳过 |
| `checkpoint://pending` | `{payload: CheckpointPayload}` | 到达检查点 |
| `clarify://pending` | `{runId, stageId, questions[], round, max}` | 阶段以 NEED_INPUT 收尾（运行保持 Running） |
| `skill://status` | `{state: SkillState, status: SkillStatus}`（错误为码加参数） | 拉取进度 |
| `workspace://changed` | `{projectId, changes: [{path, kind}]}` | 文件监听（200ms 合并） |
| `git://changed` | `{projectId}` | 提交、放弃、合并之后 |
| `terminal://output` | `{terminalKey, data}` | pty 输出（50ms 合并） |
| `terminal://closed` | `{terminalKey, reason}` | 终端退出 |
| `app://error` | `{error: AppError, source}` | 后台任务错误 |

### 9.4 调用示例

```ts
// 成功：发消息并订阅流式事件
import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
const { messageId } = await invoke<{ messageId: number }>('send_message', { sessionId: 'c-1', text: '解释 src/main.rs' });
const un = await listen<{ sessionKey: string; seq: number; event: AgentEvent }>('agent://event', (e) => {
  if (e.payload.sessionKey === `chat:${messageId}`) useChatStore.getState().pushEvent(messageId, e.payload.seq, e.payload.event);
});

// 失败示例 1：Skill 未就绪时启动流水线
try {
  await invoke('start_run', { req: { projectId: 1, requirement: '做一个待办工具', pipelineId: 'specpilot', agentId: 'claude', permission: 'workspace_auto', useWorktree: false } });
} catch (e) {
  // e = { code: 'SKILL_NOT_READY', message: 'skill not pulled', details: null }
  toast.error(t(`error.${e.code}`));          // 文案在前端 i18n 表
}

// 失败示例 2：读取越界路径
await invoke('read_file', { projectId: 1, relPath: '../other/secret.txt' });
// 拒绝：{ code: 'PATH_OUTSIDE_PROJECT', message: 'path escapes project root', details: { path: '../other/secret.txt' } }
```

## 10. 目标目录结构

```
specpilot/
├── AGENTS.md、README.md、LICENSE、.gitignore
├── package.json                      # npm 脚本：dev / build / lint / typecheck / test / tauri
├── index.html、vite.config.ts、tsconfig.json、eslint.config.js
├── scripts/check-i18n.mjs            # 硬编码中文扫描（NFR-7）
├── src/                              # 前端
│   ├── main.tsx、App.tsx
│   ├── i18n/                         # index.ts、zh-CN.ts、en-US.ts
│   ├── lib/                          # ipc.ts、events.ts、stream.ts（批处理）、fuzzy.ts、hotkeys.ts、types.ts（与 9.2.1 DTO 一一对应）
│   ├── stores/                       # project、agent、chat、run、workspace、git、settings、ui 八个切片
│   ├── views/                        # Welcome、Workbench、Chat、Pipeline、Settings
│   ├── components/                   # layout/ chat/（ToolCard、MarkdownView、LogViewer）pipeline/（CheckpointPanel、BreakerPanel、ClarifyCard、AttentionPanel、StageBar）
│   │                                 # code/（FileTree、EditorTabs、DiffView）git/ terminal/ ui/（ErrorCard、EmptyState、AsyncBadge、ConfirmDialog、Toast）
│   ├── styles/                       # tokens.css（主题变量）、theme.css
│   └── test/                         # setup、@tauri-apps/api 的 vi.mock
├── src-tauri/
│   ├── Cargo.toml、build.rs、tauri.conf.json、capabilities/default.json   # opener scope 仅 http、https
│   ├── pipelines/specpilot.toml      # 内置 SpecPilot 定义（include_str! 嵌入，只读）
│   ├── src/
│   │   ├── main.rs、lib.rs、app_state.rs、error.rs、events.rs、redact.rs、logging.rs
│   │   ├── cmd/                      # projects、agents、chat、skill、pipelines、runs、workspace、git、terminal、settings
│   │   ├── platform/                 # paths（含 Windows 规范）、eol、env、proc、shell、cli_find、sandbox、windows（Job Object 辅助）
│   │   ├── agent/                    # mod（Parser 分派）、event、claude、codex、dsh、spawn、login
│   │   ├── pipeline/                 # definition、validate、preflight、template、prompt、status_block、engine、actor、builtin
│   │   ├── gate/                     # markdown、spec、coverage、report（含 DOC_BLOCKED_ACCEPTED）、evaluate
│   │   ├── commands/                 # runner、detect
│   │   ├── workspace/                # tree、fs_ops、watch
│   │   ├── gitx/                     # mod、status、diff、commit、worktree、tag、snapshot
│   │   ├── terminal/                 # mod、session
│   │   ├── skill/                    # mod、remote、local、snapshot
│   │   ├── scheduler/mod.rs
│   │   └── store/                    # mod（DB 线程）、migrations/（v1.sql…）、dao、recover
│   └── tests/
│       ├── fixtures/claude/*.jsonl、codex/*.jsonl       # 录制事件夹具（含多步回合）
│       ├── fixtures/docs/{ok,gate1_fail,gate1_assumptions_empty,gate2_missing_row,gate3_missing_row,gate3_blocked,final_conclusion_negative,final_blocked_accepted,…}/
│       └── agent_parse.rs、login.rs、env_policy.rs、redact.rs、gates.rs、engine.rs、scheduler.rs、worktree.rs、skill.rs、report.rs、paths.rs、workspace.rs
└── .github/workflows/ci.yml          # macOS + Windows 矩阵；checkout skill 仓库并设置 SPECPILOT_SKILL_DIR
```

## 11. 设计变更记录

### 11.1 变更与扩展点

| 日期 | 变更内容 | 原因 | 关联需求 |
|------|----------|------|----------|
| 2027-01-01 | X1 `on_fail` 增加每阶段 `max_rounds` 与 `on_exhausted`（pause / trip） | SpecPilot 需要门禁修复 2 次与测试回边 5 轮熔断两种耗尽语义，meta 级单一上限不够 | FR-8、FR-9、AC-8.3、AC-8.9 |
| 2027-01-01（评审修订 P1-20） | X2 **收窄**：删除任意 `next` 前向跳转；保留 `continue_on_fail`；`on_fail.target` 只允许回边，或指向更晚的 `entry = "on_fail"` 修复阶段。契约仍是"线性 + 回边"（SRS 4.3 已同步） | 原设计越过 SRS"不做 DAG"边界；"test 失败 → fix → 回归命令 → test"用回边加线性顺序即可表达（4.4.2、4.6.3） | FR-8、FR-9、AC-9.3 |
| 2027-01-01（评审修订 P1-6、P1-7、P1-18） | X3 agent 阶段增加 `session`（new 或 reuse:阶段 id，仅限同一 isolation 模式）、`isolation`（project 或 context_dir，目录按阶段稳定）、`max_clarifications`、`timeout_secs`；S3 / Fix 沿用前序会话；S6 改为项目根新会话 T2（SRS 4.2 已同步）；context_dir 隔离措辞改为"保证输入清单与 cwd，不保证 Agent 读不到项目绝对路径"，不使用 `--restricted` | 跨 cwd 续聊不可靠；`--restricted` 忽略用户 settings.json 副作用大；codex 读取不受限 | AC-8.2、AC-8.4、AC-8.5、AC-8.6 |
| 2027-01-01 | X4 `review` 阶段参数：`inputs`、`prompt`、`target`、`max_rounds` | SRS 4.3 只定义了阶段类型，未给参数 | AC-8.5 |
| 2027-01-01（评审修订 P2-1、P2-6） | X5 `checkpoint` 阶段参数：`[[summary]]`（支持 `@3:` 级别锚定）、`[[reject_targets]]`（含 `reset_rounds`、`requires_text`）、`accept_blocked`；BLOCKED 接受统一经 `resolve_checkpoint`，删除独立 command；CP2 增加 `rerun_blocked`（补跑）去向 | CP1 单一修改去向、CP2 多种去向与 BLOCKED 接受 / 补跑 | AC-8.4、AC-8.10、AC-8.11 |
| 2027-01-01（评审修订 P2-16） | X6 门禁声明式扩展：`coverage.check_missing_rows` / `check_ac` / `check_interfaces` / `check_assertion_column` / `task_map_file`、`non_empty_sections`（G1-5 三级标题锚定）、`report` 规则、`unchecked_tasks_file`、`readme_if_from_scratch`、`require_not_tripped`、自检勾选规则；agent / command 阶段可挂 `[stages.gates]`；**删除 lite 变更路径**（G3-9 lite、`spec_ids`、`GateContext.changes`，v1 只有完整级） | 内置四道门禁必须用同一引擎表达（AC-8.13）；lite 路径无 AC 支撑 | FR-8、FR-9 |
| 2027-01-01（评审修订 P2-16） | X7 模板变量扩展：`{{project.commands.build}}` / `lint` / `test`、`{{run.id}}`、`{{run.id.short}}`、`{{run.date}}`、`{{run.summary}}`、`{{run.case_ids}}`；**删除**未被内置定义使用的 `{{project.path}}`、`{{worktree.branch}}` | 项目命令按项目动态探测；tag 名与复盘输入需要运行信息；编码阶段需要用例 ID 清单 | FR-8、FR-9 |
| 2027-01-01 | X8 `when = ["git_repo", …]` 条件阶段；命令渲染为空串 → 阶段 Skipped 并记录 `COMMAND_NOT_CONFIGURED` | SRS 7.2-8 澄清：项目可无任何构建 / Lint / 测试命令；不得静默跳过 | FR-8（AC-8.7）、FR-9 |
| 2027-01-01 | X9 `ui_group`（阶段条分组） | SRS 4.2 的 11 个节点对应 19 个引擎阶段 | AC-8.1 |
| 2027-01-01（评审修订 P1-17） | X10 阶段收尾协议：提示词要求以 `<<<SPECPILOT_STATUS … >>>` 状态块结束；无块且产物齐 → `fallback_done`；无块且产物缺 → 待人工介入（两按钮），不判失败不计轮次 | 阶段结束需要机器可判定的信号；自然语言提问是常见模型行为 | AC-8.2、AC-8.3 |
| 2027-01-01（评审修订 P1-20） | X11 `entry = "on_fail"`：修复阶段在正常路径跳过、只能经 `on_fail` 进入，可位于来源之后；校验 `INVALID_ON_FAIL_TARGET`、`UNREACHABLE_STAGE` | 收窄 X2 后表达"test 失败 → fix"所需 | FR-8、FR-9 |
| 2027-01-01（D4 **反转**，需求方裁定 1） | X12 逐任务机械验证 `[stages.per_task]`：状态块 `TASK_DONE` 报告任务 ID → 引擎执行项目命令 → 非 0 回传修复该任务（≤ 2 次）→ 通过才进入下一任务；全部完成后线性后继全量运行一次作为阶段门。原 D4（"全部勾选后执行一次"）作废 | AC-8.7 字面要求逐任务；SRS 状态图与 4.2 已同步修改 | AC-8.7 |
| 2027-01-01（评审修订 P0-1 / P1-11，需求方裁定 4） | X13 tag 规则：名称含运行 id（`srs-baseline-<日期>-<runId短>`、`delivered-<日期>-<runId短>`），禁止 `-f`；`when` 增加 `outputs_committed`，产物未提交时记 `OUTPUTS_NOT_COMMITTED`。与 SRS UC-6 / AC-8.11 的 `<日期>` 写法相比多了运行 id 后缀，**作为 SRS 澄清登记** | tag 是仓库级共享引用，同名并行运行会互相覆盖；未提交的产物打 tag 无意义 | AC-8.4、AC-8.11 |
| 2027-01-01（评审修订 P0-1） | X14 worktree 运行的快照提交：每个产出产物的阶段 Passed 后引擎在 worktree 内 `git commit -m "specpilot(<stage-id>): <阶段名>"`，遵守 .gitignore、不提交引擎状态文件；主工作区运行不自动提交；`git_merge_ff` 先判 `GIT_NOTHING_TO_MERGE` | worktree 分支从未有提交，`--ff-only` 合并必然空转 | AC-5.5、AC-10.2 |
| 2027-01-01（评审修订 P2-11） | X15 冻结产物保护：活动运行已 Passed 阶段的 outputs 只读（`FILE_FROZEN`），检查点确认时比对 mtime，变化则重跑门禁 | 检查点期间产物可被编辑，冻结的不是门禁过的版本 | AC-8.4 |
| 2027-01-01（评审修订 P2-10，需求方裁定 3） | D1 **撤销**：不再写 `docs/.pipeline-state.json` 镜像，SQLite 为唯一事实来源，项目目录不出现引擎状态文件 | 镜像文件会进入 Git 改动面板并被一并提交；存在理由无证据 | FR-8、NFR-3 |
| 2027-01-01 | D2 决定：worktree 放在 app 数据目录而非项目目录内 | 保证主工作区 `git status` 无新增改动 | AC-10.2 |
| 2027-01-01 | D3 决定：CP2"新缺陷"回到 `test` 阶段并清零轮次；AC-8.11 的"阶段 4"按 SKILL 四阶段编号理解为测试阶段 | 与 3.0.2 状态图 CP2 → S6 一致 | AC-8.9、AC-8.11 |
| 2027-01-01（评审修订 P2-14） | 登记 SRS 内部矛盾的取舍：①AC-9.3 写"一条可选修复回边"而 4.3 写"每个阶段可选 on_fail"——设计按 4.3 实现每阶段可选（内置定义用到多条），建议 SRS 变更记录确认；②SRS 3.2 运行状态表无"等待澄清"——设计不新增运行级状态，澄清等待是阶段级 WaitingInput（运行保持 Running） | 两处都只在一处登记过或未登记 | AC-8.2、AC-9.3 |
| 2027-01-01（评审修订 P1-7、P1-19） | SRS 已同步：S6 为项目根新会话 T2；契约收窄为"回边 + 修复阶段仅经 on_fail 进入"；Windows 无命令沙箱时权限模式退化并界面提示（4.3.6 有效行为矩阵） | 需求方在评审处理后同步修改 | AC-8.8、NFR-1 |

### 11.2 待验证假设清单

| 编号 | 假设 | 影响 | 验证方法 |
|------|------|------|----------|
| VA-1 | claude `--settings <file>`（内容 `{"sandbox":{"enabled":true}}`）在 `-p` 模式下对 Bash 的写沙箱生效 | macOS 上"工作区内自动"档在 Claude 上的越界拒绝；证伪则该档降级为"命令不受限"并按 4.3.6 横幅提示 | 本机 `claude -p --settings <文件> --output-format stream-json` 让其写工作目录外文件，看是否被拒 |
| VA-2 | codex 0.180 非交互模式默认不提示审批，`-c approval_policy="never"` 可显式关闭 | "工作区内自动"档越界命令被拒而非挂起 | `codex exec --json -s workspace-write -c approval_policy="never"` 执行越界写命令，观察 `status` 为 Declined 或 Failed |
| VA-3 | claude `tool_result.content` 含 `Exit code N` 文本；Write 新建文件与 Edit 的区分依据 | 工具卡片退出码与文件改动类型 | 录制夹具（2027-01-01：`claude/tool-call.jsonl` 证实 tool_use/tool_result 结构；失败退出码与 Write/Edit 判据待补录） |
| VA-4 | claude `--resume <id>` 配合 `--print --output-format stream-json` 只回放新回合 | 续聊不重复渲染历史 | **已证实**（2027-01-01 `claude/resume.jsonl`：仅新回合行，无历史回放） |
| VA-5 | codex `--json` 在 0.180 的事件命名（`msg.type` 与 `item.*` 两套）及字段名；`-o <file>` 写出的是最后一条 agent 消息 | 映射表 4.3.4 与状态块解析 | **部分证实**（2027-01-01 夹具：0.180 实际输出顶层 `thread.started`/`turn.*`/`item.*`，命令工具为 `command_execution`；`-o` 与 `msg.*` 旧格式保留解析器兼容，未单独复录） |
| VA-6 | （已核实，撤销）本机实测：`claude auth status --json` 输出 JSON 含 `loggedIn`；`codex login status` 输出纯文本 "Not logged in" 或 "Logged in using …" 且退出码恒为 0 | 登录态按文本解析（4.3.7 已按此设计） | — |
| VA-7 | Windows 上 which 解析 `.cmd` 与 Rust std 批处理参数转义在 process-wrap 下行为一致；经 `.cmd` 传入 `--settings <文件路径>` 不被改写 | AC-2.4 | windows-latest CI 单测加实机 |
| VA-8 | portable-pty 0.9 在 Windows 上 ConPTY + Job Object 能保证关闭后进程树无残留 | AC-6.3 | `#[cfg(windows)]` 单测在 windows-latest CI 执行，加实机 |
| VA-9 | notify 9 在 macOS 对 1 万文件目录递归监听的事件量与 200ms debounce 足够 | AC-4.7 | 实测 |
| VA-10 | toml 1.x 的错误 span 可换算为行列 | AC-9.2 错误定位 | 编写解析单测 |
| VA-11 | 隔离阶段（评审 / 冻结）不使用 `--restricted`，claude 用户 settings.json（apiKeyHelper、ANTHROPIC_BASE_URL 等）在 context_dir 下照常加载；文件工具可读 cwd 外文件是已知并如实声明的限制 | 评审 P1-6 后的隔离承诺边界；第三方网关用户在隔离阶段鉴权正常 | 本机在隔离目录试跑一次冻结阶段，确认鉴权与产出写回 |
| VA-12 | git `http.lowSpeedLimit` / `http.lowSpeedTime` 对"主机不可达（SYN 无响应）"无效，需 TCP 预探测兜底（设计已含） | AC-7.2 的 30s | 用不可路由地址实测 |
| VA-13 | tauri-plugin-dialog 的 `blocking_pick_folder` 方法名与 `FilePath` 转换 | 项目打开入口 | docs.rs |
| VA-14 | Windows 上 `cmd.exe /C` 执行 npm 脚本的输出编码与 pwsh 的 UTF-8 行为 | AC-6.2 中文渲染与命令输出显示 | Windows 实机；对策：pwsh 7 默认 UTF-8、cmd 前置 `chcp 65001` |
| VA-15 | Windows 上两家 CLI 的写沙箱可用性与一次性提权配置：claude sandbox 在 Windows 是否可用；codex 沙箱在 Windows 是否需要一次性提权（评审 P1-19） | 4.3.6 有效行为矩阵的 Windows 两行；证伪则 Windows 上"工作区内自动"恒为"命令不受限"并横幅提示 | Windows 实机各跑一次越界写命令；核实前矩阵按"不可用"处理 |

### 11.3 真实 CLI 夹具与验证结论（T9，2027-01-01）

- 录制环境：Claude Code `2.1.358`、codex-cli `0.180.0`（本机 macOS）。
- 夹具目录：`src-tauri/tests/fixtures/{claude,codex}/*.jsonl` + `src-tauri/tests/fixtures/manifest.json`（含每个夹具的 agent / 场景 / 设计表映射 / 期望行特征 / 期望 AgentEvent）。
  - claude：`new-session`、`resume`、`tool-call`、`cancel`、`not-logged-in`
  - codex：`new-session`、`resume`、`tool-call`、`cancel`、`not-logged-in.stderr.txt`
- 验证测试：`src-tauri/tests/fixtures.rs`（`jsonl_valid` 每行 JSON 可解析且覆盖行特征、`manifest` 与 §4.3.3 / §4.3.4 逐项对应且目录无未登记夹具、`parse_all_fixtures` 交给解析器得到预期 AgentEvent）。
- 录制中发现并修复的真实 CLI 差异（对应 06 报告 BUG-18～BUG-20）：
  - Claude 2.1.358：`--print` 搭配 `--output-format stream-json` 必须带 `--verbose`，否则直接报错退出 → `agent/spawn.rs::claude_args` 增加 `--verbose`；
  - Claude 未登录：输出 `subtype=success` 但 `is_error=true`、`result="Not logged in · Please run /login"` → `agent/claude.rs` 在 `success` 分支前识别 `is_error`/鉴权文本，映射为 `Error{AGENT_NOT_LOGGED_IN}`；
  - Codex 0.180：`exec resume` 子命令不接受 `-C/--cd` 与 `--sandbox`（会报 `unexpected argument`）→ resume 路径改用 `-c sandbox_mode="workspace-write"`，cwd 仅在新建会话传 `-C`；
  - Codex 0.180：`turn.started` / `turn.completed` 回合标记不发射事件（避免 Unknown 噪声；完成态仍由进程退出收口）。
- VA-15（Windows 沙箱实机核查）：脚本 `scripts/va15-sandbox-check.ps1` + 记录模板 `docs/va15-windows-sandbox-check.md`，待 Windows 实机执行后回填结论（矩阵暂按“不可用/命令不受限”处理）。

## 12. 需求覆盖对照表

| 需求编号 | 需求摘要 | 由哪些模块/接口实现 |
|----------|----------|---------------------|
| FR-1 | 项目打开、最近项目、失效目录 | `cmd/projects.rs`（list / open / remove_recent_project）、`projects` 表（6.2，路径经 `platform::paths::normalize`）、欢迎页与项目选择器（4.10.1）、代码区根与终端 cwd 跟随（4.9.1、4.9.5） |
| FR-2 | Agent 发现、版本、登录态、模型与权限设置 | `platform/cli_find.rs`、`agent/login.rs`（claude 解析 JSON `loggedIn`，codex 解析文本）、`AgentService::detect_all`（4.3.7，并行探测共享 5s deadline）、权限模式按平台 × CLI 降级（4.3.6 有效行为矩阵与横幅提示）、settings `agents` 键、`list_agents` / `set_agent_settings` |
| FR-3 | 对话：流式、工具卡片、停止、续聊、错误、@ 引用 | `agent/*`（4.3；`Stopped` 终止事件、`map_exit` 优先级表、`process_run_id` 日志）、`cmd/chat.rs`、`chat_*` 表、`agent://event`、ChatStore 批处理（4.10.2）、ToolCard / MarkdownView / ErrorCard / LogViewer（4.10.3、4.10.4）、启动时 `recover_messages`、`@` 补全复用文件树索引 |
| FR-4 | 代码浏览与编辑 | `workspace/tree.rs`（默认只隐藏 `.git` 与 `node_modules`）、`fs_ops.rs`（冻结产物 `FILE_FROZEN`）、`watch.rs`（增量优先、重遍覆盖）（4.9.1、4.9.2）、CodeMirror 集成（4.10.3）、EditorTabs / FileTree、快速打开（`lib/fuzzy.ts`） |
| FR-5 | Git 改动面板 | `gitx/*`（4.9.4：`git diff HEAD`、`git restore --source=HEAD --staged --worktree`）、`cmd/git.rs`、GitStore、GitPanel / DiffView；`git_merge_ff` 的 `GIT_NOTHING_TO_MERGE` 与快照提交（4.8） |
| FR-6 | 内置终端 | `terminal/*`（4.9.5）、`cmd/terminal.rs`、TerminalView（xterm）；清理测试分平台 `cfg` |
| FR-7 | Skill 源管理 | `skill/*`（4.7：结构校验只要求 SKILL.md、preflight 按定义引用校验模板、pull 与 pin 互斥、.tmp 清理）、`cmd/skill.rs`、`skill_sources` 表、`skill://status`、运行期快照 `SkillPin` |
| FR-8 | SpecPilot 流水线 | `pipeline/*`（4.4：线性 + 回边引擎、`entry = on_fail` 修复阶段、逐任务验证 4.4.12、无状态块待介入、冻结产物保护）、`gate/*`（4.5：问题码化、G1-5 三级标题锚定）、内置定义 `pipelines/specpilot.toml`（4.6.3，S6 为项目根新会话 T2）、`commands/*`（4.9.3）、worktree 快照提交与 tag 规则（4.4.7、4.8）、`runs` / `run_stages` / `gate_results` 表、`cmd/runs.rs`（`resolve_attention`、`resolve_checkpoint`）、PipelineView / CheckpointPanel / BreakerPanel / ClarifyCard / AttentionPanel；项目无命令时的显式跳过记录（X8） |
| FR-9 | 自定义流水线 | `pipeline/definition.rs`、`validate.rs`、`preflight.rs`、`template.rs`（4.6；无前向跳转、模板路径边界、校验码进 9.1）、`pipelines/<id>.toml`、`cmd/pipelines.rs`、PipelineEditor（表单 / 源码） |
| FR-10 | 并行运行与 worktree | `scheduler`（4.8：许可、取消排队与命令阶段）、`gitx/worktree.rs`、`StartRunRequest.useWorktree`、快照提交（X14）、运行列表多运行状态 |
| FR-11 | 运行日志与门禁结果、追溯 | `command_runs` / `gate_results` / `run_events` 表、`logs/<logKey>/` 目录与 `read_agent_log` / `read_command_output`（已脱敏）、`command://output` / `finished`、`gate://result`、`get_run` 的 `TraceInfo`、运行 Tab / 门禁 Tab |
| FR-12 | 设置 | `settings` 表、`cmd/settings.rs`、SettingsStore、SettingsView 五分页、主题与字号（4.10.4） |
| NFR-1 | 跨平台 | 8.1：`platform/*` 统一处理路径（含 Windows 规范 4.9.6）/ 换行 / 进程 / shell / 沙箱能力，EnvPolicy 保留代理与编码变量，`--settings` 走文件，Windows 专项与 CI 矩阵 |
| NFR-2 | 性能 | 8.1.1 预算：异步探测、`ignore` 遍历 + 虚拟化、33ms 批处理 |
| NFR-3 | 安全 | 4.3.5 环境白名单、`Redactor` 覆盖所有落盘 sink（8.3）、模板与文件路径边界（4.4.3、4.9.6）、opener 仅 http/https、ConfirmDialog、Markdown 禁原始 HTML |
| NFR-4 | 可靠性 | 4.3.5 进程回收与取消路径（含命令阶段、排队中）、4.4.10 恢复（运行与对话）、`session_recreated` 兜底、6.3 DB 线程与损坏策略、RunActor 监视任务 |
| NFR-5 | 可维护性与质量 | 1.4 工具链门槛、8.2 测试策略与覆盖率 |
| NFR-6 | 兼容容错 | 4.3.2 `Unknown` 降级、录制夹具机制（8.2） |
| NFR-7 | 国际化 | 4.10.4 i18n 层（后端只回码；`DOC_BLOCKED_ACCEPTED` 为文档契约文本例外）、`scripts/check-i18n.mjs` |
| NFR-8 | 可用性 | 4.10.4 快捷键表、`AsyncState` 三态组件、沙箱不可用横幅 |

## 13. 产出物自检

- [x] 覆盖对照表无缺口：每条 FR/NFR 都有设计落点
- [x] 每个关键用例至少对应一张时序图
- [x] 每条 NFR 都有设计对策（或说明为何不需要）
- [x] 技术选型有理由，未引入需求之外的技术组件（防过度设计）
- [x] 架构图、类图、时序图、数据设计齐全且与文字描述一致

## 附录 A. AC 索引表（67 条）

| AC | 设计落点（章节 / 接口 / 组件） | 验证层（评审 P2-13） |
|----|-------------------------------|----------------------|
| AC-1.1 | 3.1 `cmd/projects.rs` `open_project`；4.10.1 主工作台左栏；4.10.4 EmptyState | 界面用例 |
| AC-1.2 | 6.2 `projects.last_opened_at` 排序；`list_projects` | cargo test（持久化）+ 界面用例 |
| AC-1.3 | `open_project` 切换：WorkspaceStore 重建索引、`terminal_open` 换 cwd（4.9.5）；运行归属 `runs.project_id` | 界面用例 |
| AC-1.4 | `list_projects` 返回 `exists=false`；欢迎页标灰与 `remove_recent_project` | 界面用例 |
| AC-2.1 | 4.3.7 并行探测（共享 5s deadline）；`list_agents` / `refresh_agents`；设置页 Agent 栏 | cargo test（伪造可执行文件、慢 CLI 夹具）+ 界面用例 |
| AC-2.2 | 4.3.5 `AUTH_ERROR_PATTERNS` 与 `map_exit` 优先级表 → `Error{AGENT_NOT_LOGGED_IN}`；选择器禁用；ErrorCard 附登录命令 | cargo test（错误映射）+ 界面用例 |
| AC-2.3 | settings `agents` 键；4.3.6 参数生成（平台分表）；`set_agent_settings` | cargo test（参数生成）+ 存储单测 |
| AC-2.4 | 4.3.7 which + PATHEXT；`.cmd` 经 std 转义，`--settings` 走文件路径 | Windows 实机 + windows-latest CI |
| AC-3.1 | 4.10.2 乐观入列与 33ms 批处理；`send_message` 立即返回 | vitest（时间戳打点）+ 界面用例 |
| AC-3.2 | 4.3.2 `ToolCallStart` / `ToolCallEnd` / `FileChange`；ToolCard；`chat_events` | cargo test（事件到卡片映射）+ 界面用例 |
| AC-3.3 | 4.10.3 MarkdownView | vitest（渲染）+ 界面用例 |
| AC-3.4 | 4.3.5 取消 = 杀进程树 + `Stopped` | cargo test（`#[cfg(unix)]` / `#[cfg(windows)]`） |
| AC-3.5 | 4.3.1 `resume_args`；`chat_sessions.cli_session_id`；claude `--resume`、codex `exec resume` | cargo test（适配器参数）+ 界面用例 |
| AC-3.6 | 4.3.5 错误映射；`Unknown` 原文卡片；ErrorCard + `read_agent_log` | cargo test（损坏 / 未知 JSON 夹具）+ 界面用例 |
| AC-3.7 | `delete_session` 级联删除；ConfirmDialog | cargo test（存储）+ 界面用例 |
| AC-3.8 | `@` 补全复用 `WorkspaceStore.entries` 与 `lib/fuzzy.ts` | vitest + 界面用例 |
| AC-4.1 | 4.9.1 `ignore::WalkBuilder`；默认只隐藏 `.git` 与 `node_modules` | cargo test（.gitignore 夹具）+ 界面用例 |
| AC-4.2 | 4.10.1 CodeArea 预览 Tab 与编辑器池 | 界面用例（性能类，v1 无法自动化） |
| AC-4.3 | 4.10.3 语言包映射；Markdown 预览 | vitest + 界面用例 |
| AC-4.4 | `write_file`（EOL 保留）；EditorTabs dirty；关闭确认 | cargo test（读写）+ 界面用例 |
| AC-4.5 | 4.9.2 监听 + `workspace://changed`；mtime 比较 | cargo test（监听）+ 界面用例 |
| AC-4.6 | `read_file` 大小与 NUL / UTF-8 检测 → `FILE_TOO_LARGE` / `FILE_BINARY` | cargo test |
| AC-4.7 | 4.9.2 增量优先、重遍覆盖 | 界面用例（1s 时序，v1 无法自动化） |
| AC-4.8 | 4.9.2 快速打开：子序列匹配、防抖、200ms 预算 | vitest（搜索单测）+ 界面用例 |
| AC-5.1 | 4.9.4 `git status --porcelain=v1 -z`；GitPanel 徽标计数 | cargo test（临时仓库）+ 界面用例 |
| AC-5.2 | `git_diff`（与 HEAD 比）；DiffView 着色 | cargo test（已暂存夹具）+ 界面用例 |
| AC-5.3 | `git_commit` / `git_discard`（`--source=HEAD --staged --worktree`，ConfirmDialog） | cargo test + 界面用例 |
| AC-5.4 | `GIT_NOT_REPO` → 空态 + `git_init` | 界面用例 |
| AC-5.5 | `git_branches`、`git_merge_ff`（`rev-list` 判空、--ff-only、冲突 abort）；快照提交 X14 | cargo test（临时仓库构造冲突与无新提交分支） |
| AC-6.1 | 4.9.5 shell 与 cwd 规则 | cargo test（pty 集成，分平台 cfg）+ 界面用例 |
| AC-6.2 | xterm 渲染、`terminal_resize`、Ctrl+C 透传 | 界面用例 |
| AC-6.3 | 4.9.5 清理：进程组 + Job Object | cargo test（`#[cfg(windows)]` tasklist / `#[cfg(unix)]` pgrep） |
| AC-7.1 | 4.7 pull 流程；`get_skill_status` 控制入口禁用 | cargo test（bare 仓库夹具）+ 界面用例 |
| AC-7.2 | 4.7 两级超时；`skill://status` | cargo test（兜底单测） |
| AC-7.3 | 4.7 `check_update` 与原子替换 | cargo test（bare 仓库追加提交） |
| AC-7.4 | 4.7 快照目录离线读取；`{{skill:…}}` 从快照渲染 | cargo test（离线单测） |
| AC-7.5 | 4.7 本地目录校验（只要求 SKILL.md）；preflight 报 `SKILL_FILES_MISSING` | cargo test（校验单测） |
| AC-7.6 | 4.7 `pin_for_run` 快照；`runs.skill_commit` | cargo test（版本锁定单测） |
| AC-8.1 | 4.4.2 `start_run` → RunActor；阶段条按 `ui_group` 显示 4.2 序列 | cargo test（状态机）+ 界面用例 |
| AC-8.2 | 4.4.6 澄清协议；G1-5 三级标题锚定 | cargo test（状态机 + 门禁夹具"7.1 有行、7.2 为空"）+ 界面用例 |
| AC-8.3 | 4.4.5 门禁回传 ≤2 → NeedsAttention；`resolve_attention` | cargo test（门禁 + 状态机） |
| AC-8.4 | 4.4.7 cp1 摘要（三级锚定）；`resolve_checkpoint(revise)` 沿用会话 id；冻结产物保护 X15 | cargo test + 界面用例 |
| AC-8.5 | 4.4.3 context_dir 输入清单；review 阶段（X4）；发现持久化 `review_findings` | cargo test（输入清单单测；断言清单而非"读不到源码"） |
| AC-8.6 | 4.4.3 freeze 阶段隔离；gate 3 规则 G3-2～G3-8 | cargo test（输入清单单测） |
| AC-8.7 | 4.4.12 逐任务验证；4.9.3 CommandRunner；空命令 `COMMAND_NOT_CONFIGURED` | cargo test（命令退出码 + 状态机逐任务推进） |
| AC-8.8 | 4.4.11 报告解析 → `on_fail` 到 fix；`rounds` +1；阶段条"第 n/5 轮" | cargo test（报告解析 + 状态机） |
| AC-8.9 | 4.4.8 与 7.3 熔断；`reset_breaker`；BreakerPayload | cargo test（5 轮全败 → 熔断 → reset） |
| AC-8.10 | 4.4.9 BLOCKED；GF-7 与 `DOC_BLOCKED_ACCEPTED`；`resolve_checkpoint('accept_blocked')` | cargo test（解析 + 状态机） |
| AC-8.11 | 4.4.7 cp2 摘要与 reject_targets；`tag_delivered`（tag 名含运行 id，X13） | cargo test（状态机 + git tag）+ 界面用例（面板，v1 无法自动化） |
| AC-8.12 | 4.4.10 中断恢复；`run_stages` 按 attempt；`resume_run` / `rollback_run` | cargo test（持久化重载） |
| AC-8.13 | 4.5 Rust 门禁与 4.5.4 对齐测试（CI 设 `SPECPILOT_SKILL_DIR`） | cargo test（正例 + 四缺陷反例 + todo-cli 对齐） |
| AC-8.14 | 4.4.3 输入清单 `input_manifest_json`；`TraceInfo` | cargo test（输入清单） |
| AC-9.1 | 4.6.1 `pipelines/<id>.toml`；内置 `include_str!` 只读；`duplicate_pipeline` | cargo test（存储）+ 界面用例 |
| AC-9.2 | 4.6.2 校验器（码加行列与字段路径）；`validate_pipeline` / `parse_pipeline` / `format_pipeline` | cargo test（校验单测）+ vitest |
| AC-9.3 | 4.6.1 五类阶段 + 回边 + `entry = on_fail`；最小流水线 | cargo test（状态机）+ 界面用例 |
| AC-9.4 | 4.6.4 模板变量；`preview_template` | cargo test（模板渲染，含越界反例） |
| AC-9.5 | `meta.enabled`；`set_pipeline_enabled`；`list_pipelines` 过滤 | cargo test + 界面用例 |
| AC-10.1 | 4.8 Scheduler 信号量（默认 3）；排队中 | cargo test（调度单测） |
| AC-10.2 | 4.8 WorktreeManager 与快照提交 X14 | cargo test（临时仓库；主工作区 status 干净） |
| AC-10.3 | 每运行独立 RunActor；`cancel_run` 杀 Agent 与命令进程树、取消排队中运行 | cargo test（调度与取消单测） |
| AC-10.4 | `start_run` 返回 `GIT_NOT_REPO` → 提示 + `git_init` | 界面用例 |
| AC-11.1 | `command_runs` 表；`command://output` / `finished`；运行 Tab | 界面用例 + cargo test（落库） |
| AC-11.2 | `gate_results` 表；`gate://result`；门禁 Tab 一键复制 | 界面用例 + cargo test（落库） |
| AC-11.3 | 6.2 `runs` 列；`TraceInfo` | cargo test（存储单测） |
| AC-12.1 | settings 表键值；`update_settings` 即时保存；SettingsView 五分页 | cargo test + 界面用例 |
| AC-12.2 | 4.10.4 主题（`data-theme`）；字号 10～20 → CodeMirror 配置 | 界面用例 |
| AC-12.3 | settings `general.max_parallel`、`mirror_order`；语言项（English 即将支持） | 界面用例 |

> 自检说明：附录 A 逐条对应 SRS 4.1 的 67 条验收标准，供阶段 4 冻结用例时直接引用设计落点。**v1 无法自动化的 AC**（阶段 4 冻结用例只能以界面用例或 Windows 实机走查验证，自动化只覆盖其后端 / 状态部分）：AC-2.4、AC-3.1（界面部分）、AC-4.2、AC-4.7、AC-6.2、AC-8.11（面板部分）、AC-10.4、AC-12.2、AC-12.3。
