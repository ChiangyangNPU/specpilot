# 开发文档 —— SpecPilot（个人研发工作台）

> 阶段 4 收尾版本（2027-01-01）。**状态：核心功能已落地并通过自动测试，正处于检查点 2 人工验收/发布准备阶段**。下文 §2 的差异表为阶段 3 历史快照，最新实现清单、架构增量与验证数据见 §10。

## 1. 工程背景

- **工程类型**：从零新建（Tauri 2 + Rust 后端 + React/TS/Vite 前端）。
- **约束**：见 `docs/00-constitution.md`。技能知识不在此仓库（运行时从 Gitee/GitHub 拉取，或本地 `../spec-pilot-skill-local/`）。

## 2. 实现概述

- 与设计文档的**已知差异**（阶段 3 进行中，最终定稿时补齐）：

| 设计约定 | 实际实现 | 差异原因 |
|----------|----------|----------|
| 17 个后端模块全覆盖 | 已实现 error、platform（6 子模块）、redact、gate（4 子模块）、agent 解析（event/login/claude/codex）、pipeline（status_block/template）、workspace（fs_ops）、gitx、store（projects/settings 两张表）、commands/detect、cmd（projects/workspace/git/agents/settings）、app_state | 阶段 3 进行中，其余模块按任务清单继续（见 03-tasks.md） |
| 单元测试在 `src-tauri/tests/*.rs` 且方法名/文档注释携带 TC ID | 当前单测为各源文件内 `#[cfg(test)] mod tests`；方法名未携带 TC 编号 | 属偏差，待阶段 3 收尾时按 03-tasks 要求补测试文件拆分与 TC 标注（将在阶段 4 复核） |
| 事件批量写入 SQLite、run/chat 全套表 | 当前 `store/mod.rs` 仅 `projects`、`settings` 两张表 | 会话/运行/门禁表随流水线引擎任务实现 |
| Skill 源 git 拉取 | 未实现（仅设置读取/写入） | 任务 T23 待做 |
| 对话/流水线/终端 UI | 未实现（工作台目前为项目打开、文件树、编辑器、Git 面板、设置） | 任务 T36~T42 待做 |

## 3. 实际目录结构

```
specpilot/
├── package.json / package-lock.json / vite.config.ts / tsconfig.json / eslint.config.js
├── index.html
├── eslint.config.js
├── scripts/check-i18n.mjs                # 硬编码中文扫描 + 键集合一致性（NFR-7）
├── .github/workflows/ci.yml              # macOS + Windows 矩阵（含 SPECPILOT_SKILL_DIR 对齐用例）
├── src/                                  # 前端
│   ├── main.tsx / App.tsx
│   ├── i18n/{index.ts, zh-CN.ts, en-US.ts}
│   ├── lib/{types.ts, ipc.ts, stream.ts, stream.test.ts, fuzzy.ts, fuzzy.test.ts}
│   ├── stores/app-store.ts               # zustand store（projects/agents/tree/tabs/git/settings）
│   ├── components/Editor.tsx             # CodeMirror 6 编辑器（语言映射、只读、Mod-S）
│   ├── views/{WelcomeView.tsx, Workbench.tsx, SettingsView.tsx}
│   ├── styles/tokens.css
│   └── test/setup.ts
├── src-tauri/
│   ├── Cargo.toml / Cargo.lock / build.rs / tauri.conf.json
│   ├── capabilities/default.json         # core:default + dialog:allow-open + opener:allow-open-url
│   ├── icons/
│   └── src/
│       ├── main.rs / lib.rs / app_state.rs
│       ├── error.rs                      # AppError + ErrorCode（全表）
│       ├── redact.rs                     # 脱敏层（sk-ant-/ghp_/Bearer/KV/userinfo）
│       ├── platform/{mod,paths,eol,shell,env,sandbox,cli_find}.rs
│       ├── gate/{mod,spec,markdown,evaluate,report}.rs
│       ├── agent/{mod,event,login,claude,codex}.rs
│       ├── pipeline/{mod,status_block,template}.rs
│       ├── workspace/{mod,fs_ops}.rs
│       ├── gitx/mod.rs
│       ├── commands/{mod}.rs             # detect（项目命令探测）
│       ├── store/mod.rs                  # SQLite（projects、settings）
│       └── cmd/{mod,projects,workspace,git,agents,settings}.rs
└── docs/                                 # 流水线产物链（00~06 + lessons）
```

## 4. 实现类图

```mermaid
classDiagram
    class AppState {
        +data_dir: PathBuf
        +store: Mutex~Store~
    }
    class Store {
        +open(path) AppResult~Store~
        +list_projects() Vec~ProjectRow~
        +upsert_project(path, name) ProjectRow
        +set_project_commands(...)
        +get_setting(key) Option~String~
        +set_setting(key, value)
    }
    class GateSpec
    class GateReport {
        +passed: bool
        +problems: Vec~Problem~
    }
    class Problem {
        +code: String
        +params: Value
    }
    class ClaudeParseState
    class CodexParseState
    class AgentEvent
    AppState --> Store : 持有
    GateSpec --> GateReport : evaluate() 产出
    GateReport --> Problem : 包含
    ClaudeParseState --> AgentEvent : parse_line()
    CodexParseState --> AgentEvent : parse_line()
```

## 5. 接口/模块实现清单

| 设计接口/模块 | 实现位置（文件） | 状态 | 备注 |
|---------------|------------------|------|------|
| AppError / ErrorCode 全表 | `src/error.rs` | 已完成 | SCREAMING_SNAKE 序列化、details 可选；3 个单测 |
| 路径规范化与越界防护 | `src/platform/paths.rs` | 已完成 | 去 `\\?\`、UNC、盘符大写、词法/符号链接越界；5 个单测 |
| 换行/Shell/EnvPolicy/沙箱矩阵/CLI 发现 | `src/platform/{eol,shell,env,sandbox,cli_find}.rs` | 已完成 | 含代理/TMPDIR/LANG 透传与凭证按 agent 放行；共 12 个单测 |
| 脱敏层 | `src/redact.rs` | 已完成 | 4 个单测 |
| 门禁 Markdown 解析 | `src/gate/markdown.rs` | 已完成 | 三级标题锚定（P0-2）；7 个单测 |
| 四道内置门禁评估器 | `src/gate/evaluate.rs` | 已完成 | 含四缺陷修正（否定结论/ BLOCKED 接受通路/矩阵整行缺失 / 对齐用例）；11 个单测 |
| 06 报告解析与文档契约 | `src/gate/report.rs` | 已完成 | `DOC_BLOCKED_ACCEPTED_PREFIX`、结果/概要/结论解析；4 个单测 |
| Claude / Codex 事件解析器 | `src/agent/{event,claude,codex}.rs` | 已完成（解析层） | 尚未接真实进程录制夹具（T9/T15 待做） |
| 登录态判定（VA-6） | `src/agent/login.rs` | 已完成 | claude JSON / codex 文本（退出码恒 0） |
| 状态块协议 | `src/pipeline/status_block.rs` | 已完成 | DONE/NEED_INPUT/BLOCKED/TASK_DONE；6 个单测 |
| 模板渲染与变量边界 | `src/pipeline/template.rs` | 已完成 | skill/input 越界拒绝；4 个单测 |
| 文件读写与边界 | `src/workspace/fs_ops.rs` | 已完成 | 2MB、二进制、EOL 保留、mtime 冲突；5 个单测 |
| 文件树（.gitignore 感知） | `src/cmd/workspace.rs::list_tree_entries` | 已完成 | 1 个单测（.gitignore 命中不显示、.git / node_modules 默认隐藏、开关生效） |
| Git 封装 | `src/gitx/mod.rs` | 已完成 | status/diff(HEAD)/commit/discard/init/branches/worktree/merge_ff/tag/snapshot；5 个单测 |
| SQLite 存储 | `src/store/mod.rs` | 已完成 | projects/settings/chat_sessions/chat_messages/runs/gate_results/command_runs/run_events 全表；busy_timeout、quick_check 损坏备份、迁移幂等、启动恢复、并发写测试 |
| 项目命令探测 | `src/commands/mod.rs` | 已完成 | package.json/Cargo.toml/pyproject/go.mod/Makefile；2 个单测 |
| Tauri commands：项目/工作区/Git/Agent/设置 | `src/cmd/*.rs` | 已完成 | 21 个命令已注册到 `lib.rs`；Agent 探测 3 个单测 |
| 流水线定义解析（TOML） | `src/pipeline/definition.rs` | 已完成 | 手写简化 schema（gate 用 preset）；3 个单测 |
| 流水线校验 | `src/pipeline/validate.rs` | 已完成 | 阶段 id 唯一/引用/on_fail 规则/reuse/模板变量/路径边界/必需字段；6 个单测 |
| 内置 SpecPilot 定义 | `src-tauri/pipelines/specpilot.toml` + `pipeline/builtin.rs` | 已完成 | 19 阶段，include_str! 嵌入；validate 零错误 |
| 流水线引擎（纯函数状态机） | `src/pipeline/engine.rs` | 已完成 | 线性推进/on_fail 轮次与 trip/reset/澄清/检查点/任务检查；7 个单测 |
| 流水线 RunActor | `src/pipeline/actor.rs` | 已完成（简化版） | 逐 Effect 驱动：agent 子进程（流式 agent://event、状态块解析、会话复用）、命令阶段（shell、超时、command_runs 记录）、门禁评估（gate_results 记录 + gate://result）、检查点载荷（摘要抽取 + reject_targets + accept_blocked/BLOCKED 提取）、RunTaskCheck（逐任务命令验证）；不含 worktree 隔离与 context_dir 隔离 |
| 运行控制 commands | `src/cmd/runs.rs` | 已完成 | start_run（校验 skill/agent/定义、写 runs、起 actor）/ list_runs / get_run / cancel_run / answer_clarification / resolve_checkpoint / reset_breaker / list_gate_results / list_command_runs |
| 前端流水线视图 | `src/views/PipelineView.tsx` + `stores/runs-store.ts` | 已完成 | 启动栏、运行列表、按 uiGroup 聚合的阶段条、澄清卡片、检查点面板（摘要/确认/要求修改/接受 BLOCKED）、熔断面板（新指引）、Agent 实况流、门禁 Tab 与命令 Tab；订阅 run://updated / agent://event / checkpoint://pending / clarify://pending / gate://result / command://finished |
| Agent CLI 参数构造 | `src/agent/spawn.rs` | 已完成 | claude/codex 参数表（resume/model/两档权限）；4 个单测 |
| 对话 commands（流式） | `src/cmd/chat.rs` | 已完成 | create/list/send(流式 agent://event)/stop/delete；进程表与取消 |
| 前端对话视图 | `src/views/ChatView.tsx` + `stores/chat-store.ts` | 已完成 | 会话列表/流式气泡/Markdown/工具调用卡片/停止/⌘↵发送 |
| AgentService spawn / 进程树 / 对话 | `src/agent/spawn.rs`、`cmd/chat.rs` | 已完成 | 参数构造（prompt 走 stdin）、流式解析与取消、进程清理；配合对话/流水线运行 |
| Skill 源管理 | `src/skill/mod.rs` + `cmd/skill.rs` | 已完成 | 镜像顺序拉取（坏镜像自动切换）、本地目录校验、检查更新、版本显示；4 个单测（本地 bare 仓库夹具） |
| 内置终端 | `src/terminal/mod.rs` + `cmd/terminal.rs` + `views/TerminalView.tsx` | 已完成 | portable-pty、读写/resize/清理、`terminal://output`/`closed` 事件；1 个 pty 集成测试 |
| worktree 并行与并发上限 | `cmd/runs.rs::start_run` + `pipeline/actor.rs` | 已完成（简化） | useWorktree 时创建 `workbench/<run-id>` worktree 并以它为根；阶段通过后快照提交；`running_count` + maxParallel 排队；合并仍走 Git 面板 |
| 自定义流水线定义管理 | `cmd/pipelines.rs` + SettingsView 流水线区 | 已完成（简化） | 列表/读取/保存/启停/复制/校验/预览；TOML 源码编辑（无表单模式）；start_run 支持自定义 id 与 skill preflight |
| context_dir 隔离 | `pipeline/actor.rs::prepare_context_dir/copy_outputs_back` | 已完成（简化） | review/freeze 输入拷入 `runs/<id>/ctx/<stage>/`、cwd 指向隔离目录、结束后输出拷回；未记 sha256 |
| resolve_attention 与 run_events trace | `pipeline/engine.rs` + `cmd/runs.rs` + `store/run_events` | 已完成 | retry_stage / skip_gate / treat_as_done / treat_as_clarification；阶段转换、检查点、stage_inputs 审计事件；get_run 返回 events |
| 启动恢复与断点续跑 | `store/mod.rs::recover_interrupted_runs` + `app_state.rs` + `engine.rs::RunCommand::Resume` + `cmd/runs.rs::resume_run` | 已完成 | 启动时把遗留 queued/running 运行标为 interrupted（检查点等待中的保持不变）；UI「从断点续跑」重入当前阶段（已通过阶段不重跑）；2 个 store 测试 + 1 个引擎测试 |
| 前端 store 单测 | `src/stores/chat-store.test.ts`、`src/stores/runs-store.test.ts` | 已完成 | 事件批处理/去重/检查点与澄清过滤/工具卡片等 8 个用例 |
| 流水线 format/parse | `cmd/pipelines.rs::parse_pipeline/format_pipeline` | 已完成 | TOML ↔ 表单模型 JSON 往返；2 个测试 |
| 运行回退与 worktree 清理 | `pipeline/engine.rs::RunCommand::Rollback` + `cmd/runs.rs::rollback_run/cleanup_worktree` + `gitx::branch_delete` | 已完成 | 回退重置目标及后续阶段；移除 worktree 并可选删分支；2 个测试 |
| 命令/日志分片读取 | `cmd/runs.rs::read_command_output/read_agent_log` + `slice_chunk` | 已完成 | 分页 {chunk,eof}；agent 日志缺失返回 LOG_NOT_FOUND；1 个测试 |
| 性能基准 | `scripts/perf-smoke.mjs` + `bench_tree_10k` + `stream-latency.test.ts` | 已完成 | 1 万文件树 30ms（≤2s）；流式投递 <300ms；冷启动需桌面会话（SKIPPED，人工测量）；2 个测试 |
| 快捷键与快速打开 | `src/lib/hotkeys.ts` + Workbench QuickOpen | 已完成 | 8 个快捷键注册表+匹配器（4 测试）；⌘K 快速打开、⌘. 停止、⌘` 终端；3 个测试 |
| 危险操作二次确认 | `src/lib/confirm.ts` + 各操作接入 | 已完成 | 放弃更改 / 删除会话 / 完全自动 / 合并分支 / 清理 worktree 均确认；2 个测试 |
| CP2 摘要补齐 | `pipeline/actor.rs::resolve_summary_source` + `specpilot.toml` cp2 5 块摘要 + 复制按钮 | 已完成 | 摘要源抽取测试；验收路径/人工清单/交付清单/NFR/报告结论 |
| 文件监听 | `src/workspace/watch.rs` + `cmd/projects.rs` + 前端 `workspace://changed` 监听 | 已完成 | notify 递归监听、200ms 合并、按项目启动 watcher；前端刷新文件树并重载未修改 Tab；1 个测试（TC-96） |
| 打包 | `npx tauri build` / `npm run dist:tauri:mac:signed` | 已完成 | 版本 0.0.1 实测：签名构建产出 `SpecPilot.app`（ad-hoc 签名）、dmg、`SpecPilot.app.tar.gz` + `.sig`；`scripts/perf-smoke.mjs` 已实现（冷启动待桌面会话实测） |
| 终端 pty | `src/terminal/*` | 已完成 | portable-pty + xterm.js，支持多终端标签（terminal-store） |
| 调度器 / worktree 运行隔离 | `src/cmd/runs.rs` + `src/gitx/mod.rs` | 已完成 | running_count + maxParallel 排队；`workbench/<run-id>` worktree 隔离、快照提交与清理 |
| 前端：i18n / 类型 / 批处理 / 模糊搜索 / 编辑器 / 工作台 3 面板 | `src/**` | 已完成 | tsc/eslint/build/vitest 8 用例全过；i18n 扫描 0 退出 |
| 前端：对话视图、流水线视图、终端、流水线编辑器 | `src/views/*` | 已完成 | 对话/流水线/终端（多标签）/设置（外观、Agent、Skill、流水线、通用、更新、关于） |

## 6. 单元测试清单

| 测试文件 | 被测类/模块 | 用例数 | 来源用例 ID | 覆盖场景 |
|----------|-------------|--------|-------------|----------|
| `src-tauri/src/**`（内联 `#[cfg(test)]`） | error、platform、redact、gate、agent 解析、pipeline 模板/状态块、fs_ops、gitx、store、commands::detect、cmd::agents/settings | 138（cargo test 实测全绿，另有 1 个 ignored 基准经 perf-smoke 实测通过） | 方法名暂未携带 TC 编号（偏差见第 2 节）；对应 TC 映射：门禁→TC-40/41/45/46/47/48/49/51、平台→TC-78/93、脱敏→TC-79、事件解析→TC-10/14/83、文件→TC-20/21/22、git→TC-25/26/27/29、状态块→TC-45 | 正常/边界/异常 |
| `src/lib/stream.test.ts` | 批处理与 seq 去重 | 4 | TC-09、NFR-2（TC-86） | 正常/边界 |
| `src/lib/fuzzy.test.ts` | 模糊搜索 | 4 | TC-16、TC-24 | 正常/边界 |

**真实运行记录（2027-01-01）**：

- `cargo test --manifest-path src-tauri/Cargo.toml`（带 `SPECPILOT_SKILL_DIR=../spec-pilot-skill-local`）：**138 passed, 0 failed（+1 ignored 基准 30ms）**（含 `alignment_with_todo_cli_docs_when_skill_dir_present`：四道门禁对 skill 仓库真实 todo-cli 产物全部通过）
- `npx vitest run`：**23 passed**（7 文件）
- `npx tsc --noEmit`、`npx eslint .`、`npm run build`、`node scripts/check-i18n.mjs --fixture`：退出码 0
- `cargo fmt --check`：退出码 0；`cargo clippy --all-targets -- -D warnings`：退出码 0（离线模式验证）

## 7. 本地运行指南

```bash
# 1) 安装前端依赖
npm install

# 2) 开发运行（需要 Rust stable；Tauri CLI 在 devDependencies 中）
npm run tauri dev

# 3) 前端检查与单测
npx tsc --noEmit
npx eslint .
npx vitest run
node scripts/check-i18n.mjs --fixture

# 4) Rust 单测（含门禁对齐用例需 skill 仓库副本）
SPECPILOT_SKILL_DIR="$(pwd)/../spec-pilot-skill-local" cargo test --manifest-path src-tauri/Cargo.toml

# 5) 构建
npm run build
```

> 说明：若本机 crates.io 稀疏索引访问缓慢，可在命令前加 `cargo --config 'source.crates-io.replace-with="rsproxy-sparse"' --config 'source.rsproxy-sparse.registry="sparse+https://rsproxy.cn/index/"' …`（仅本次命令生效，不改全局配置）。

## 8. 开发记录

| 日期 | 问题/决策 | 处理方式 |
|------|-----------|----------|
| 2027-01-01 | crates.io 稀疏索引请求单次 >8s 导致 `cargo build` 长时间停在依赖解析 | 本次命令用 `--config` 切换 rsproxy 镜像（不改全局配置），编译恢复 |
| 2027-01-01 | `redact.rs` 正则 raw string 内写 `\"` 导致编译失败 | 改用 `r#"..."#` |
| 2027-01-01 | 门禁对齐测试 fixture 缺「接口定义」标题导致 G3-7 未触发 | 修正 fixture 标题，G3-7 按设计触发 |
| 2027-01-01 | 子代理因额度中断（设计复核 / 任务拆解收尾） | 主代理接手：补齐复核记录并生成 03-tasks.md |

## 9. 产出物自检

- [x] 与设计的差异全部记录在差异表（第 2 节，阶段 3 进行中版本）
- [ ] 单元测试覆盖正常/边界/异常三类场景，且携带来源用例 ID（TC 标注待补，见第 2 节）
- [x] 本地运行指南按文档真实执行过一次（第 6 节记录的命令均已执行）
- [x] 实现未超出需求范围
- [x] 构建、Lint、单元测试真实运行且全绿（阶段 4 收尾：cargo fmt --check、cargo clippy --all-targets -- -D warnings、cargo test 148 passed / 1 ignored、vitest 13 文件 49 passed、tsc、eslint、i18n 扫描、npm run build、签名构建退出码均为 0）
- [x] 项目自身 README 已写（见根目录 README.md）

## 10. 阶段 4 增量架构与状态（2027-01-01）

> 以下为阶段 3 之后新增/演进的实现，与 §2 历史快照冲突处以本节为准。

### 10.1 后端新增模块

- `pipeline/{definition,validate,template,status_block,engine,builtin,actor}.rs`：TOML 流水线定义解析校验（`pipelines/specpilot.toml` 内置 19 阶段）、模板渲染、状态块协议、纯状态机（on_fail 轮次 / 熔断 / 澄清 / 检查点 / 续跑 / 回滚）、`RunActor` 执行效果（Agent 启动、命令执行、门禁评估、context_dir 隔离、worktree 快照）。
- `cmd/{runs,chat,pipelines,skill,terminal,window}.rs`：流水线运行控制、对话会话与流式事件、流水线编辑器、Skill 源拉取/检查更新/本地目录、内置终端 pty、自绘窗口控制。
- `skill/mod.rs`：git 拉取（Gitee→GitHub 镜像兜底）、`SKILL.md` 校验、运行快照。
- `terminal/mod.rs`：portable-pty 会话、读取线程、resize、进程组清理。
- `workspace/watch.rs`：notify 防抖（200ms）→ `workspace://changed` 事件。
- `updater.rs`：`tauri-plugin-updater` 自动更新（minisign 验签、双源端点、`-Fix-N` 版本比较、原生确认对话框、`update://status` 事件、重启前 `update://save-request` 保存握手、失败提示与公钥缺失指引）。
- `agent/login.rs`：codex 自定义供应商（`~/.codex/config.toml` 的 `experimental_bearer_token` / `env_key` / `requires_openai_auth=false`）登录态判定，修复 CC Switch 场景误报未登录。
- `platform/env.rs`：GUI 启动 PATH 补齐（`/opt/homebrew/bin` 等），修复 npm 安装的 codex 探测失败。

### 10.2 前端新增模块

- `components/{TitleBar,ShortcutHelp,Editor}.tsx`：自绘标题栏（Mac 镜像红绿灯、Windows 自绘窗口按钮、主题切换、键盘快捷键、设置入口）、快捷键帮助弹窗（`Mod+/`）、CodeMirror 6 编辑器。
- `views/{WelcomeView,Workbench,ChatView,PipelineView,TerminalView,SettingsView}.tsx`：三栏圆角卡片工作台、分色页签与右键菜单、多终端标签、流式对话、流水线控制面板、TMD 风格设置弹窗（拖拽/固定尺寸/scroll-spy 导航、外观/Agent/Skill/流水线/通用/更新/关于）。
- `lib/`：`theme-presets.ts` + `theme-preset-css.ts`（6 套主题配色预设注入）、`scroll-spy.ts`、`layout.ts`（栏宽与侧栏显隐持久化 + 网格列生成）、`tree.ts`（扁平文件列表 → 目录层级树 + 折叠持久化）、`hotkeys.ts`（快捷键表/匹配/平台化按键标签）、`fuzzy.ts`、`stream.ts`、`confirm.ts`。
- `stores/`：`app-store`（含 openFile 自动切编辑器、closeAllTabs）、`chat-store`、`runs-store`、`update-store`（`update://status` 订阅与 check/download/install）、`terminal-store`（多终端会话）。
- `i18n/`：`zh-CN` / `en-US` 双语，`setLanguage` 响应式切换（设置 → 通用 → 语言，`<html lang>` 与本地缓存同步）。
- 图标：`src/assets/mark.svg` 为唯一矢量源，Tauri CLI 导出 `src-tauri/icons/` 全套 PNG/ICO/ICNS 与 Windows Store 图标。

### 10.3 工程/发布增量

- 更新签名：`src-tauri/tauri.updater.conf.json` + `scripts/tauri-build-signed.mjs`（`dist:tauri:mac:signed` / `dist:tauri:win:signed`）；私钥 `~/.tauri/specpilot-updater.key`，公钥在 `tauri.conf.json` `plugins.updater.pubkey`。
- 发布链路：`.github/workflows/release.yml`（tag `v*` 双平台签名构建 → `latest.json` → GitHub Release + Gitee Release/元数据）；`scripts/make-tauri-latest.mjs`、`scripts/extract-release-notes.mjs`、`CHANGELOG.md`。
- 提交/推送规范：`.githooks/pre-commit`（fmt + tsc）与 `docs/git-multi-remote.md`、`docs/打包发布.md`。
- 测试快照：Rust 148 passed / 1 ignored、前端 vitest 13 文件 49 用例；`cargo fmt --check`、`cargo clippy --all-targets -- -D warnings`、`tsc --noEmit`、`eslint`、`check-i18n`、`npm run build`、`dist:tauri:mac:signed` 全绿（版本 0.0.1）。

## 11. 界面与更新器实现细节（阶段 4 增量）

### 11.1 应用内更新器与签名构建

- **后端** `src-tauri/src/updater.rs`：
  - `UpdaterState { auto_check: AtomicBool, busy: AtomicBool, save_ack: Mutex<Option<oneshot::Sender<bool>>> }`；启动时从 SQLite `app_settings.general.autoCheckUpdate` 恢复开关。
  - 命令：`update_check`（检查 → 有新版时用 `tauri-plugin-dialog` 弹原生确认对话框，文案随当前语言中/英文 → 同意后后台下载安装）、`update_download`（跳过对话框直接下载安装）、`update_install`（`app.restart()`）、`update_save_result`（保存握手回执）。
  - 事件：`update://status`（`checking` / `available {version, releaseNotes}` / `not-available` / `downloading {percent}`（≥1% 节流）/ `downloaded` / `error {message}`）与 `update://save-request`（重启前请求前端保存，5 秒超时放行）。
  - 版本比较：`is_update(current, release)` 通过 `tauri_plugin_updater::Builder::default_version_comparator` 注册；同 base 上 `-Fix-N` 比正式版新，Fix 链内按数字递增（`Fix-10 > Fix-2`），非 Fix 的 beta/rc 遵循标准 semver；`fix_num` 解析大小写/分隔符变体（`Fix-1`/`fix.2`/`FIX-10`），有 17 组矩阵测试。
  - 公钥读取：`app.config().plugins.0["updater"]["pubkey"]`；为空时报错并给出配置指引，自动检查跳过避免静默报错；`busy` 原子闸避免自动/手动并发。
  - 保存握手后 `app.restart()` 触发 Tauri 退出事件，`lib.rs` 的 `RunEvent::Exit` 钩子负责清理终端进程组与取消活动流水线。
- **前端** `src/stores/update-store.ts`：zustand 保存更新状态并提供 `check/download/install`；`subscribeUpdateEvents()` 在 `App.tsx` 启动时订阅 `update://status`；`App.tsx` 同时监听 `update://save-request`，依次保存所有 dirty 编辑器标签后调用 `update_save_result { ok }`。设置 → 更新分区展示开关、按钮、状态文案与当前版本（`__APP_VERSION__` 由 Vite 从 package.json 注入）。
- **配置** `src-tauri/tauri.conf.json`：`plugins.updater.endpoints` 双源（Gitee raw master `releases/latest.json` 为主、GitHub `releases/latest/download/latest.json` 为备）；`pubkey` 为 `~/.tauri/specpilot-updater.key.pub` 内容；`bundle.createUpdaterArtifacts` 不写在基础配置中，由 `src-tauri/tauri.updater.conf.json` 覆盖层仅在签名构建时开启。
- **签名构建** `scripts/tauri-build-signed.mjs`：`npm run dist:tauri:mac:signed` / `dist:tauri:win:signed`；私钥解析 `$TAURI_SIGNING_PRIVATE_KEY` → `$SPECPILOT_UPDATER_KEY_PATH` → `~/.tauri/specpilot-updater.key`；macOS 产物为 dmg + `SpecPilot.app.tar.gz` + `.sig`，Windows 为 NSIS exe + `.exe.sig`；Mac 保持 Tauri 默认 ad-hoc 签名（不做 Apple 公证/签名），更新包由 minisign 签名校验。
- **发布工具**：`scripts/make-tauri-latest.mjs`（生成 `latest.json`：`windows-x86_64`/`darwin-aarch64` 条目，signature 为 `.sig` 文本，url 指向 Gitee Release 附件）、`scripts/extract-release-notes.mjs`（从 CHANGELOG 提取当前版本，`--strict` 校验）、`scripts/set-version.mjs`（`npm run version:bump -- fix|patch|minor|major|显式版本`，同步 package.json/package-lock/Cargo.toml/Cargo.lock/tauri.conf 五处，`fix` 递增 `-Fix-N`）、`.github/workflows/release.yml`。
- **设置持久化**：`general.autoCheckUpdate` 加入 `GeneralDto`（serde default=false）与前端 `SettingsDto`；`update_settings` 处理该字段并同步 `UpdaterState::set_auto`。

### 11.2 自绘标题栏

- **窗口创建** `src-tauri/src/window.rs::create_main_window`：`tauri::WebviewWindowBuilder` 创建 `main` 窗口（1400×900，最小 960×600）；macOS 使用 `TitleBarStyle::Overlay` + `hidden_title(true)` + `traffic_light_position(16, 25)`；非 macOS `decorations(false)` 完全自绘。`tauri.conf.json` 中 `app.windows` 为空，窗口由 Rust setup 创建。
- **前端** `src/components/TitleBar.tsx`：
  - 整条标题栏 `mousedown`（非按钮/输入/`[data-no-drag]` 目标）调用 `getCurrentWindow().startDragging()`；双击调用 Rust 命令 `win_max_toggle`；非 mac 记 `onResized`/`isMaximized` 切换最大化/还原图标。
  - 不显示产品名，仅 22px 图标（`src/assets/mark.svg`）；主题按钮与图标成组 `.titlebar-mirror`：Mac 在右侧边界（`主题切换 → 图标`），Windows 在左侧边界（`图标 → 主题切换`），镜像红绿灯/窗口按钮位置。
  - 主题按钮浅色显示月亮、深色显示太阳（`MoonIcon`/`SunIcon`，与 TMD 一致的路径），点击调用 `updateSettings({ appearance: { theme: "dark" | "light" } })`；`system` 时按 `matchMedia("(prefers-color-scheme: dark)")` 解析实际深浅。
  - Windows/Linux 右侧自绘最小化/最大化/关闭按钮调用 `cmd::window::win_minimize` / `win_max_toggle` / `win_close`；平台类由 `src/main.tsx` 按 `navigator.userAgent` 添加 `platform-mac` / `platform-win`，供 CSS 区分左侧 80px 红绿灯留白等。
- **capabilities** `src-tauri/capabilities/default.json`：`core:default`、`core:window:allow-start-dragging`、`core:window:allow-is-maximized`、`core:event:allow-listen/unlisten`、`dialog:allow-open`、`opener:allow-open-url`（`http://*`、`https://*`、`mailto:*`）。

### 11.3 主题系统与配色预设

- **基础令牌** `src/styles/tokens.css`：`:root` 与 `:root[data-theme="dark"]` 两套 CSS 变量（背景/前景/边框/accent/状态色/阴影/圆角）；新增 `--canvas` 画布色、`--panel-radius: 12px`、`--panel-shadow`，用于三栏圆角卡片；`body` 与 `.app-shell` 使用画布色。
- **配色预设** `src/lib/theme-preset-css.ts` + `src/lib/theme-presets.ts`：
  - 6 张预设卡：简约白 / 深色（default 预设 + light/dark）、护眼米黄（sepia）、护眼绿（green）、液态玻璃（glass）、液态玻璃 Pro（liquid）；`THEME_CARDS` 描述卡片 id/preset/theme/预览类。
  - `presetCss(id, light, dark)` 生成 `html[data-preset='<id>'][data-theme='light'|'dark']` 变量覆盖；`applyThemePreset(id)` 注入/更新 `<style id="theme-preset-style">` 并写 `html.dataset.preset`，为 liquid 挂载 `#sp-lens-holder`（内嵌 SVG 折射位移透镜 `#sp-lens`）。
  - 玻璃/液态预设额外设置壁纸背景、卡片背景毛玻璃 `backdrop-filter` 与圆角面板适配；`prefers-reduced-transparency` 时降级为不透明。
- **App 同步** `src/App.tsx`：`settings.appearance.theme` → `data-theme`（`system` 读 `prefers-color-scheme`）；`settings.appearance.themePreset` → `applyThemePreset`；两者正交。
- **设置 UI**：外观分区 6 张 `theme-card` 预览选择 + 深浅模式三态 chips + 编辑器字号（10–20）；选择卡片同时写入 `theme` 与 `themePreset`。

### 11.4 三栏圆角布局、可拖拽分隔条与侧栏显隐

- **布局** `src/views/Workbench.tsx`：`.workbench` 为 CSS Grid，列模板由 `lib/layout.ts::gridColumns(layout, showLeft, showRight)` 生成，支持左右侧栏 4 种显隐组合；`.left-nav` / `.center` / `.right-panel` 为 12px 圆角卡片（边框 + 阴影 + `overflow: hidden`），画布 `.workbench` 留 2/10/10 内边距。
- **拖拽调宽** `src/lib/layout.ts`：左栏 180–480、右栏 220–640、中间区最小 320、分隔手柄宽 6px；`clampLeftWidth` / `clampRightWidth` 在拖动时按容器内容宽度限制，`normalizeLayout` 在窗口缩小时先压右栏再压左栏；`Workbench` 中 `pointerdown + setPointerCapture` 监听 `pointermove` 实时更新，双击分隔条恢复默认宽度（256/320）；`ResizeObserver` 在窗口尺寸变化时收敛布局；`gridContentWidth()` 扣除 padding 计算列宽口径。
- **持久化**：`specpilot.workbench.layout`（`{left,right}` JSON）、`specpilot.workbench.showTree`、`specpilot.workbench.showLeft`，`parseLayout` 防御非法/越界值。
- **分隔条样式**：`.resizer` 6px 命中区，默认透明，hover/拖动时显示 2px 圆角 accent 高亮条；拖动时 `.workbench.resizing` 禁用文本选择并显示 `col-resize` 光标。
- **侧栏显隐**：中间页签行最左/最右的 `.center-tabs-toggle` 按钮分别切换左右侧栏（tooltip「显示/隐藏会话栏」「显示/隐藏文件树」）。

### 11.5 页签分色、右键菜单与多终端标签

- **分色页签**：`.center-tab` 以 `--tab-color` 定义每类主题色（对话 `#3b82f6` / 流水线 `#8b5cf6` / 编辑器 `#10b981` / 终端 `#f59e0b`），`color-mix` 生成 9% 常态底、17% hover、26% 选中底与边框/内描边高亮。
- **右键菜单**：`Workbench.tsx` 的 `openTabMenu(e, mode)` 按页签生成 `ContextMenuItem[]`：对话→新建会话；编辑器→保存当前文件/关闭当前文件/关闭全部文件（有未保存时 `confirmDanger` 确认）；终端→新建终端/关闭当前终端/关闭全部终端；流水线→刷新运行列表。`.context-menu` 固定定位并按视口边缘收敛，点击外部或 Esc 关闭。
- **多终端** `src/stores/terminal-store.ts` + `src/views/TerminalView.tsx`：
  - Store：`tabs: {id,index}[]`、`activeId`、`nextIndex`，`create/select/close/closeActive/closeAll/syncProject`；切换项目重置会话。
  - 视图：顶部 `.terminal-tabs`（终端 N 标签 + 关闭 × + `+` 新建），`.terminal-panes` 下每个会话一个 `TerminalPane`；非激活 pane 用 `display: none` 隐藏但保持挂载，切换标签保留 xterm/pty 状态；激活时 `requestAnimationFrame` 执行 `fit()` 并发送 `terminal_resize`；`ResizeObserver` 同步尺寸。
  - 每个 `TerminalPane` 独立 `terminal_open`/`terminal_write`/`terminal_resize`/`terminal_close`，监听 `terminal://output` / `terminal://closed`，卸载时关闭 pty 并 dispose xterm。
- **页签显隐按钮**：`IconSidebarLeft` / `IconSidebarRight` 与 `.center-tabs-toggle`。

### 11.6 语言切换（i18n）

- `src/i18n/index.ts`：`Language = "zh-CN" | "en-US"`、`LANGUAGES`、`normalizeLanguage`、`getLanguage`、`setLanguage`（更新 `current`、写入 `<html lang>` 与 `localStorage["specpilot.language"]`）；模块加载时从 localStorage 初始化，避免首屏闪中文；`t(key, params)` 读取当前语言目录并替换 `{param}` 占位符。
- `src/i18n/zh-CN.ts` / `en-US.ts`：键集合严格一致（`enUS: Record<MessageKey, string>`），`scripts/check-i18n.mjs` 扫描 JSX 中硬编码中文并校验键集合、支持 `--fixture` 自检。
- **同步机制**：`App.tsx` 以 `settings.language` 为持久化来源，渲染子树前比较 `getLanguage() !== language` 时调用 `setLanguage(language)`，因此切换后整个界面立即使用新语言；设置 → 通用 → 语言用 `.chip-btn` 组（`LANGUAGES.map`）发送 `updateSettings({ language })`；后端 `cmd/settings.rs::update_settings` 校验 `"zh-CN" | "en-US"` 并写回 SQLite `app_settings`。
- **后端文案**：更新器原生对话框按当前设置语言选择中/英文文案；其余界面文案全部经 `t()` 获取。

### 11.7 文件树目录层级折叠

- `src/lib/tree.ts`：`buildTree(entries)` 将后端扁平 `FileEntryDto[]` 组装为 `TreeNode{name,path,isDir,children}`；目录优先、`localeCompare(..., {numeric:true, sensitivity:"base"})` 自然排序；自动补齐缺失父目录、去重、忽略空路径；`parseCollapsedDirs/loadCollapsedDirs/saveCollapsedDirs` 持久化折叠目录集合到 `specpilot.tree.collapsed`。
- `Workbench.tsx::FileTree`：递归渲染 `ul.tree-root` / `ul.tree-children`；目录按钮带 ▸/▾ 箭头并 `aria-expanded`，点击切换折叠；文件按钮显示文件名（title 为完整相对路径），点击 `openFile(path)`，当前 `activePath` 高亮；过滤输入按路径包含匹配（仅保留命中文件，自动展开全部命中父目录），无结果显示空提示；`显示 node_modules` 开关调用 `showHidden` 重新加载树。
- 点击文件打开时 `app-store.openFile` 同时把 `centerMode` 置为 `"editor"`（修复 BUG-15），重复点击已打开标签也会切回编辑器；`reloadCleanTabs` 在工作区变更事件后重载未修改标签。
- 样式：`.tree-row/.tree-chevron/.tree-name/.tree-dir/.tree-file.active/.tree-empty`，按深度缩进（目录 `8 + depth*13`，文件另加 14px 对齐）。

### 11.8 快捷键与帮助弹窗

- `src/lib/hotkeys.ts`：`HOTKEY_TABLE` 注册 `send(Mod+Enter)`、`stop(Mod+.)`、`save(Mod+S)`、`closeTab(Mod+W)`、`quickOpen(Mod+K)`、``terminal(Mod+`)``、`settings(Mod+,)`、`help(Mod+/)`、`escape(Escape)`；`matchHotkey` 校验 Mod/Shift 与键名（大小写不敏感）；`hotkeyOf(e)` 返回命中的 id；`formatCombo(combo, isMac)` 生成平台化按键徽标（Mac `⌘⇧K`/`↵`/`Esc`，Windows `Ctrl+Shift+K`/`Enter`）。
- `App.tsx` 全局 keydown 用 `hotkeyOf` 分发设置/帮助/Esc；`Workbench.tsx` 分发保存/关闭标签/快速打开/停止终端切换；`ChatView.tsx` 输入框处理发送；`ShortcutHelp.tsx` 渲染分组列表（通用/编辑器/对话/终端），用 `<kbd>` 展示按键；入口为标题栏键盘图标按钮或 `Mod+/`，点击遮罩或 Esc 关闭。
- 测试：`src/lib/hotkeys.test.ts` 覆盖表项、Mod 双平台匹配、Escape/Shift 区分、事件映射与 `formatCombo`。

### 11.9 设置弹窗交互（TMD 风格）

- `SettingsView.tsx` 单列内容：5+2 个 `<section id="sec-*">` 同屏渲染在 `.settings-content` 滚动容器；左侧 `.settings-nav` 点击调用 `content.scrollTo({top: section.offsetTop, behavior: "smooth"})`；`onContentScroll` 用 `src/lib/scroll-spy.ts::activeSectionAt(offsets, scrollTop, clientHeight, scrollHeight, tolerance=32)` 计算高亮项（滚到底部强制最后一类）。
- 弹窗 `.settings-modal` 固定 `width: min(720px, 100vw-48px)`、`height: min(640px, 100vh-96px)`，内容切换不跳动；标题栏 `.settings-header` 设置 `cursor: move`，`pointerdown`（排除 `[data-no-drag]` 关闭按钮）切换到 fixed 定位并用 `setPointerCapture` 拖动，`pointermove` 限制在视口内；关闭叠加层（overlay 点击）与 Esc。
- 导航分区：外观、Agent、Skill 源、流水线、通用、更新、关于；通用含并行上限与语言；更新含自动检查/检查/状态/版本；关于含邮箱/GitHub/Gitee/许可/第三方组件，链接用 `@tauri-apps/plugin-opener` 的 `openUrl`。

### 11.10 依赖清单、测试快照与数据/日志目录

**前端依赖（`npm ls --depth=0`，2027-01-01）**

```
specpilot@0.0.1
├── @codemirror/autocomplete@6.20.4   ├── @codemirror/commands@6.11.2
├── @codemirror/lang-css@6.3.1        ├── @codemirror/lang-html@6.4.12
├── @codemirror/lang-javascript@6.2.5 ├── @codemirror/lang-json@6.0.2
├── @codemirror/lang-markdown@6.5.3   ├── @codemirror/lang-python@6.2.1
├── @codemirror/lang-rust@6.0.2       ├── @codemirror/language@6.13.1
├── @codemirror/legacy-modes@6.5.5    ├── @codemirror/search@6.7.3
├── @codemirror/state@6.7.6           ├── @codemirror/view@6.44.5
├── @eslint/js@9.39.5                 ├── @tanstack/react-virtual@3.15.7
├── @tauri-apps/api@2.13.0            ├── @tauri-apps/cli@2.13.1
├── @tauri-apps/plugin-dialog@2.9.0   ├── @tauri-apps/plugin-opener@2.7.3
├── @testing-library/jest-dom@6.10.0  ├── @testing-library/react@16.3.3
├── @types/node@24.19.5               ├── @types/react@19.3.4
├── @types/react-dom@19.3.0           ├── @vitejs/plugin-react@6.4.0
├── @vitest/coverage-v8@4.1.12        ├── @xterm/addon-fit@0.11.0
├── @xterm/xterm@5.5.0                ├── eslint@9.39.4
├── globals@16.5.0                    ├── highlight.js@11.13.0
├── jsdom@27.4.0                      ├── react@19.3.1
├── react-dom@19.3.1                  ├── react-markdown@10.1.0
├── rehype-highlight@7.0.2            ├── remark-gfm@4.0.1
├── typescript-eslint@8.79.0          ├── typescript@5.9.3
├── vite@8.4.6                        ├── vitest@4.1.12
└── zustand@5.1.1
```

**Rust 依赖（`cargo tree --depth 1`，2027-01-01）**

```
specpilot v0.0.1
├── chrono v0.4.46
├── ignore v0.4.35                    ├── libc v0.2.192
├── notify v9.0.1                     ├── portable-pty v0.9.0
├── process-wrap v11.1.0              ├── regex v1.13.2
├── rusqlite v0.44.0                  ├── semver v1.0.28
├── serde v1.0.230                    ├── serde_json v1.0.158
├── tauri v2.13.1                     ├── tauri-plugin-dialog v2.9.0
├── tauri-plugin-opener v2.7.3        ├── tauri-plugin-updater v2.14.1
├── thiserror v2.0.30                 ├── tokio v1.55.1
├── toml v1.2.3+spec-1.1.0            ├── tracing v0.1.45
├── tracing-subscriber v0.3.24        ├── uuid v1.30.1
├── which v8.0.7                      ├── [build] tauri-build v2.8.1
└── [dev] tempfile v3.27.0
```

**测试与构建快照**：Rust `cargo test` 158 lib passed + 3 fixtures 集成 passed / 1 ignored；前端 vitest 13 文件 / 49 用例；fmt/clippy/tsc/eslint/check-i18n/build 全 0；`dist:tauri:mac:signed` 成功（0.0.1）。

### 11.11 实测记录（冷启动 / 覆盖率 / 真实 CLI 夹具）

- **冷启动（TC-84 / T43）**：`scripts/perf-smoke.mjs` 在 macOS 桌面会话自动 spawn release app（全新 `SPECPILOT_DATA_DIR` 临时目录 + `SPECPILOT_STARTUP_FILE` 标记），前端首帧渲染后经 `App.tsx` `requestAnimationFrame` 调 `cmd::window::report_ready` 记录自 `APP_START` 起耗时；实测 `cold_start_ms=985`（wall 1656ms，预算 3000ms）PASS；同脚本 `tree_10k_ms=32`（预算 2000）PASS、`stream_latency=PASS`（预算 300ms）。`app_state::default_data_dir` 支持 `SPECPILOT_DATA_DIR` 覆盖以便隔离测量。
- **覆盖率（TC-87 / T45）**：
  - 前端 `npx vitest run --coverage`：13 文件 49 用例通过，生成 `coverage/coverage-summary.json`（`src/lib` 行覆盖 86.97%）。
  - Rust `cargo llvm-cov --manifest-path src-tauri/Cargo.toml --summary-only`（`llvm-tools-preview` + `cargo-llvm-cov 0.9.4`）：核心模块行覆盖率全部 ≥70%——`pipeline/engine.rs` 89.66%、`gate/evaluate.rs` 90.46%、`agent/{claude,codex,event,login,spawn}` 93.38/81.10/100/91.28/100%、`skill/mod.rs` 77.30%、`gitx/mod.rs` 89.09%、`platform/paths.rs` 93.44%、`platform/env.rs` 97.18%、`store/mod.rs` 95.78%、`redact.rs` 100%；全仓合计 61.81%（命令/actor/updater 等未单测部分拉低，非核心阈值项）。
- **真实 CLI 夹具（T9）**：`src-tauri/tests/fixtures/{claude,codex}` 录制 Claude 2.1.358 与 codex-cli 0.180.0 的 new-session / resume / tool-call / cancel / not-logged-in 场景；`tests/fixtures.rs` 3 项校验通过；录制中发现并修复 3 个真实 CLI 差异（`--verbose`、codex resume 参数、Claude `is_error`+`success` 鉴权判定；详见 02-design §11.3 与 06 报告 BUG-18～20）。

**数据目录布局**（`app_state.rs::default_data_dir`）：
- macOS `~/Library/Application Support/SpecPilot`；Windows `%APPDATA%\SpecPilot`；Linux `~/.local/share/SpecPilot`（失败回退系统临时目录 `SpecPilot`）。
- `specpilot.db`：SQLite 数据库（projects/settings/chat/runs/gate_results/command_runs/run_events 等表，损坏时 quick_check 备份重建）。
- `skills/current`：Skill 源当前检出；`runs/<run_id>/skill`：每次运行的 Skill 快照；`pipelines/`：用户自定义流水线 TOML。
- `logs/<process_run_id>.log`：Agent 运行原始日志（`read_agent_log` 分片读取）；`logs/app/specpilot.log.YYYY-MM-DD`：应用 tracing 日志（`logging.rs`，按天轮转、保留 7 天）；命令输出存于 `command_runs` 表。
- 外部配置/密钥（不属于应用数据目录）：`~/.codex/config.toml`（Codex 供应商，含 CC Switch）、`~/.tauri/specpilot-updater.key`（更新签名私钥，不入库）。

### 11.12 收尾模块补充（T4 / T7 / T12 / T15）

- **T4 `events.rs`**：集中定义 02-design §9.3 全部 14 个事件名常量（`ALL` 与设计表一致，单测校验）；`emit_run(app, name, run_id, payload)` 对对象载荷自动补 `runId` 后发射，`emit_agent(app, session_key, seq, event)` 统一发射 `agent://event`；`chat.rs` / `actor.rs` / `terminal.rs` / `projects.rs` / `engine.rs` 的发射点改为引用常量/封装；`src/lib/types.ts` 同步 `EVENT_NAMES`。
- **T7 `logging.rs`**：`init(data_dir)` 初始化 tracing subscriber，写入 `<app_data>/logs/app/specpilot.log.YYYY-MM-DD`（`DailyLogWriter` 线程安全按天轮转，`prune_old_logs` 保留最近 7 天；`RUST_LOG` 可覆盖级别）；启动时在 `lib.rs::run()` 调用并记录启动日志；单测覆盖日志路径/轮转文件名、7 天清理、写入落盘、脱敏先于 env 调试输出（同时修复 `redact.rs` 前缀键漏遮 BUG-23）。
- **T12 `gate/report.rs`**：新增 `mark_blocked_accepted(text, run_id, date, tc_ids)`（仅改写 `## … BLOCKED …` 章节行的处置列，支持全部或指定 TC 子集，保留换行/其余内容）与 `unhandled_blocked_ids(text)`；`evaluate.rs` GF-7 改为复用该函数；新增 `blocked_roundtrip` 测试（写回 → 重解析未处置为空 / 子集只写指定行 / 补跑 ✅ 亦通过）。
- **T15 `platform/proc.rs`**：基于 `process-wrap`（Unix `ProcessGroup::leader()` / Windows `JobObject` + `KillOnDrop`）提供 `spawn_tree` / `terminate_tree`（Unix SIGTERM→宽限→SIGKILL 进程组，Windows 终止 Job）/ `wait_timeout` / `run_command` / `run_shell`；`cmd/chat.rs`、`pipeline/actor.rs` 的 Agent 与 shell 命令执行改用该模块（`ActiveChat.child` 类型改为 `TreeChild`）；测试覆盖输出/退出码、取消杀进程组 <2s、超时杀进程树及 Windows Job Object 超时（`#[cfg(windows)]`）。
