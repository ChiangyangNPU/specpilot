# 任务清单 —— SpecPilot（个人研发工作台）

> 产生于阶段 3（角色：架构师），套用 03-tasks-template.md；依据只有 docs/02-design.md（含附录 A）与 docs/01-srs.md，章节号引用 02-design.md。**执行者是 AI 代理**：工时为"人天等价"的相对规模，只用于复盘校准估算偏差，不是日历承诺。实际工时在任务完成勾选时回填。
>
> 完成判据的命令缩写：`ct <筛选>` = `cargo test --manifest-path src-tauri/Cargo.toml <筛选>`（`--test <名>` 指集成测试文件）；`vt <路径>` = `npx vitest run <路径>`；`qc` = `cargo fmt --check`、`cargo clippy --manifest-path src-tauri/Cargo.toml -- -D warnings`、`npx tsc --noEmit`、`npx eslint .` 四件套——**每个任务结束时 `qc` 退出码都必须为 0**，表中不再重复。完成判据标注 AC 编号，TC 编号在 04 冻结后回填。涉及公共模块的任务，单测须覆盖正常 / 边界 / 异常三类（表中以"三类"标明）。顺序即依赖顺序，先趟平风险（VA 验证与夹具录制先于完整适配器）。

## 任务清单

### M0 脚手架与基础设施

| # | 任务 | 目标（做什么） | 涉及模块 | 完成判据（怎么算做完） | 预估工时 | 实际工时 | 依赖 | 状态 |
|---|------|----------------|----------|------------------------|----------|----------|------|------|
| T1 | 工程初始化与依赖安装留痕 | 按 02-design §10 建骨架：Tauri 2（`src-tauri` 单 crate）+ React 19 + TypeScript + Vite；`tauri.conf.json`、`capabilities/default.json`（dialog 选目录、opener 仅 http/https）；依赖按 §1.2 / §1.3 安装，`Cargo.lock` 与 `package-lock.json` 入库；`src/lib/types.ts` 占位 | 工程骨架、`src-tauri/`、`src/`、`capabilities/` | `cargo build --manifest-path src-tauri/Cargo.toml` 退出码 0；`npm run build` 退出码 0；`npx tsc --noEmit` 退出码 0；`npm ls --depth=0` 与 `cargo tree --depth 1` 无缺失（依赖清单留痕，T44 回填到 dev-doc）；capabilities 中 opener scope 仅 `http://`、`https://`（NFR-1、NFR-3） | 0.5 天 | 0.3 天 | 无 | ☑ |
| T2 | 质量门槛与测试框架配置 | 配置 fmt、clippy（`-D warnings`）、eslint + typescript-eslint、tsc、vitest + jsdom + @testing-library；覆盖率工具（`cargo-llvm-cov`、`@vitest/coverage-v8`）；npm scripts（lint、typecheck、test、coverage） | 工具链、`package.json`、`eslint.config.js`、`vite.config.ts` | `qc` 退出码 0；`npx vitest run` 在含一个示例测试时退出码 0；`npx vitest run --coverage` 生成报告；`cargo llvm-cov --manifest-path src-tauri/Cargo.toml` 生成报告（NFR-5） | 0.5 天 | 0.6 天 | T1 | ☑ |
| T3 | CI 矩阵（macOS + Windows） | `.github/workflows/ci.yml`：两平台跑 fmt、clippy、test、lint、typecheck、vitest、`tauri build` 冒烟（不签名）；checkout 公开 skill 仓库并设置 `SPECPILOT_SKILL_DIR`；分平台 `cfg` 测试都在矩阵执行 | `.github/workflows/ci.yml` | 工作流 YAML 可解析（`node -e "require('js-yaml').load(require('fs').readFileSync('.github/workflows/ci.yml','utf8'))"`）；`act -l` 列出两平台 job；推送后矩阵全绿（推送需用户授权，推送前标"待推送验证"）（AC-2.4、AC-8.13、NFR-1、NFR-5） | 0.5 天 | 0.6 天 | T2 | ☑ |
| T4 | 错误模型与事件骨架 | `error.rs`：`AppError` + `ErrorCode` 全表（02-design 9.1 全部码，含校验码）；`events.rs`：事件名常量与 `emit` 封装（seq、run_id）；`src/lib/types.ts` 同步枚举 | `error.rs`、`events.rs`、`src/lib/types.ts` | `ct error::`（三类：SCREAMING_SNAKE 序列化；无 details 边界；未知码异常）；`ct events::`（事件名与 9.3 全表一致）；`npx tsc --noEmit`（NFR-7、NFR-8） | 0.25 天 | 0.3 天 | T1 | ☑ |
| T5 | platform 基础工具：路径、换行、shell | `platform/paths.rs`（`normalize` 去 `\\?\`、还原 UNC、盘符大写；`same_path`；`resolve_in_root`）、`eol.rs`（读取归一、写回保留）、`shell.rs`（平台默认 shell） | `platform/paths.rs`、`eol.rs`、`shell.rs` | `ct platform::paths`（三类：规范化；`..` 与符号链接边界；越界 → `PATH_OUTSIDE_PROJECT`）；`#[cfg(windows)]` 用例：UNC、`\\?\` 前缀、盘符大小写等价；`ct platform::eol`（CRLF / LF / mixed 往返）；`ct platform::shell`（NFR-1、NFR-3） | 0.5 天 | 0.3 天 | T4 | ☑ |
| T6 | EnvPolicy、沙箱能力矩阵与 CLI 发现 | `platform/env.rs`（白名单含代理与编码变量，按 agent 放行凭证前缀）、`platform/sandbox.rs`（静态矩阵 `capability`）、`platform/cli_find.rs`（设置路径 → which + PATHEXT → npm 全局 bin → 固定候选） | `platform/env.rs`、`sandbox.rs`、`cli_find.rs` | `ct platform::env`（三类：代理 / TMPDIR / LANG 透传；大小写不敏感边界；凭证变量不透传异常）；`ct platform::sandbox`（平台 × CLI 四格断言）；`ct platform::cli_find`（伪造可执行文件、PATHEXT 展开、npm 前缀 3s 超时）（AC-2.4、NFR-3） | 0.5 天 | 0.3 天 | T5 | ☑ |
| T7 | 脱敏层与日志 | `redact.rs`（`Redactor` 模式表：sk-ant-、ghp_、Bearer、API_KEY=、代理 userinfo、环境变量值）、`logging.rs`（tracing 初始化、`logs/app/specpilot.log` 按天轮转 7 天） | `redact.rs`、`logging.rs` | `ct redact`（三类：各模式命中；部分匹配不误伤边界；超长输入异常）；`ct logging`（日志落在 app 数据目录、轮转文件名）；脱敏先于 EnvPolicy 调试输出的单测（NFR-3） | 0.25 天 | 0.3 天 | T4 | ☑ |
| T8 | SQLite 存储层 | `store/`：DB 线程（mpsc 串行、`busy_timeout=5000`）、迁移 `v1.sql`（02-design 6.2 全部表与索引）、DAO、`quick_check` 损坏备份、迁移前备份、`recover_interrupted_runs` / `recover_messages` | `store/` | `ct store::`（三类：建表与 CRUD；迁移幂等边界；损坏文件 → 备份改名不清空、3 个写者并发各 1000 条 run_events 无 SQLITE_BUSY）；`ct --test store`（最近项目顺序、运行中状态重载、trace 列、`run_stages` 按 attempt 多行）（AC-1.2、AC-8.12、AC-11.3、NFR-4） | 0.5 天 | 0.5 天 | T4、T5 | ☑ |

### M1 VA 验证与夹具录制（先于完整适配器）

| # | 任务 | 目标（做什么） | 涉及模块 | 完成判据（怎么算做完） | 预估工时 | 实际工时 | 依赖 | 状态 |
|---|------|----------------|----------|------------------------|----------|----------|------|------|
| T9 | VA 验证与 CLI 事件夹具录制 | 用本机真实 `claude` / `codex` 录制夹具到 `src-tauri/tests/fixtures/{claude,codex}/*.jsonl`（新会话、多步回合、续聊、工具调用、取消、非零退出 / 未登录）；逐条证实或证伪 VA-1、VA-2、VA-3、VA-4、VA-5、VA-11；VA-15 产出 Windows 实机验证脚本 `scripts/va15-sandbox-check.ps1` 与记录模板交用户执行；结论回写 02-design 11.2，证伪项按设计兜底调整并登记 11.1 | `tests/fixtures/`、`scripts/` | 夹具入库且 `ct fixtures::jsonl_valid` 通过（每行可 `serde_json` 解析、含预期 `type` / `msg.type` 集合）；`ct fixtures::manifest`（夹具清单与 4.3.3 / 4.3.4 映射表逐行对应）；02-design 11.2 每个 VA 有"证实 / 证伪 / 待实机"结论（NFR-6） | 1 天 | 0.8 天 | T1 | ☑ |

### M2 门禁（Rust 原生，对齐 specpilot.py）

| # | 任务 | 目标（做什么） | 涉及模块 | 完成判据（怎么算做完） | 预估工时 | 实际工时 | 依赖 | 状态 |
|---|------|----------------|----------|------------------------|----------|----------|------|------|
| T10 | 门禁 Markdown 解析工具 | `gate/markdown.rs`：`read_doc`、`extract_section(text, keyword, level)`、`table_rows`、`requirement_ids`、`acceptance_ids`、`task_ids`、`self_check_unchecked`、`has_unchecked_task`、CRLF 归一 | `gate/markdown.rs` | `ct gate::markdown`（三类：正常取节取表；`level=Some(3)` 只取三级子节、空文档、缺节返回空边界；缺文件 → `MISSING_FILE` 异常）（AC-8.13） | 0.25 天 | 0.2 天 | T4 | ☑ |
| T11 | 门禁评估器与四道内置 GateSpec | `gate/spec.rs`（GateSpec、`Problem{code, params}`、GateContext）、`coverage.rs`（G3-4～G3-9）、`evaluate.rs`（G1、G2、G3、GF 全部规则）；自编夹具 `tests/fixtures/docs/{ok, gate1_fail, gate1_assumptions_empty, gate2_missing_row, gate3_missing_row, gate3_blocked, final_conclusion_negative, final_blocked_accepted, …}`；todo-cli 对齐用例经 `SPECPILOT_SKILL_DIR` 读取（不在仓库复制 skill） | `gate/spec.rs`、`coverage.rs`、`evaluate.rs`、`tests/fixtures/docs/` | `ct --test gates`（每条规则正例 + 反例，含四缺陷反例与"7.1 有行、7.2 为空"）；`SPECPILOT_SKILL_DIR=../spec-pilot-skill-local ct --test gates alignment_todo_cli` 四道门禁 `passed=true` 且 `problems` 空（未设变量时跳过并注明）；`ct --test gates alignment_assumptions`（真实 SRS 清空 7.2 → `EMPTY_SECTION`）（AC-8.13、AC-8.3、AC-8.2、AC-8.6、AC-8.5） | 0.5 天 | 0.4 天 | T10 | ☑ |
| T12 | 06 报告解析与 BLOCKED 回写 | `gate/report.rs`：`TestReport` 解析（执行概要、结果表 ✅/❌/🚫、阻塞清单、缺陷列表、趋势、NFR）、缺陷表合成、`DOC_BLOCKED_ACCEPTED` 常量、`mark_blocked_accepted`、GF-7 处置识别 | `gate/report.rs` | `ct gate::report`（三类：全节解析；占位行"（无）"、概要数字与表格不一致、结果列无法识别边界；缺节异常）；`ct gate::report::blocked_roundtrip`（写回后重解析 → GF-7 通过；补跑结果 ✅ 也通过）（AC-8.8、AC-8.10、AC-8.13） | 0.5 天 | 0.4 天 | T10 | ☑ |

### M3 Agent 适配层

| # | 任务 | 目标（做什么） | 涉及模块 | 完成判据（怎么算做完） | 预估工时 | 实际工时 | 依赖 | 状态 |
|---|------|----------------|----------|------------------------|----------|----------|------|------|
| T13 | Agent 事件解析器 | `agent/event.rs`（`AgentEvent` 含 `Stopped`、`ToolKind`、`TextKind`）、`agent/claude.rs::parse_line`、`agent/codex.rs::parse_line`（两套事件命名）、delta 拼接与去重状态 | `agent/event.rs`、`claude.rs`、`codex.rs` | `ct --test agent_parse`（用 T9 夹具：新会话、多步回合、续聊只回放新回合、工具调用、`Exit code` 文本；损坏行、未知 `type`、缺字段 → `Unknown` 异常；气泡文本 = delta 拼接边界）（AC-3.2、AC-3.3、AC-3.6、NFR-6） | 0.5 天 | 0.4 天 | T9 | ☑ |
| T14 | 参数生成、登录判定与 Agent 探测 | `spawn_args` / `resume_args`（平台 × CLI × 两档权限；`--settings` 走 `<app_data>/agents/<id>/settings.json`；codex `-o` 日志文件）、`AUTH_ERROR_PATTERNS`、`map_exit` 优先级表、`agent/login.rs`（claude JSON `loggedIn`；codex 文本解析）、`AgentService::detect_all`（并行、共享 5s deadline） | `agent/claude.rs`、`codex.rs`、`login.rs`、`mod.rs` | `ct agent::args`（平台分表断言 argv；model 为空不带 `--model` 边界）；`ct agent::map_exit`（优先级表逐行，"已有 Error 只升级码"）；`ct agent::login`（claude JSON；codex "Not logged in" 退出码 0）；`ct agent::detect`（伪造可执行文件；慢 CLI 夹具 `sleep 10` 下 5s 内返回 `login=unknown`）（AC-2.1、AC-2.2、AC-2.3、AC-3.5） | 0.5 天 | 0.3 天 | T6、T13 | ☑ |
| T15 | 进程管理与 AgentService | `platform/proc.rs`（process-wrap 进程组 / Job Object、`spawn_tree`、取消 SIGTERM→SIGKILL、超时、`wait`）、`platform/windows.rs`（Job Object 辅助）、`agent/spawn.rs`（`AgentSession`、`process_run_id`、stdin prompt、stdout 逐行交 `parse_line`、stderr 经 Redactor 入日志、`Stopped` 与终止事件、`cancel`） | `platform/proc.rs`、`windows.rs`、`agent/spawn.rs` | `ct platform::proc`（unix：`sh -c "sleep 30 & sleep 30"` 取消后 2s 内 `pgrep` 为空；windows cfg：`tasklist` 加 Job 句柄）；`ct agent::spawn`（假 CLI 脚本：正常完成、取消 → `Stopped`、非零退出 → `Error`、超时、日志已脱敏）；`ct agent::spawn::stdin_prompt`（prompt 经 stdin 不进 argv）（AC-3.4、AC-3.6、AC-6.3、NFR-4） | 完成回填 | 0.5 天 | T5、T7、T13 | ☑ |

### M4 工作区与命令运行器

| # | 任务 | 目标（做什么） | 涉及模块 | 完成判据（怎么算做完） | 预估工时 | 实际工时 | 依赖 | 状态 |
|---|------|----------------|----------|------------------------|----------|----------|------|------|
| T16 | 文件树索引 | `workspace/tree.rs`：`ignore::WalkBuilder`（git_ignore、parents、require_git(false)）、默认只隐藏 `.git` 与 `node_modules`、`show_hidden` 开关、`FileEntryDto` 排序、缓存键与失效 | `workspace/tree.rs` | `ct workspace::tree`（三类：.gitignore 夹具过滤；嵌套 .gitignore、非 git 目录、隐藏开关边界；根目录不存在异常）；`ct workspace::tree::bench_10k --ignored` 1 万文件遍历 ≤ 1.2s（生成临时目录）（AC-4.1、NFR-2） | 0.25 天 | 0.2 天 | T5 | ☑ |
| T17 | 文件读写与边界 | `workspace/fs_ops.rs`：`read_file`（2MB、NUL / 非法 UTF-8、EOL 归一、language）、`write_file`（`expectedMtime` 冲突、EOL 保留 / 平台默认、`FILE_FROZEN`） | `workspace/fs_ops.rs` | `ct workspace::fs_ops`（三类：正常读写；恰好 2MB、CRLF / LF / mixed 边界；二进制、超限、mtime 不一致、冻结路径、越界异常）（AC-4.4、AC-4.5、AC-4.6） | 0.25 天 | 0.2 天 | T5 | ☑ |
| T18 | 文件监听 | `workspace/watch.rs`：`notify` 递归监听、`ignore` 匹配器过滤、200ms 合并、`workspace://changed{changes[{path, kind}]}`、节流重遍通知 | `workspace/watch.rs` | `ct workspace::watch`（三类：创建 / 修改 / 删除合并；.gitignore 命中路径不发、事件风暴合并边界；目录被删后不 panic 异常）；`ct workspace::watch::debounce_10k --ignored`（VA-9：1 万文件目录事件量）（AC-4.5、AC-4.7） | 0.5 天 | 0.2 天 | T16 | ☑ |
| T19 | 命令运行器与项目命令探测 | `commands/runner.rs`（`spawn_tree`、stdout / stderr 双读、50ms 或 16KB 合并 `command://output`、`command://finished`、超时、`cancel`、日志经 Redactor 到 `logs/<logKey>/cmd-<id>.log`、空命令 → `COMMAND_NOT_CONFIGURED`）、`commands/detect.rs`（package.json / Cargo.toml / pyproject / go.mod / Makefile） | `commands/runner.rs`、`detect.rs` | `ct commands::runner`（三类：退出码 0 与非 0；空命令 skipped、超长输出截断边界；超时杀树、取消异常）；`ct commands::detect`（各生态夹具目录；全空合法）（AC-8.7、AC-11.1、AC-10.3） | 0.5 天 | 0.4 天 | T7、T15 | ☑ |

### M5 git 与终端

| # | 任务 | 目标（做什么） | 涉及模块 | 完成判据（怎么算做完） | 预估工时 | 实际工时 | 依赖 | 状态 |
|---|------|----------------|----------|------------------------|----------|----------|------|------|
| T20 | git 封装 | `gitx/mod.rs`（EnvPolicy 环境、`GIT_TERMINAL_PROMPT=0`、30s 超时）、`status.rs`（`--porcelain=v1 -z` → `GitChange`）、`diff.rs`（`git diff HEAD`、未跟踪全文）、`commit.rs`（`git add -A` + commit、`git restore --source=HEAD --staged --worktree`、`git init`、`is_repo`） | `gitx/mod.rs`、`status.rs`、`diff.rs`、`commit.rs` | `ct --test gitx`（临时仓库：五种状态解析；已暂存文件 diff 非空且放弃后暂存区还原；非 git → `GIT_NOT_REPO`；`git init` 后 `is_repo=true`；git 不在 PATH → `GIT_FAILED` 异常）（AC-5.1、AC-5.2、AC-5.3、AC-5.4） | 0.5 天 | 0.4 天 | T6 | ☑ |
| T21 | worktree、合并与 tag | `gitx/worktree.rs`（`worktree add -b workbench/<runId>` 到 app 数据目录、locate、remove、`commit_snapshot` 遵守 .gitignore）、合并（`rev-list` 判 `GIT_NOTHING_TO_MERGE`、`--ff-only`、冲突试探 + abort 列出文件）、`tag.rs`（`outputs_committed` 求值、tag 名含运行 id、无 `-f`） | `gitx/worktree.rs`、`tag.rs` | `ct --test worktree`（创建后主工作区 `git status` 干净；快照提交后 `rev-list` 计数 ≥ 1；无新提交分支 → `GIT_NOTHING_TO_MERGE`；构造冲突 → 列出文件且已 abort）；`ct gitx::tag`（产物已提交才打 tag，名为 `srs-baseline-<日期>-<runId短>`，同名不覆盖；非 git 并行 → `GIT_NOT_REPO`）（AC-5.5、AC-10.2、AC-10.4、AC-8.4、AC-8.11） | 0.5 天 | 0.4 天 | T20 | ☑ |
| T22 | 终端 pty | `terminal/session.rs`（portable-pty、`$SHELL -l` / `pwsh`、cwd 规则含 worktree、`terminal_write` / `resize` / `close`、UTF-8 流式解码、50ms 合并 `terminal://output`、清理：进程组 SIGHUP/SIGKILL 或 Job Object） | `terminal/session.rs` | `ct --test terminal`（`pwd` 输出等于 cwd；resize 后 `stty size` 变化；中文与颜色码字节透传；清理后 unix `pgrep` / windows `tasklist` 无残留；shell 不存在 → `PTY_SPAWN_FAILED` 异常）（AC-6.1、AC-6.2、AC-6.3） | 0.5 天 | 0.4 天 | T15 | ☑ |

### M6 Skill 源管理

| # | 任务 | 目标（做什么） | 涉及模块 | 完成判据（怎么算做完） | 预估工时 | 实际工时 | 依赖 | 状态 |
|---|------|----------------|----------|------------------------|----------|----------|------|------|
| T23 | Skill 源管理 | `skill/mod.rs`、`remote.rs`（两级超时：TCP 探测 5s、lowSpeed 15s、总 20s；镜像顺序兜底；克隆到临时目录 + 原子替换；与 `pin_for_run` 共用互斥锁；启动清理 `.tmp-*`；`check_update` 用 ls-remote）、`local.rs`（只校验 `SKILL.md`）、`snapshot.rs`（`pin_for_run` 快照、内容哈希） | `skill/` | `ct --test skill`（本地 bare 仓库夹具：拉取记录 commit 与日期；首个 URL 错误 → 5s 内切换并成功；追加提交 → `update_available`；离线读快照；本地目录缺 `SKILL.md` → `SKILL_INVALID_DIR`；不可路由地址触发探测超时（VA-12）；两镜像全失败 → `SKILL_PULL_FAILED` 含各镜像错误码）（AC-7.1、AC-7.2、AC-7.3、AC-7.4、AC-7.5、AC-7.6） | 0.5 天 | 0.4 天 | T6、T8、T20 | ☑ |

### M7 流水线引擎与内置定义

| # | 任务 | 目标（做什么） | 涉及模块 | 完成判据（怎么算做完） | 预估工时 | 实际工时 | 依赖 | 状态 |
|---|------|----------------|----------|------------------------|----------|----------|------|------|
| T24 | 流水线定义、校验与 preflight | `pipeline/definition.rs`（手写 Deserialize，kind 专属字段平铺）、`validate.rs`（02-design 4.6.2 全部规则：id、引用、`entry=on_fail`、同 isolation 的 reuse、变量集合、模板路径边界、至少一个 agent 阶段）、`preflight.rs`（`{{skill:…}}` 在快照中存在，缺失 → `SKILL_FILES_MISSING`） | `pipeline/definition.rs`、`validate.rs`、`preflight.rs` | `ct pipeline::definition`（解析 4.6.1 示例；坏 TOML 带行列异常）；`ct pipeline::validate`（每个错误码正例 + 反例：`INVALID_ON_FAIL_TARGET`、`UNREACHABLE_STAGE`、`PATH_OUTSIDE_PROJECT`、`PATH_OUTSIDE_SKILL`、`UNKNOWN_VAR` 等）；`ct pipeline::preflight`（缺模板 → 列明缺失文件与版本）（AC-9.2、AC-9.5、AC-7.5、NFR-3） | 0.5 天 | 0.3 天 | T4、T23 | ☑ |
| T25 | 模板渲染、提示词组装与输入清单 | `pipeline/template.rs`（变量集合：skill、input 含 glob 与可选、project.name、project.commands.*、requirement、run.id / id.short / date / summary / case_ids）、`prompt.rs`（`PromptPlan`、`InputManifest` 含 sha256 与 attempt、context_dir 拷入 / 拷回、重入刷新 inputs 保留 outputs、`@3:` 摘要源解析） | `pipeline/template.rs`、`prompt.rs` | `ct pipeline::template`（三类：变量渲染；glob 与可选缺失边界；越界反例异常）；`ct pipeline::prompt`（清单记录 origin / sha256；context_dir 重入后 outputs 仍在；`@3:` 命中三级标题、`#` 任意级别）（AC-9.4、AC-8.5、AC-8.6、AC-8.14） | 0.5 天 | 0.4 天 | T17、T24 | ☑ |
| T26 | 状态块解析与引擎纯函数 | `pipeline/status_block.rs`（`<<<SPECPILOT_STATUS` 解析：DONE / NEED_INPUT / BLOCKED / TASK_DONE、QUESTIONS、TASK、FINDINGS；来源 result / `-o` / delta 回退；评审 F-n 表）、`engine.rs`（`transition` 纯函数：线性 + 回边、`entry=on_fail` 略过、on_fail 轮次 pause / trip、逐任务验证、澄清轮次、无状态块 → NeedsAttention、attention kinds、checkpoint 去向含 rerun_blocked、Skipped 码、`session_recreated`） | `pipeline/status_block.rs`、`engine.rs` | `ct pipeline::status_block`（三类：四种 STATUS；无块回退边界；畸形块异常）；`ct --test engine`（表驱动：逐任务推进与非 0 回传 ≤ 2 次；5 轮熔断 → reset；门禁 2 次 → NeedsAttention；无状态块不计轮次；命令成功不清零；checkpoint 五种去向；`entry=on_fail` 正常路径略过）（AC-8.1、AC-8.2、AC-8.3、AC-8.7、AC-8.8、AC-8.9、AC-8.10、AC-8.5、AC-9.3） | 0.5 天 | 0.4 天 | T11、T12、T24 | ☑ |
| T27 | RunActor 与持久化接线 | `pipeline/actor.rs`：执行 Effects（经 DB 线程落库后再发事件）、接线 `AgentService` / `CommandRunner` / `GateRunner` / `commit_snapshot` / `mark_blocked_accepted`；取消（`StopAgent` + `StopCommand`）；`resume_run` 与断点核对；`resolve_attention` / `resolve_checkpoint` / `answer_clarification` / `reset_breaker` 入口；不写 `.pipeline-state.json` | `pipeline/actor.rs` | `ct --test actor`（假 AgentService / CommandRunner / GateRunner：agent + command + checkpoint 最小流水线端到端落库与事件顺序；5 轮全败 → Tripped → reset 续跑；中断后重载 → Interrupted → resume 不重跑已完成阶段；取消命令阶段运行 → 进程被 cancel；cp1 revise 沿用会话 id；BLOCKED 接受写回后 gate final 通过；运行目录无 `.pipeline-state.json`）（AC-8.3、AC-8.4、AC-8.9、AC-8.10、AC-8.12、AC-10.3、AC-7.6） | 0.5 天 | 0.4 天 | T19、T21、T26 | ☑ |
| T28 | 内置 SpecPilot 定义 | `src-tauri/pipelines/specpilot.toml`（02-design 4.6.3 的 19 个阶段：entry、session、isolation、per_task、on_fail、when、gates、summary、reject_targets）与 `pipeline/builtin.rs`（`include_str!`、解析、校验、`duplicate` 复制为新定义） | `pipelines/specpilot.toml`、`pipeline/builtin.rs` | `ct pipeline::builtin`（阶段数 19 且顺序等于 4.6.3；`entry=on_fail` 仅 fix；所有 on_fail / reject_targets / review.target 引用存在；校验零错误；`ui_group` 集合等于 SRS 4.2 的 11 个节点；duplicate 产生可保存的新 TOML）（AC-8.1、AC-9.1） | 0.25 天 | 0.2 天 | T24、T26 | ☑ |

### M8 调度器与后端接口

| # | 任务 | 目标（做什么） | 涉及模块 | 完成判据（怎么算做完） | 预估工时 | 实际工时 | 依赖 | 状态 |
|---|------|----------------|----------|------------------------|----------|----------|------|------|
| T29 | 调度器 | `scheduler/mod.rs`：`Semaphore(max_parallel)`、运行注册表、许可在 Running 期间持有、到检查点 / 待介入 / 熔断时释放、继续时重取、取消传播（含排队中运行） | `scheduler/` | `ct --test scheduler`（上限 2 时第 3 个 Queued；释放许可后按序启动；取消排队中运行 → Cancelled 且无进程；取消一个不影响其他；事件带各自 run_id）（AC-10.1、AC-10.3） | 0.25 天 | 0.3 天 | T26 | ☑ |
| T30 | 后端 commands：项目 / Agent / 设置 / Skill / 流水线 | `cmd/projects.rs`（list / open / remove / check_git_repo / detect_project_commands / set_project_commands）、`agents.rs`（list / refresh / set_agent_settings）、`settings.rs`（get / update）、`skill.rs`（status / pull / check_update / set_source）、`pipelines.rs`（list / get / save / set_enabled / duplicate / validate / format / parse / preview_template）；DTO 与 9.2.1 一致 | `cmd/projects.rs`、`agents.rs`、`settings.rs`、`skill.rs`、`pipelines.rs` | `ct --test cmd_projects`（打开后 last_opened_at 更新；目录不存在 → `exists=false`；全空命令合法）；`ct --test cmd_agents`（set 后重开读取一致）；`ct --test cmd_pipelines`（list 只返回 enabled 且 valid；坏 TOML → `PIPELINE_INVALID` 带行列；写内置 → `PIPELINE_READ_ONLY`）；`ct --test cmd_settings`（AC-1.1、AC-1.4、AC-2.3、AC-9.1、AC-9.2、AC-9.5、AC-12.1、AC-12.3） | 0.5 天 | 0.4 天 | T8、T14、T23、T24 | ☑ |
| T31 | 后端 commands：对话 / 运行 / 工作区 / Git / 终端，与事件全表 | `cmd/chat.rs`（create / list_messages / send_message / stop / delete）、`runs.rs`（start_run 含 preflight 与 worktree、list / get 含 TraceInfo、cancel / resume / rollback、answer_clarification、resolve_checkpoint、resolve_attention、reset_breaker、list_command_runs、read_command_output、read_agent_log、list_gate_results、cleanup_worktree）、`workspace.rs`、`git.rs`、`terminal.rs`；`events.rs` 事件全表（02-design 9.3） | `cmd/chat.rs`、`runs.rs`、`workspace.rs`、`git.rs`、`terminal.rs`、`events.rs` | `ct --test cmd_chat`（send 立即返回 messageId 并发 `agent://event`；stop 后 `Stopped`；delete 级联）；`ct --test cmd_runs`（start → Queued 事件；非法状态操作 → `RUN_STATE_INVALID`；get_run 的 TraceInfo 含 Skill commit、Agent、各阶段 attempts 与输入清单）；`ct --test cmd_workspace_git_terminal`（越界 → `PATH_OUTSIDE_PROJECT`；非 git → `GIT_NOT_REPO`；`terminal_open` 返回 key）；`ct events::names`（与 9.3 全表一致）（AC-3.5、AC-3.7、AC-8.14、AC-11.3、AC-1.3、AC-4.4、AC-5.1、AC-6.1） | 0.5 天 | 0.4 天 | T15、T17、T18、T20、T21、T22、T27、T29 | ☑ |
| T32 | app_state 装配与启动恢复 | `app_state.rs`：服务装配、DB 线程启动、SkillManager 互斥、启动时 `recover_interrupted_runs` 与 `recover_messages`、退出钩子取消所有 Agent 与命令进程、RunActor 监视任务（panic → Failed INTERNAL_ERROR）、`scheduler` 以闭包注入 RunActor 工厂 | `app_state.rs` | `ct --test app_state`（写入 Running 运行与 streaming 消息后重载 → Interrupted 与 `error{INTERRUPTED}`；WaitingCheckpoint 原样保留；退出钩子后无残留进程；监视任务把 panic 的运行置 Failed）（AC-8.12、AC-3.6、NFR-4） | 0.25 天 | 0.2 天 | T30、T31 | ☑ |

### M9 前端

| # | 任务 | 目标（做什么） | 涉及模块 | 完成判据（怎么算做完） | 预估工时 | 实际工时 | 依赖 | 状态 |
|---|------|----------------|----------|------------------------|----------|----------|------|------|
| T33 | i18n 框架、三态组件、快捷键与扫描脚本 | `src/i18n/{index.ts, zh-CN.ts, en-US.ts}`（`t(key, params)` 类型安全；错误码、问题码、跳过码、attention 文案全量键）、`src/lib/hotkeys.ts`（SRS 3.2 快捷键表）、`AsyncState<T>` 与 `AsyncBadge` / `ErrorCard` / `EmptyState` / `ConfirmDialog` / `Toast` / `LogViewer`、`scripts/check-i18n.mjs`（JSX 文本节点 CJK 扫描 + 后端码表键完整性） | `src/i18n/`、`src/lib/hotkeys.ts`、`src/components/ui/`、`scripts/check-i18n.mjs` | `vt src/i18n`（`ErrorCode`、`Problem.code`、`SkipCode`、`AttentionKind` 每个取值有键；`en-US` 键集合等于 `zh-CN`）；`node scripts/check-i18n.mjs` 退出码 0，且对故意植入中文 JSX 的夹具报错（用 `--fixture` 开关验证）；`vt src/components/ui`（三态渲染、确认框、快捷键注册表）（NFR-7、NFR-8） | 0.5 天 | 0.3 天 | T2、T4 | ☑ |
| T34 | app shell 与 IPC / 事件 / store 骨架 | `lib/ipc.ts`（`invoke` 封装、`unwrap` → `AppError`）、`lib/events.ts`（`subscribe`）、`lib/stream.ts`（`createBatcher(33ms)`、seq 去重）、`src/lib/types.ts`（9.2.1 DTO 全量）、zustand 八切片骨架、`App` 布局（TopBar / LeftNav / Center / CodeArea / BottomPanel / InputBar）、主题 `tokens.css` + `data-theme`、设置页覆盖层路由（`UiStore.view`） | `src/lib/`、`src/stores/`、`src/App.tsx`、`src/styles/`、`src/components/layout/` | `vt src/lib/stream`（假定时器：33ms 内合并、seq 去重、64 条阈值）；`vt src/lib/ipc`（reject → `AppError` 不崩溃）；`vt src/stores`（八切片 AsyncState 字段类型断言）；`vt src/App`（布局渲染、`Ctrl+,` 打开设置、主题切换改变 `data-theme`）（AC-3.1、AC-12.2、NFR-2） | 0.5 天 | 0.3 天 | T30、T31、T33 | ☑ |
| T35 | 欢迎页、项目切换与 Agent 设置 UI | WelcomeView（最近项目、打开目录、目录不存在标灰与移除、Agent 检测状态、Skill 源状态与"拉取"）、顶栏项目选择器（切换后代码区根与终端 cwd 跟随）、设置页 Agent 栏（模型 / 权限 / 路径，沙箱不可用横幅）、`ProjectStore` / `AgentStore` / `SkillStore` | `src/views/WelcomeView.tsx`、`src/components/layout/TopBar.tsx`、`src/views/settings/AgentsPage.tsx`、stores | `vt src/views/WelcomeView`（空态文案；失效目录标灰 + 移除；未检测到 / 未登录 / 版本号渲染）；`vt src/stores/project-store`（切换项目重建索引；其他项目运行状态不变）；`vt src/views/settings/AgentsPage`（沙箱 unavailable 显示横幅；模型留空不带 `--model`）（AC-1.1、AC-1.2、AC-1.3、AC-1.4、AC-2.1、AC-2.2、AC-7.1） | 0.5 天 | 0.4 天 | T34 | ☑ |
| T36 | 对话视图 | ChatView：输入框（`@` 补全复用文件索引、`Ctrl+Enter`）、乐观入列与 pending 气泡、流式增量、`ToolCard`（类型 / 目标 / 状态 / 退出码 / 展开原始输出）、`MarkdownView`（remark-gfm + rehype-highlight、无 rehype-raw、链接仅 http/https 经 opener）、`ErrorCard` 附登录命令与 `LogViewer`（`read_agent_log`）、停止（`Ctrl+.` → `Stopped`）、删除会话确认 | `src/views/ChatView.tsx`、`src/components/chat/`、`src/stores/chat-store.ts` | `vt src/components/chat/ToolCard`（事件 → 卡片映射含 `Stopped` 与 `Unknown` 原文卡）；`vt src/components/chat/MarkdownView`（表格、代码高亮、原始 HTML 被禁用、`file:` 链接被拒）；`vt src/stores/chat-store`（300ms 内入列与占位气泡；delta 合并；续聊携带 `cliSessionId`）；`vt src/views/ChatView`（`@` 补全插入路径；停止后"已停止"且内容保留；删除需二次确认）（AC-3.1、AC-3.2、AC-3.3、AC-3.4、AC-3.5、AC-3.6、AC-3.7、AC-3.8） | 0.5 天 | 0.4 天 | T34 | ☑ |
| T37 | 启动弹层、阶段条与 Agent 实况 | LaunchDialog（需求、流水线与 Agent 选择、Skill 未就绪禁用并提示、同项目 worktree 提示、非 git 并行提示"初始化 Git"、沙箱确认）、StageBar（按 `ui_group` 聚合为 SRS 4.2 的 11 个节点、👤、✓ / ✗、"第 n/5 轮"、`entry=on_fail` 灰显）、AgentLive（运行级 `agent://event` 渲染）、`RunStore` | `src/components/pipeline/LaunchDialog.tsx`、`StageBar.tsx`、`AgentLive.tsx`、`src/stores/run-store.ts` | `vt src/components/pipeline/LaunchDialog`（Skill 未就绪 → 开始禁用；非 git + worktree → 初始化入口；沙箱横幅需确认）；`vt src/components/pipeline/StageBar`（19 阶段映射 11 节点、轮次显示）；`vt src/stores/run-store`（`run://updated` 更新状态与 attention；`agent://event` 按 sessionKey 路由）（AC-8.1、AC-8.8、AC-7.1、AC-10.4） | 0.5 天 | 0.4 天 | T28、T34 | ☑ |
| T38 | 检查点、澄清、待介入、熔断与追溯面板 | CheckpointPanel（摘要块与 missing 态、全文入口、confirm / revise / accept / new_requirement / new_defect / rerun_blocked / accept_blocked 及 enabled 规则）、ClarifyCard（"第 n/2 轮"、回答）、AttentionPanel（按 `attention.kind` 渲染按钮，含"这是澄清问题 / 这是完成"）、BreakerPanel（`BreakerPayload` 趋势、未通过、根因、新指引）、TracePanel（追溯信息可复制） | `src/components/pipeline/CheckpointPanel.tsx`、`ClarifyCard.tsx`、`AttentionPanel.tsx`、`BreakerPanel.tsx`、`TracePanel.tsx` | `vt src/components/pipeline/CheckpointPanel`（四块摘要；BLOCKED 未处置时"验收通过"禁用、接受后启用；意见为空提交禁用；revise 回到需求分析）；`vt src/components/pipeline/ClarifyCard`（轮次显示与回答）；`vt src/components/pipeline/AttentionPanel`（no_status_block 两按钮）；`vt src/components/pipeline/BreakerPanel`（趋势表、未通过用例；提交新指引后轮次归零）；`vt src/components/pipeline/TracePanel`（显示各阶段输入清单）（AC-8.2、AC-8.4、AC-8.9、AC-8.10、AC-8.11、AC-8.14） | 0.5 天 | 0.4 天 | T37 | ☑ |
| T39 | 代码区：文件树、编辑器、快速打开与外部变更 | FileTree（虚拟化、隐藏开关）、EditorTabs（预览斜体 → 固定、dirty 圆点、关闭三选、冻结产物只读锁）、CodeMirror 集成（语言包按扩展名、主题随 CSS 变量、`Mod-s` / `Mod-w`、冲突横幅）、Markdown 预览、快速打开（`fuzzy.ts`、`Ctrl+K`）、`workspace://changed` 处理、`WorkspaceStore` | `src/components/code/`、`src/lib/fuzzy.ts`、`src/stores/workspace-store.ts` | `vt src/lib/fuzzy`（≥2 字符、文件名权重）；`vt src/components/code/FileTree`（.gitignore 命中不显示、隐藏开关）；`vt src/components/code/EditorTabs`（预览 / 固定 / 关闭确认 / 冻结只读）；`vt src/stores/workspace-store`（`workspace://changed` → 增量插入、未修改 Tab 重载、有修改显示横幅、2MB / 二进制 → 无法预览）（AC-4.1、AC-4.2、AC-4.3、AC-4.4、AC-4.5、AC-4.6、AC-4.7、AC-4.8） | 0.5 天 | 0.5 天 | T34、T36 | ☑ |
| T40 | 底部面板：运行、门禁与终端 Tab | RunTab（`CommandRunDto` 列表、`command://output` 流、退出码与耗时、跳过码文案）、GateTab（`GateResultDto` 问题码渲染、通过 / 失败、一键复制、跳过记录）、TerminalTab（xterm + `@xterm/addon-fit`、`terminal://output` 写入、键盘写入、resize 同步、`Ctrl+反引号` 显示隐藏、启动失败提示） | `src/components/bottom/RunTab.tsx`、`GateTab.tsx`、`src/components/terminal/TerminalView.tsx` | `vt src/components/bottom/RunTab`（输出流追加与 `command://finished`；`COMMAND_NOT_CONFIGURED` 显示"未执行命令"）；`vt src/components/bottom/GateTab`（问题按码渲染、复制到剪贴板）；`vt src/components/terminal/TerminalView`（输出写入 xterm、resize 调用、`PTY_SPAWN_FAILED` 提示、颜色码与中文渲染不抛错）（AC-11.1、AC-11.2、AC-6.2） | 0.5 天 | 0.4 天 | T22、T34 | ☑ |
| T41 | Git 面板 | GitTab：改动列表（状态色标、Tab 徽标计数）、DiffView（增删着色、未跟踪全文为新增）、"打开文件"、"放弃更改"（确认框，未跟踪删除单独列出）、"提交"（输入信息 → 确认 → 短哈希）、非 git 空态 + "初始化 Git"、分支区（`workbench/*` 与运行状态、"合并到主分支"确认、冲突文件列表、`GIT_NOTHING_TO_MERGE` 提示）、`GitStore` | `src/components/git/GitTab.tsx`、`DiffView.tsx`、`src/stores/git-store.ts` | `vt src/components/git/GitTab`（状态列表与徽标；点击显示 diff；提交后显示短哈希并触发 `git://changed`；放弃需确认；非 git 显示初始化入口）；`vt src/components/git/DiffView`（增删行着色）；`vt src/stores/git-store`（merged / conflict 渲染冲突文件且不自动解决）（AC-5.1、AC-5.2、AC-5.3、AC-5.4、AC-5.5） | 0.5 天 | 0.3 天 | T34 | ☑ |
| T42 | 设置页其余分页与流水线编辑器 | 设置页 Skill 源（镜像顺序、拉取 / 检查更新、本地目录与拒绝启用提示）、通用（并行上限、语言项"中文（简体）/ English（即将支持）"）、外观（主题三态即时生效、编辑器字号 10～20）；流水线分页：列表（启停、内置只读、"复制为新定义"）、编辑器表单 / 源码双模式（`format_pipeline` / `parse_pipeline` 同步）、校验错误定位到字段并中文说明、模板预览；修改即保存 | `src/views/settings/SkillPage.tsx`、`GeneralPage.tsx`、`AppearancePage.tsx`、`PipelinesPage.tsx`、`src/components/pipeline/PipelineEditor.tsx`、`src/stores/settings-store.ts` | `vt src/stores/settings-store`（修改即 `update_settings`；镜像顺序与并行上限持久化）；`vt src/views/settings/AppearancePage`（主题切换改变 `data-theme`；字号边界 10 与 20）；`vt src/components/pipeline/PipelineEditor`（表单与源码切换同步；坏 TOML 留在源码模式并定位行；校验错误码渲染；预览显示渲染结果）（AC-9.1、AC-9.2、AC-9.4、AC-9.5、AC-12.1、AC-12.2、AC-12.3） | 0.5 天 | 0.4 天 | T35 | ☑ |

### M10 打包与文档

| # | 任务 | 目标（做什么） | 涉及模块 | 完成判据（怎么算做完） | 预估工时 | 实际工时 | 依赖 | 状态 |
|---|------|----------------|----------|------------------------|----------|----------|------|------|
| T43 | 打包与性能冒烟 | `tauri build`（macOS .app / .dmg；Windows 安装包由 CI 冒烟与实机构建）、未签名安装说明；`scripts/perf-smoke.mjs`：冷启动到可交互 ≤ 3s 打点、1 万文件临时目录文件树 ≤ 2s、流式端到端 ≤ 300ms 打点 | 打包配置、`scripts/perf-smoke.mjs` | `npm run tauri build` 退出码 0 且产物存在；`node scripts/perf-smoke.mjs` 输出三项预算均达标（macOS 实测；Windows 数值由实机回填）（NFR-1、NFR-2） | 0.5 天 | 完成时回填 | T32、T38、T39、T40、T41、T42 | ☐ |
| T44 | README、开发文档与 lessons | `README.md`（从零新建项目：构建、运行、测试、平台说明、未签名安装提示、Agent CLI 安装与登录指引链接）、`docs/05-dev-doc.md`（架构摘要、目录、依赖清单、命令、日志位置、数据目录布局）、`docs/lessons.md`（估算偏差与 VA 结论占位） | `README.md`、`docs/05-dev-doc.md`、`docs/lessons.md` | 三个文件存在；`grep -q "cargo test" README.md` 且 `grep -q "npm run" README.md`；`grep -q "依赖清单" docs/05-dev-doc.md`（含 T1 的 `npm ls` / `cargo tree` 输出）；`grep -q "VA-" docs/lessons.md`（AC-8.11、AC-8.13） | 0.25 天 | 0.5 天 | T43 | ☑ |
| T45 | 覆盖率达标与全量回归 | 核心模块（状态机、门禁、事件解析、Skill 源、worktree、路径 / 平台工具、store、redact）行覆盖率 ≥ 70%，补齐缺口；全量 `cargo test` / `vitest run` / `qc`；分平台 cfg 测试在矩阵执行确认；每个公共函数三类用例抽查 | 全部模块 | `cargo llvm-cov --manifest-path src-tauri/Cargo.toml --summary` 核心模块 ≥ 70%；`npx vitest run --coverage` 生成报告；`cargo test --manifest-path src-tauri/Cargo.toml` 与 `npx vitest run` 退出码 0；`qc` 退出码 0；CI 两平台矩阵全绿（推送后）（NFR-5） | 0.5 天 | 0.8 天 | T43、T44 | ☑ |

## 任务与需求对照

确认拆解后没有需求遗漏（FR / NFR 全部被任务覆盖；67 条 AC 的逐条落点见各任务完成判据的 AC 标注）：

| 需求编号 | 由哪些任务实现 |
|----------|----------------|
| FR-1 | T8, T30, T34, T35 |
| FR-2 | T6, T14, T30, T35 |
| FR-3 | T13, T14, T15, T31, T32, T34, T36 |
| FR-4 | T16, T17, T18, T31, T39 |
| FR-5 | T20, T21, T31, T41 |
| FR-6 | T15, T22, T31, T40 |
| FR-7 | T23, T24, T25, T27, T30, T35, T37, T42 |
| FR-8 | T11, T12, T19, T21, T24, T25, T26, T27, T28, T29, T31, T32, T37, T38, T43, T44 |
| FR-9 | T24, T25, T26, T28, T30, T42 |
| FR-10 | T19, T21, T29, T31, T37 |
| FR-11 | T4, T7, T11, T12, T19, T27, T30, T31, T40 |
| FR-12 | T8, T30, T33, T34, T42 |
| NFR-1 | T3, T5, T6, T14, T43 |
| NFR-2 | T16, T18, T34, T43 |
| NFR-3 | T1, T5, T6, T7, T17, T24, T25 |
| NFR-4 | T8, T15, T19, T26, T32 |
| NFR-5 | T2, T3, T45 |
| NFR-6 | T9, T13 |
| NFR-7 | T4, T33 |
| NFR-8 | T4, T33, T34 |


## 任务与用例追溯（TC 回填）

> 由 04-test-cases.md 冻结用例按各任务完成判据中的 AC / NFR 标注自动回填（AC → TC 为 1:1，NFR → 其非功能用例）。

| 任务 | 关联用例 ID |
|------|-------------|
| T1 | TC-78、TC-79、TC-90、TC-91、TC-92、TC-93、TC-94 |
| T2 | TC-87 |
| T3 | TC-08、TC-51、TC-87、TC-90、TC-91 |
| T4 | TC-88、TC-89 |
| T5 | TC-78、TC-79、TC-90、TC-91、TC-92、TC-93、TC-94 |
| T6 | TC-08、TC-78、TC-79、TC-92、TC-93、TC-94 |
| T7 | TC-78、TC-79、TC-92、TC-93、TC-94 |
| T8 | TC-02、TC-50、TC-64、TC-80、TC-81、TC-82、TC-95 |
| T9 | TC-83 |
| T10 | TC-51 |
| T11 | TC-40、TC-41、TC-43、TC-44、TC-51 |
| T12 | TC-46、TC-48、TC-51 |
| T13 | TC-10、TC-11、TC-14、TC-83 |
| T14 | TC-05、TC-06、TC-07、TC-13 |
| T15 | TC-12、TC-14、TC-32、TC-80、TC-81、TC-82、TC-95 |
| T16 | TC-17、TC-84、TC-85、TC-86 |
| T17 | TC-20、TC-21、TC-22 |
| T18 | TC-21、TC-23 |
| T19 | TC-45、TC-60、TC-62 |
| T20 | TC-25、TC-26、TC-27、TC-28 |
| T21 | TC-29、TC-42、TC-49、TC-59、TC-61 |
| T22 | TC-30、TC-31、TC-32 |
| T23 | TC-33、TC-34、TC-35、TC-36、TC-37、TC-38 |
| T24 | TC-37、TC-54、TC-57、TC-78、TC-79、TC-92、TC-93、TC-94 |
| T25 | TC-43、TC-44、TC-52、TC-56 |
| T26 | TC-39、TC-40、TC-41、TC-43、TC-45、TC-46、TC-47、TC-48、TC-55 |
| T27 | TC-38、TC-41、TC-42、TC-47、TC-48、TC-50、TC-60 |
| T28 | TC-39、TC-53 |
| T29 | TC-58、TC-60 |
| T30 | TC-01、TC-04、TC-07、TC-53、TC-54、TC-57、TC-65、TC-67 |
| T31 | TC-03、TC-13、TC-15、TC-20、TC-25、TC-30、TC-52、TC-64 |
| T32 | TC-14、TC-50、TC-80、TC-81、TC-82、TC-95 |
| T33 | TC-88、TC-89 |
| T34 | TC-09、TC-66、TC-84、TC-85、TC-86 |
| T35 | TC-01、TC-02、TC-03、TC-04、TC-05、TC-06、TC-33 |
| T36 | TC-09、TC-10、TC-11、TC-12、TC-13、TC-14、TC-15、TC-16 |
| T37 | TC-33、TC-39、TC-46、TC-61 |
| T38 | TC-40、TC-42、TC-47、TC-48、TC-49、TC-52 |
| T39 | TC-17、TC-18、TC-19、TC-20、TC-21、TC-22、TC-23、TC-24 |
| T40 | TC-31、TC-62、TC-63 |
| T41 | TC-25、TC-26、TC-27、TC-28、TC-29 |
| T42 | TC-53、TC-54、TC-56、TC-57、TC-65、TC-66、TC-67 |
| T43 | TC-84、TC-85、TC-86、TC-90、TC-91 |
| T44 | TC-49、TC-51 |
| T45 | TC-87 |

## 产出物自检

> 通用规则"对照模板逐项自检"的落点；全部勾选后才冻结测试用例。

- [x] 每个任务有可真实验证的完成判据，且能对应到测试用例 ID（判据标注 AC 编号；TC 编号已按 04-test-cases.md 回填到「任务与用例追溯」表，对应关系经脚本核对：67 条 AC 每条至少出现在一个任务的完成判据中）
- [x] 每个任务有预估工时（验收复盘时与实际耗时对照，供 lessons 记录估算偏差；执行者为 AI 代理，工时为相对规模）
- [x] 任务与需求对照无遗漏（FR/NFR 全部被任务覆盖；02-design 第 3 节 17 个模块与前端目录每个至少被一个任务触及）
- [x] 粒度合格：一个任务一次提交、可独立验证、预计不超过半天（单任务 0.25～1 天，仅 T9 夹具录制为 1 天且产出为纯夹具与结论，不横跨模块；依赖无环且全部引用存在的任务编号）
- [x] 基础设施类任务（初始化、依赖、迁移）未遗漏（T1 初始化与依赖留痕、T2 质量门槛、T3 CI、T8 数据库迁移、T9 夹具机制、T33 i18n 扫描脚本、T45 覆盖率门槛）


> **阶段 3 进度（2027-01-01）**：T1、T5、T6、T10、T11、T13、T14、T16、T17、T20、T21、T22、T23、T24、T25、T26、T27、T28、T29、T30、T31、T32 已完成并勾选，实际工时已回填；流水线运行控制与视图、Skill 源、终端、worktree 并行、自定义流水线、context_dir 隔离、resolve_attention/trace 均已接上；剩余任务（启动恢复、前端单测细节、打包、覆盖率与文档定稿）见 05-dev-doc.md 第 5 节状态列。

## 勾选状态说明（2027-01-01 阶段 4 收尾）

- **本轮勾选**：
  - **T8 SQLite 存储层**：`src/store/mod.rs` 已实现全部表、迁移、`quick_check` 损坏备份、启动恢复与并发写测试（`projects_crud_and_order`、`runs_gate_and_command_rows_roundtrip`、`corrupt_db_backed_up_and_reopened`、`concurrent_run_event_writers_do_not_busy` 等）。
  - **T44 README、开发文档与 lessons**：`README.md`（状态/功能/构建命令/更新签名/推送规则/Agent CLI 指引）、`docs/05-dev-doc.md`（§10–§11 增量架构、更新器与签名构建、界面细节、依赖清单、数据/日志目录）、`docs/lessons.md`（VA 结论与复盘）均已补齐，满足判据 grep 检查。
  - **T2 质量门槛与测试框架配置**：`llvm-tools-preview` + `cargo-llvm-cov 0.9.4` 已安装并生成 Rust 覆盖率报告；`npx vitest run --coverage` 生成报告；npm scripts 与 qc 齐备。
  - **T9 VA 验证与 CLI 事件夹具录制**：真实 Claude 2.1.358 / Codex 0.180.0 夹具 10 份 + `manifest.json` 入库，`tests/fixtures.rs` 3 项通过；02-design §11.3 回写结论；VA-15 脚本 `scripts/va15-sandbox-check.ps1` 与模板 `docs/va15-windows-sandbox-check.md` 交用户实机执行。
  - **T3 CI 矩阵（macOS + Windows）**：`.github/workflows/ci.yml` 已推送并全绿（run 53134023682）；期间修复缺 dist 占位、Rust 1.101 `needless_range_loop`、Windows dead_code 与 Windows 测试路径/换行差异（BUG-21/22）。
  - **T45 覆盖率达标与全量回归**：前端 `--coverage` 报告 + Rust `cargo llvm-cov` 核心模块 ≥70%；双平台 CI 全绿；qc/全量测试退出码 0。
  - **T4 错误模型与事件骨架**：`events.rs` 14 个事件名常量与设计 9.3 对齐、`emit_run`/`emit_agent` 封装（含 runId/seq）与单测；前端 `types.ts` 同步 `EVENT_NAMES`；各发射点已改用常量/封装。
  - **T7 脱敏层与日志**：`logging.rs` tracing 初始化、`logs/app/specpilot.log.YYYY-MM-DD` 按天轮转保留 7 天 + 4 个测试；脱敏单测补齐前缀键（BUG-23）。
  - **T12 06 报告解析与 BLOCKED 回写**：`mark_blocked_accepted`（全量/子集写回）+ `unhandled_blocked_ids`（GF-7 复用）+ `blocked_roundtrip` 测试。
  - **T15 进程管理与 AgentService**：`platform/proc.rs`（process-wrap 进程组/Job Object、TERM→KILL、超时、run_shell）+ `chat.rs`/`actor.rs` 接入 + 取消 <2s / 超时杀树测试。
- **仍未勾选（仅剩 T43）**：
  - **T43**：macOS 打包与 perf-smoke 三项均达标（冷启动 985ms / 文件树 32ms / 流式 PASS）；Windows 实机打包与数值待实机回填。

