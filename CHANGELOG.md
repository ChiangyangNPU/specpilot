# 更新日志

本文件记录 SpecPilot 的版本发布历史，格式参考 [Keep a Changelog](https://keepachangelog.com/zh-CN/)。
发版前把 `[Unreleased]` 改为 `[x.y.z] - YYYY-MM-DD`（版本号与 package.json 一致）。

## [Unreleased]

### 新增

- **个人研发工作台**：打开项目目录、最近项目、受 `.gitignore` 管理的目录树（按目录层级折叠展开、路径过滤、显示 node_modules 开关）、CodeMirror 6 多标签编辑器（按语言高亮、保存、未保存圆点、快捷打开）
- **Agent 对话**：Claude Code / Codex CLI 探测（版本、登录态、沙箱提示）、会话管理与流式对话、Markdown 渲染、工具调用卡片、停止生成；支持 CC Switch 自定义供应商配置的 Codex 登录判定
- **DeepSeek Harness（`dsh`）接入**：第三个 Agent，探测（版本 + 由本地凭据判定的登录态，识别 GUI / CC Switch 保存的密钥）、`dsh headless --json` 事件流解析（正文 / 推理 / 工具调用 / 文件变更 / 失败原因）、新会话与 `--session-id` 续聊、`workspace_auto` / `full_auto` 两档权限；运行时叠加恢复凭据存储的 patch，让 headless 任务直接用已保存的登录；模型可填 `provider/model`；自带沙箱在 macOS / Windows 均可用；真机冒烟 `SPECPILOT_REAL_DSH=1 cargo test real_dsh`
- **Windows 安装界面**：NSIS 安装包内置简体中文 / 英文（默认简体中文，与 TMD 一致）
- **SpecPilot 流水线引擎**：TOML 流水线定义解析与校验、内置 19 阶段 SpecPilot 流水线、状态机（线性推进、on_fail 轮次、熔断与重置、澄清、检查点、逐任务验证、回滚、续跑）、Rust 原生门禁引擎、Skill 源拉取（Gitee→GitHub 兜底）与快照、worktree 并行隔离调度
- **三栏工作台**：左会话栏 / 中间主区 / 右侧文件树与 Git 面板，圆角卡片布局；栏宽可拖拽调整并持久化；左右侧栏可显示/隐藏并持久化
- **内容区页签**：对话 / 流水线 / 编辑器 / 终端分色背景与选中高亮；右键菜单（新建会话、保存/关闭文件、终端管理、刷新运行）；多终端标签（xterm.js + portable-pty）
- **Git 改动面板**：改动列表、diff、放弃更改、提交、初始化 Git、worktree 分支合并/清理
- **设置**：自绘标题栏（Mac 镜像红绿灯、Windows 自绘窗口控制）、主题配色预设（简约白 / 深色 / 护眼米黄 / 护眼绿 / 液态玻璃 / 液态玻璃 Pro）与深浅切换、主题切换按钮、设置弹窗拖拽/固定尺寸/滚动联动、关于页（GitHub / Gitee / 邮箱 / 第三方许可）、中英文语言切换、快捷键帮助弹窗（`Mod+/`）
- **应用标识**：纸飞机图标 `src/assets/mark.svg` 唯一矢量源，Tauri CLI 导出 PNG/ICO/ICNS 及 Windows Store 图标
- **应用内更新**：`tauri-plugin-updater` + minisign 签名校验、Gitee/GitHub 双源端点、自定义 `-Fix-N` 版本比较、后台自动检查开关、检查/下载/安装流程、更新重启前保存未保存编辑器标签的握手、签名发版构建与 `latest.json` 生成脚本

### 变更

- **强调色改为应用图标同款黑白灰**：去掉蓝色 `--accent`，改为「墨色 + 纸白」体系——链接 / 选中项 / 聚焦边框 / 圆点用墨色（深色主题为纯白）；用户消息气泡用纸白 + 灰渐变（图标 fold 渐变）+ 阴影；主按钮用实心填充，浅色主题取图标的黑色方块（墨色 + 白字，保证主操作的视觉重量），深色主题取纸飞机本身（纸白），按下时阴影收浅。新增 `--accent-fill*` / `--accent-border*` / `--accent-shadow*` token，液态玻璃两套预设同步换用，护眼米黄 / 护眼绿保持原实色

### 修复

- 文件树点击打开文件后未切换到编辑器视图，导致点击无反应
- `codex login status` 对 CC Switch 自定义供应商误报未登录，改为结合 `~/.codex/config.toml` 判断
- GUI 启动时 PATH 缺少 `/opt/homebrew/bin` 导致 Codex CLI 探测失败
- Claude CLI 2.1.358 需传 `--verbose` 才能配合 `--print --output-format stream-json`（真实 CLI 夹具录制发现）
- Codex 0.180 `exec resume` 不接受 `-C/--sandbox`，续聊参数改用 `-c sandbox_mode="workspace-write"`
- Windows 上 npm 全局 bin 的无扩展名 sh shim 被当作可执行文件优先命中（执行报 os error 193），Claude / Codex 显示"探测失败"、流水线与对话同样起不来；改为只按 PATHEXT 命中 `.cmd`
- Windows 启动时界面卡住并连续弹出控制台黑窗：Agent 探测是同步命令在主线程执行、所有子进程未设 `CREATE_NO_WINDOW`、App 与欢迎页各探测一次；探测改为工作线程执行、子进程（检测 / 流水线 / git）统一隐藏窗口、启动只探测一次
- Windows PATH 补齐 `%APPDATA%\npm` 与 `%LOCALAPPDATA%\pnpm`
- 流水线 agent / command 阶段的 `[stages.gates]` 后置门禁此前未接线（`constitution` / `gate1` / `gate2` / `gate3` / `tasks` / `retro` 的 `required_files` 全部不生效）；现按设计在阶段通过后评估并落库 `gate_results`、推送 `gate://result`，失败按 `on_fail` 回传；内置 tasks 阶段改用 `tasks` preset（必需文件 03 + G3-9 任务对照 + 自检勾选），并修正 G3-9 在覆盖矩阵缺失时被跳过的问题
- 无命令沙箱的平台（Windows 上的 claude / codex）启动流水线前须用户确认：后端校验 `confirmSandboxUnavailable`，前端在流水线发起区显示横幅并经二次确认后才启动
- `start_run` 在 `useWorktree` 创建 worktree 失败时不再遗留 queued 孤儿运行记录与残留 `active_runs` 项（worktree 创建提前到落库之前）
- 系统主题切换时 `theme = system` 的深浅模式实时跟随（监听 `prefers-color-scheme` change）；设置页切换 Agent 权限失败的提示不再复用 Skill 的 `skillError`
- 逐任务机械验证（设计 4.4.12）补齐：任务集从 `per_task.task_file`（如 `docs/03-tasks.md`）解析并校验 `TASK_DONE` 在任务集内、未跳过未通过的任务；逐任务命令按 `per_task.commands` 执行并写入 `command_runs`（`stage_id = <阶段>#<任务>`），未配置项记 `COMMAND_NOT_CONFIGURED` 跳过而非静默；失败轮次记入 `rounds["<阶段>#<任务>"]`（独立于 on_fail 轮次，前端进度只统计 `->` 键）；超限或 `DONE` 时任务未全部通过 → `NeedsAttention(task_validation_exhausted)`；修复 `run_task_check` 把 `NEED_INPUT` / `BLOCKED` 状态块误判为 `Passed` 的问题
- 补齐其余简化实现：review 阶段发现列表（正文 `F-n` 表行 + `FINDINGS`）持久化到 `run_events{kind: review_findings}`；命令阶段支持 `cwd = "project" | "worktree"`；`[stages.gates]` 支持完整声明式规则字段（`required_headings` / `non_empty_columns` / `non_empty_sections` / `mentions` / `coverage` / `report` / `unchecked_tasks_file` / `self_check_files`，路径 `docs/` 前缀自动规范化）；新增 `test_report` 门禁 preset 并接入内置 `test` 阶段（`report.require_no_failures`，无结论行时也检查失败用例）
- Claude 未登录（`subtype=success` 但 `is_error=true`）正确判为 `AGENT_NOT_LOGGED_IN`；Codex `turn.*` 标记不再产生 Unknown
- 脱敏正则修复带环境前缀的键值漏遮（如 `OPENAI_API_KEY=...`）
- 补齐 `events.rs` 事件常量/发射封装、`logging.rs` 按天轮转日志（保留 7 天）、BLOCKED 处置写回 `mark_blocked_accepted` + roundtrip 测试、`platform/proc.rs` 进程树管理（进程组/Job Object）与取消/超时测试

### 工程与质量

- Rust 单元测试 148 例、前端 vitest 49 例；fmt / clippy / tsc / eslint / check-i18n 全绿
- 打包产物：`SpecPilot.app`（ad-hoc 签名，未做 Apple 公证）与 `.dmg`
