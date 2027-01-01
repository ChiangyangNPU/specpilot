# 测试报告 —— SpecPilot（个人研发工作台）

> 阶段 4 第 3 轮（2027-01-01）。测试的唯一依据是冻结的 `docs/04-test-cases.md`（95 条）+ 第 1~3 轮缺陷回填的 15 条复现用例（TC-96～TC-110，共 110 条）。
>
> **增量摘要（2027-01-01 收尾）**：§1–§10 为第 3 轮历史快照（Rust 138 / 前端 23）。其后修复 BUG-15（文件树点击打开未切换编辑器视图）、BUG-16（Codex 自定义供应商误判未登录）、BUG-17（GUI 启动 PATH 导致 CLI 探测失败），并完成系列 UI 与更新器增量；最新验证为 **Rust 148 passed / 1 ignored、前端 vitest 13 文件 49 用例**、签名构建成功（版本 0.0.1）。详见 §11。

## 1. 执行概要

- **轮次**：第 3 轮（修复第 2 轮剩余缺陷后回归）
- **触发原因**：第 2 轮 10 条失败用例（9 个未关闭缺陷）→ 修复后全量回归
- **用例总数**：110 ｜ 通过：78 ｜ 失败：0 ｜ 阻塞：32
- **通过率口径**：通过率 = 通过 / (通过 + 失败) = 78/78 = 100.0%；BLOCKED 不计入分母也不计入通过；已执行用例覆盖率 = 78/110 = 70.9%
- **结论**：已执行用例全部通过（0 失败）；仍有 32 条 BLOCKED 用例未处置（界面人工走查 / Windows 实机 / 真实 CLI 端到端 / CI / 冷启动测量 / 覆盖率），未达可交付，需检查点 2 人工验收并处置 BLOCKED 后方可交付

## 2. 单元测试结果

| 指标 | 结果 |
|------|------|
| 测试命令 | `SPECPILOT_SKILL_DIR=../spec-pilot-skill-local cargo test --manifest-path src-tauri/Cargo.toml`（退出码 0）；`node scripts/perf-smoke.mjs`（退出码 0） |
| 构建 / Lint / 静态检查 | `cargo fmt --check` 0；`cargo clippy --all-targets -- -D warnings` 0；`npx tsc --noEmit` 0；`npx eslint .` 0；`node scripts/check-i18n.mjs` 0；`npm run build` 0；`npx tauri build` 0（SpecPilot.app 17.23 MiB + dmg 5.73 MiB） |
| Rust 用例总数 / 通过 / 失败 | 138 / 138 / 0（另 1 个 ignored 基准 `bench_tree_10k` 经 perf-smoke 实测通过，30ms） |
| 前端用例总数 / 通过 / 失败 | 23 / 23 / 0（vitest，7 个文件） |
| 性能冒烟 | `tree_10k_ms=30`（预算 2000，PASS）；`stream_latency=PASS`（预算 300ms）；`cold_start=SKIPPED`（需桌面会话，人工验收测量） |
| 代码行覆盖率 | 未测量：未安装 cargo-llvm-cov；以 04 用例矩阵覆盖代替（如实标注） |

## 3. 功能用例执行结果

| 用例 ID | 来源需求 | 结果 | 实际结果/缺陷编号 |
|---------|----------|------|-------------------|
| TC-01 | AC-1.1 / FR-1 | 🚫 | 需界面人工走查 |
| TC-02 | AC-1.2 / FR-1 | ✅ | store::projects_crud_and_order；界面切换待人工 |
| TC-03 | AC-1.3 / FR-1 | 🚫 | 需界面人工走查 |
| TC-04 | AC-1.4 / FR-1 | 🚫 | 需界面人工走查 |
| TC-05 | AC-2.1 / FR-2 | ✅ | cmd::agents 3 个测试 |
| TC-06 | AC-2.2 / FR-2 | ✅ | agent::login + claude 鉴权错误测试 |
| TC-07 | AC-2.3 / FR-2 | ✅ | agent::spawn 参数测试 + store::settings_roundtrip |
| TC-08 | AC-2.4 / FR-2 | 🚫 | 需 Windows 实机 |
| TC-09 | AC-3.1 / FR-3 | 🚫 | 需界面时序验证（stream.test.ts 覆盖批处理） |
| TC-10 | AC-3.2 / FR-3 | ✅ | claude/codex 工具事件解析测试 |
| TC-11 | AC-3.3 / FR-3 | 🚫 | 需界面渲染验证 |
| TC-12 | AC-3.4 / FR-3 | 🚫 | BUG-01 已修复（取消看门狗杀子进程），需真实 CLI 端到端回归 |
| TC-13 | AC-3.5 / FR-3 | ✅ | agent::spawn resume 参数测试 |
| TC-14 | AC-3.6 / FR-3 | ✅ | 损坏/未知事件降级测试 |
| TC-15 | AC-3.7 / FR-3 | ✅ | store::chat_sessions_and_messages_crud |
| TC-16 | AC-3.8 / FR-3 | 🚫 | 需界面走查（fuzzy 测试已通过） |
| TC-17 | AC-4.1 / FR-4 | ✅ | cmd::workspace::list_tree_respects_gitignore_and_hidden_dirs |
| TC-18 | AC-4.2 / FR-4 | 🚫 | 需界面人工走查 |
| TC-19 | AC-4.3 / FR-4 | 🚫 | 需界面走查（语言映射测试通过） |
| TC-20 | AC-4.4 / FR-4 | ✅ | fs_ops read/write/EOL/mtime 测试 |
| TC-21 | AC-4.5 / FR-4 | ✅ | BUG-02 已关闭：workspace::watch 测试（TC-96）+ 前端 workspace://changed 重载逻辑 |
| TC-22 | AC-4.6 / FR-4 | ✅ | fs_ops 二进制/超限/越界测试 |
| TC-23 | AC-4.7 / FR-4 | ✅ | BUG-02 已关闭：watch 合并回调（TC-96）+ 前端刷新逻辑 |
| TC-24 | AC-4.8 / FR-4 | ✅ | fuzzy.test.ts；界面待人工 |
| TC-25 | AC-5.1 / FR-5 | ✅ | gitx::status_reports_all_kinds_and_init |
| TC-26 | AC-5.2 / FR-5 | ✅ | gitx::diff_is_against_head_even_when_staged |
| TC-27 | AC-5.3 / FR-5 | ✅ | gitx::commit_and_discard_and_nothing_to_commit |
| TC-28 | AC-5.4 / FR-5 | ✅ | gitx::non_repo_status_and_errors + init |
| TC-29 | AC-5.5 / FR-5 | ✅ | gitx::worktree_branch_merge_and_tag |
| TC-30 | AC-6.1 / FR-6 | ✅ | terminal pty pwd 测试 |
| TC-31 | AC-6.2 / FR-6 | 🚫 | 需界面人工走查 |
| TC-32 | AC-6.3 / FR-6 | ✅ | BUG-03 已关闭：终端 killpg SIGTERM→SIGKILL 进程组（TC-101）+ 应用退出钩子杀全部终端 |
| TC-33 | AC-7.1 / FR-7 | ✅ | skill::pull_falls_back_to_second_mirror |
| TC-34 | AC-7.2 / FR-7 | ✅ | skill 兜底与全失败错误测试 |
| TC-35 | AC-7.3 / FR-7 | ✅ | skill::check_update_detects_new_commit |
| TC-36 | AC-7.4 / FR-7 | ✅ | template 渲染 + skill 解析测试 |
| TC-37 | AC-7.5 / FR-7 | ✅ | skill::local_dir_validation_and_resolution |
| TC-38 | AC-7.6 / FR-7 | ✅ | BUG-04 已关闭：skill::snapshot_skill 测试（TC-97），start_run 使用运行快照 |
| TC-39 | AC-8.1 / FR-8 | ✅ | engine start/linear 测试 |
| TC-40 | AC-8.2 / FR-8 | ✅ | engine 澄清轮次测试 |
| TC-41 | AC-8.3 / FR-8 | ✅ | gate 规则 + engine on_fail 测试 |
| TC-42 | AC-8.4 / FR-8 | ✅ | engine 检查点测试 |
| TC-43 | AC-8.5 / FR-8 | 🚫 | 需真实 CLI 端到端（context_dir 已实现） |
| TC-44 | AC-8.6 / FR-8 | 🚫 | 需真实 CLI 端到端（context_dir 已实现） |
| TC-45 | AC-8.7 / FR-8 | 🚫 | 需真实 CLI 端到端（engine TaskDone 已测） |
| TC-46 | AC-8.8 / FR-8 | ✅ | report 解析 + engine 轮次测试 |
| TC-47 | AC-8.9 / FR-8 | ✅ | engine 熔断 + ResetBreaker 测试 |
| TC-48 | AC-8.10 / FR-8 | ✅ | gate GF-7 + cp2 accept_blocked 载荷 |
| TC-49 | AC-8.11 / FR-8 | ✅ | BUG-05 已关闭：摘要源抽取单测（TC-102）+ cp2 定义 5 块摘要（交付清单/验收路径/NFR/人工清单/报告结论）+ 复制按钮 |
| TC-50 | AC-8.12 / FR-8 | ✅ | store recover + engine Resume 测试 |
| TC-51 | AC-8.13 / FR-8 | ✅ | gate alignment + 四缺陷反例测试 |
| TC-52 | AC-8.14 / FR-8 | 🚫 | 需真实运行 trace 验证 |
| TC-53 | AC-9.1 / FR-9 | 🚫 | 命令层未做集成测试 |
| TC-54 | AC-9.2 / FR-9 | ✅ | validate 6 个测试 |
| TC-55 | AC-9.3 / FR-9 | ✅ | on_fail/entry 规则 + engine 回边测试 |
| TC-56 | AC-9.4 / FR-9 | ✅ | template 变量渲染/越界测试 |
| TC-57 | AC-9.5 / FR-9 | 🚫 | 需界面走查 |
| TC-58 | AC-10.1 / FR-10 | 🚫 | 需多运行实测并发排队 |
| TC-59 | AC-10.2 / FR-10 | ✅ | gitx worktree 测试（主工作区干净） |
| TC-60 | AC-10.3 / FR-10 | 🚫 | 需多运行实测 |
| TC-61 | AC-10.4 / FR-10 | 🚫 | 需界面走查 |
| TC-62 | AC-11.1 / FR-11 | 🚫 | 需界面走查 |
| TC-63 | AC-11.2 / FR-11 | 🚫 | 需界面走查 |
| TC-64 | AC-11.3 / FR-11 | 🚫 | trace 实现但无自动化断言 |
| TC-65 | AC-12.1 / FR-12 | ✅ | store settings + cmd::settings 测试 |
| TC-66 | AC-12.2 / FR-12 | 🚫 | 需界面走查 |
| TC-67 | AC-12.3 / FR-12 | 🚫 | 需界面走查 |
| TC-68 | 接口：list_projects、open_project、remove_recent_project、check_git_repo、detect_project_commands、set_project_commands | ✅ | store/命令探测测试；命令壳未单测 |
| TC-69 | 接口：list_agents、refresh_agents、set_agent_settings、get_settings、update_settings | ✅ | cmd::agents + store settings 测试 |
| TC-70 | 接口：list_sessions、create_session、list_messages、send_message、stop_message、delete_session | 🚫 | 需真实 CLI 集成验证 |
| TC-71 | 接口：get_skill_status、pull_skill、check_skill_update、set_skill_source | ✅ | skill 测试 |
| TC-72 | 接口：list_pipelines、get_pipeline、save_pipeline、set_pipeline_enabled、duplicate_pipeline、validate_pipeline、format_pipeline、parse_pipeline、preview_template | ✅ | BUG-06 已关闭：parse_pipeline/format_pipeline 往返测试（TC-103） |
| TC-73 | 接口：start_run、list_runs、get_run、cancel_run、resume_run、rollback_run、answer_clarification、resolve_checkpoint、resolve_attention、reset_breaker、cleanup_worktree | ✅ | BUG-07 已关闭：engine Rollback 测试（TC-104）+ branch_delete 测试（TC-105）+ cleanup_worktree 命令 |
| TC-74 | 接口：list_command_runs、read_command_output、read_agent_log、list_gate_results | ✅ | BUG-08 已关闭：slice_chunk 分片测试（TC-106）+ read_command_output/read_agent_log；无日志返回 LOG_NOT_FOUND |
| TC-75 | 接口：list_tree、read_file、write_file | ✅ | fs_ops + list_tree 测试 |
| TC-76 | 接口：git_status、git_diff、git_commit、git_discard、git_init、git_branches、git_merge_ff | ✅ | gitx 测试 |
| TC-77 | 接口：terminal_open、terminal_write、terminal_resize、terminal_close | ✅ | terminal pty 测试 |
| TC-78 | NFR-3 | ✅ | paths 越界/符号链接测试 |
| TC-79 | NFR-3 | ✅ | redact 测试 |
| TC-80 | NFR-4 | ✅ | BUG-09 已关闭：损坏库备份重建测试（TC-98） |
| TC-81 | NFR-4 | ✅ | BUG-10 已关闭：并发写 900 条无 BUSY 测试（TC-100） |
| TC-82 | NFR-4 | ✅ | BUG-11 已关闭：recover_messages 测试（TC-99）+ recover_interrupted_runs |
| TC-83 | NFR-6 | ✅ | claude/codex 损坏与未知事件测试 |
| TC-84 | NFR-2 | 🚫 | 冷启动需桌面会话计时（perf-smoke 标 SKIPPED）；留待人工验收测量 |
| TC-85 | NFR-2 | ✅ | BUG-12：bench_tree_10k 实测 30ms ≤ 2000ms（TC-107） |
| TC-86 | NFR-2 | ✅ | BUG-12：stream-latency vitest 实测投递 <300ms（TC-108）+ perf-smoke |
| TC-87 | NFR-5 | 🚫 | fmt/clippy/tsc/eslint 全绿；覆盖率未测（缺 cargo-llvm-cov） |
| TC-88 | NFR-7 | ✅ | check-i18n.mjs + fixture |
| TC-89 | NFR-8 | ✅ | BUG-13 已关闭：hotkeys 表/匹配器测试（TC-109）+ ⌘K 快速打开 / ⌘. 停止 / ⌘` 终端接线 |
| TC-90 | NFR-1 | 🚫 | CI 未运行（仓库未推送） |
| TC-91 | NFR-1 | 🚫 | 需 Windows 实机 |
| TC-92 | NFR-3 | 🚫 | 需人工抓包验收 |
| TC-93 | NFR-3 | ✅ | env 代理/TMPDIR/LANG 透传测试 |
| TC-94 | NFR-3 | ✅ | BUG-14 已关闭：confirmDanger 助手测试（TC-110）+ 放弃/删除会话/完全自动/合并/清理 worktree 均二次确认 |
| TC-95 | NFR-4 | 🚫 | BUG-01 已修复（取消看门狗），需真实 CLI 回归 |
| TC-96 | 回填 BUG-02（AC-4.5 / AC-4.7） | ✅ | workspace::watch::tests::watcher_reports_changes_with_debounce |
| TC-97 | 回填 BUG-04（AC-7.6） | ✅ | skill::tests::snapshot_skill_copies_tree_and_excludes_git |
| TC-98 | 回填 BUG-09（NFR-4） | ✅ | store::durability_tests::corrupt_db_backed_up_and_reopened |
| TC-99 | 回填 BUG-11（AC-8.12 / NFR-4） | ✅ | store::durability_tests::recover_messages_marks_streaming_as_interrupted |
| TC-100 | 回填 BUG-10（NFR-4） | ✅ | store::durability_tests::concurrent_run_event_writers_do_not_busy |
| TC-101 | 回填 BUG-03（AC-6.3） | ✅ | terminal::tests::kill_terminates_process_group |
| TC-102 | 回填 BUG-05（AC-8.11） | ✅ | actor::tests::resolve_summary_source_reads_heading_and_level3 |
| TC-103 | 回填 BUG-06（AC-9.2） | ✅ | cmd::pipelines::tests::parse_and_format_builtin_roundtrip |
| TC-104 | 回填 BUG-07（AC-8.11） | ✅ | pipeline::engine::tests::rollback_resets_target_and_later_stages |
| TC-105 | 回填 BUG-07（AC-10.2） | ✅ | gitx::tests::branch_delete_removes_workbench_branch |
| TC-106 | 回填 BUG-08（TC-74） | ✅ | cmd::runs::tests::slice_chunk_handles_offsets_and_unicode |
| TC-107 | 回填 BUG-12（NFR-2，TC-85） | ✅ | cmd::workspace::tests::bench_tree_10k（30ms ≤ 2000ms） |
| TC-108 | 回填 BUG-12（NFR-2，TC-86） | ✅ | src/lib/stream-latency.test.ts（投递 <300ms） |
| TC-109 | 回填 BUG-13（NFR-8，TC-89） | ✅ | src/lib/hotkeys.test.ts |
| TC-110 | 回填 BUG-14（NFR-3，TC-94） | ✅ | src/lib/confirm.test.ts |

## 4. 阻塞用例清单（BLOCKED）

> 以下用例在当前自动测试环境无法执行（界面人工走查 / Windows 实机 / 真实 Agent CLI 端到端 / CI 未运行 / 冷启动测量 / 覆盖率工具缺失）；不是失败，不计入通过率；交付前须由用户决策接受或补跑。

| 用例 ID | 受影响需求 | 阻塞原因（缺什么环境/依赖/授权） | 解除条件 | 处置（补跑结果 / 用户接受） |
|---------|------------|----------------------------------|----------|------------------------------|
| TC-01 | AC-1.1 / FR-1 | 需要桌面界面人工走查（本任务只做构建级验证） | 检查点 2 由用户按 UI 人工检查清单逐项走查 | （待处置） |
| TC-03 | AC-1.3 / FR-1 | 需要桌面界面人工走查（本任务只做构建级验证） | 检查点 2 由用户按 UI 人工检查清单逐项走查 | （待处置） |
| TC-04 | AC-1.4 / FR-1 | 需要桌面界面人工走查（本任务只做构建级验证） | 检查点 2 由用户按 UI 人工检查清单逐项走查 | （待处置） |
| TC-08 | AC-2.4 / FR-2 | 需要 Windows 实机 | 用户 Windows 实机验收 | （待处置） |
| TC-09 | AC-3.1 / FR-3 | 需要桌面界面人工走查（本任务只做构建级验证） | 检查点 2 由用户按 UI 人工检查清单逐项走查 | （待处置） |
| TC-11 | AC-3.3 / FR-3 | 需要桌面界面人工走查（本任务只做构建级验证） | 检查点 2 由用户按 UI 人工检查清单逐项走查 | （待处置） |
| TC-12 | AC-3.4 / FR-3 | 需要真实 Agent CLI 端到端运行 / 实测环境 / 工具（CI、抓包、覆盖率） | 验收阶段补跑或安装工具；或用户接受未验证范围 | （待处置） |
| TC-16 | AC-3.8 / FR-3 | 需要桌面界面人工走查（本任务只做构建级验证） | 检查点 2 由用户按 UI 人工检查清单逐项走查 | （待处置） |
| TC-18 | AC-4.2 / FR-4 | 需要桌面界面人工走查（本任务只做构建级验证） | 检查点 2 由用户按 UI 人工检查清单逐项走查 | （待处置） |
| TC-19 | AC-4.3 / FR-4 | 需要桌面界面人工走查（本任务只做构建级验证） | 检查点 2 由用户按 UI 人工检查清单逐项走查 | （待处置） |
| TC-31 | AC-6.2 / FR-6 | 需要桌面界面人工走查（本任务只做构建级验证） | 检查点 2 由用户按 UI 人工检查清单逐项走查 | （待处置） |
| TC-43 | AC-8.5 / FR-8 | 需要真实 Agent CLI 端到端运行 / 实测环境 / 工具（CI、抓包、覆盖率） | 验收阶段补跑或安装工具；或用户接受未验证范围 | （待处置） |
| TC-44 | AC-8.6 / FR-8 | 需要真实 Agent CLI 端到端运行 / 实测环境 / 工具（CI、抓包、覆盖率） | 验收阶段补跑或安装工具；或用户接受未验证范围 | （待处置） |
| TC-45 | AC-8.7 / FR-8 | 需要真实 Agent CLI 端到端运行 / 实测环境 / 工具（CI、抓包、覆盖率） | 验收阶段补跑或安装工具；或用户接受未验证范围 | （待处置） |
| TC-52 | AC-8.14 / FR-8 | 需要真实 Agent CLI 端到端运行 / 实测环境 / 工具（CI、抓包、覆盖率） | 验收阶段补跑或安装工具；或用户接受未验证范围 | （待处置） |
| TC-53 | AC-9.1 / FR-9 | 需要真实 Agent CLI 端到端运行 / 实测环境 / 工具（CI、抓包、覆盖率） | 验收阶段补跑或安装工具；或用户接受未验证范围 | （待处置） |
| TC-57 | AC-9.5 / FR-9 | 需要桌面界面人工走查（本任务只做构建级验证） | 检查点 2 由用户按 UI 人工检查清单逐项走查 | （待处置） |
| TC-58 | AC-10.1 / FR-10 | 需要真实 Agent CLI 端到端运行 / 实测环境 / 工具（CI、抓包、覆盖率） | 验收阶段补跑或安装工具；或用户接受未验证范围 | （待处置） |
| TC-60 | AC-10.3 / FR-10 | 需要真实 Agent CLI 端到端运行 / 实测环境 / 工具（CI、抓包、覆盖率） | 验收阶段补跑或安装工具；或用户接受未验证范围 | （待处置） |
| TC-61 | AC-10.4 / FR-10 | 需要桌面界面人工走查（本任务只做构建级验证） | 检查点 2 由用户按 UI 人工检查清单逐项走查 | （待处置） |
| TC-62 | AC-11.1 / FR-11 | 需要桌面界面人工走查（本任务只做构建级验证） | 检查点 2 由用户按 UI 人工检查清单逐项走查 | （待处置） |
| TC-63 | AC-11.2 / FR-11 | 需要桌面界面人工走查（本任务只做构建级验证） | 检查点 2 由用户按 UI 人工检查清单逐项走查 | （待处置） |
| TC-64 | AC-11.3 / FR-11 | 需要桌面界面人工走查（本任务只做构建级验证） | 检查点 2 由用户按 UI 人工检查清单逐项走查 | （待处置） |
| TC-66 | AC-12.2 / FR-12 | 需要桌面界面人工走查（本任务只做构建级验证） | 检查点 2 由用户按 UI 人工检查清单逐项走查 | （待处置） |
| TC-67 | AC-12.3 / FR-12 | 需要桌面界面人工走查（本任务只做构建级验证） | 检查点 2 由用户按 UI 人工检查清单逐项走查 | （待处置） |
| TC-70 | 接口：list_sessions、create_session、list_messages、send_message、stop_message、delete_session | 需要真实 Agent CLI 端到端运行 / 实测环境 / 工具（CI、抓包、覆盖率） | 验收阶段补跑或安装工具；或用户接受未验证范围 | （待处置） |
| TC-84 | NFR-2 | 需要桌面会话测量冷启动到可交互时间（≤3s） | 检查点 2 由用户启动应用计时（perf-smoke 已标 SKIPPED） | （待处置） |
| TC-87 | NFR-5 | 需要真实 Agent CLI 端到端运行 / 实测环境 / 工具（CI、抓包、覆盖率） | 验收阶段补跑或安装工具；或用户接受未验证范围 | （待处置） |
| TC-90 | NFR-1 | 需要真实 Agent CLI 端到端运行 / 实测环境 / 工具（CI、抓包、覆盖率） | 验收阶段补跑或安装工具；或用户接受未验证范围 | （待处置） |
| TC-91 | NFR-1 | 需要 Windows 实机 | 用户 Windows 实机验收 | （待处置） |
| TC-92 | NFR-3 | 需要真实 Agent CLI 端到端运行 / 实测环境 / 工具（CI、抓包、覆盖率） | 验收阶段补跑或安装工具；或用户接受未验证范围 | （待处置） |
| TC-95 | NFR-4 | 需要真实 Agent CLI 端到端运行 / 实测环境 / 工具（CI、抓包、覆盖率） | 验收阶段补跑或安装工具；或用户接受未验证范围 | （待处置） |

## 5. 缺陷列表

| 缺陷 ID | 来源用例 | 根因/修复策略 | 回填复现用例 | 严重程度 | 状态 |
|---------|----------|---------------|--------------|----------|------|
| BUG-01 | TC-12、TC-95 | 根因：actor 取消只置标志、未杀子进程；修复：spawn 后起 100ms 看门狗，命中取消标志即 `start_kill` 并 `wait` 回收 | TC-12/95 待真实 CLI 回归 | 高 | 已修复-待回归 |
| BUG-02 | TC-21、TC-23 | 根因：未实现文件监听；修复：`workspace/watch.rs`（notify + 200ms 合并）+ `workspace://changed` + 前端刷新 | TC-96 | 高 | 已关闭 |
| BUG-03 | TC-32 | 根因：终端清理只 kill 子进程、无退出钩子；修复：`killpg SIGTERM→SIGKILL` 进程组 + `RunEvent::Exit` 退出钩子杀全部终端/取消运行 | TC-101 | 中 | 已关闭 |
| BUG-04 | TC-38 | 根因：运行未锁定 skill 版本；修复：start_run 快照 skill 到 `runs/<run_id>/skill` | TC-97 | 中 | 已关闭 |
| BUG-05 | TC-49 | 根因：CP2 载荷未抽取验收路径/人工清单；修复：`resolve_summary_source` 抽取（# 与 @3:）+ cp2 定义 5 块摘要 + 复制按钮 | TC-102 | 中 | 已关闭 |
| BUG-06 | TC-72 | 根因：format/parse 未实现；修复：`parse_pipeline`（TOML→Definition JSON）+ `format_pipeline`（toml::to_string 往返校验） | TC-103 | 中 | 已关闭 |
| BUG-07 | TC-73 | 根因：rollback_run/cleanup_worktree 未实现；修复：引擎 `RunCommand::Rollback`（重置目标及后续阶段）+ `cleanup_worktree`（移除 worktree + 可选删分支） | TC-104、TC-105 | 中 | 已关闭 |
| BUG-08 | TC-74 | 根因：read_command_output/read_agent_log 未实现；修复：`slice_chunk` 分片 + 两命令（agent 日志缺失返回 LOG_NOT_FOUND） | TC-106 | 中 | 已关闭 |
| BUG-09 | TC-80 | 根因：数据库无损坏检测/备份；修复：`Store::open` quick_check 失败改名 `.bak-<ts>` 重建 | TC-98 | 中 | 已关闭 |
| BUG-10 | TC-81 | 根因：并发写无验证；修复：3 线程 900 事件并发测试 | TC-100 | 低 | 已关闭 |
| BUG-11 | TC-82 | 根因：未恢复 streaming 消息；修复：`recover_messages` 置 error(INTERRUPTED) | TC-99 | 中 | 已关闭 |
| BUG-12 | TC-84、TC-85、TC-86 | 根因：性能基准缺失；修复：`bench_tree_10k`（30ms）+ stream-latency vitest + `scripts/perf-smoke.mjs`；冷启动转 BLOCKED 人工测量 | TC-107、TC-108 | 中 | 已关闭（冷启动转 BLOCKED） |
| BUG-13 | TC-89 | 根因：快捷键表不完整、无测试；修复：`hotkeys.ts` 注册表+匹配器+7 个测试，接入 ⌘K 快速打开/⌘. 停止/⌘` 终端 | TC-109 | 低 | 已关闭 |
| BUG-14 | TC-94 | 根因：危险操作缺二次确认；修复：`confirmDanger` 助手（2 测试）+ 放弃更改/删除会话/完全自动/合并分支/清理 worktree 全部接入 | TC-110 | 中 | 已关闭 |

## 6. 各轮次趋势

| 轮次 | 执行用例数 | 通过 | 失败 | 阻塞 | 新增缺陷 | 关闭缺陷 |
|------|-----------|------|------|------|----------|----------|
| 1 | 66 | 48 | 18 | 29 | 14 | 0 |
| 2 | 69 | 59 | 10 | 31 | 0 | 5（BUG-02/04/09/10/11；BUG-01 已修复待回归） |
| 3 | 78 | 78 | 0 | 32 | 0 | 8（BUG-03/05/06/07/08/12/13/14） |

> 趋势：失败 18 → 10 → 0，已执行用例全部通过；未关闭缺陷仅剩 BUG-01（已修复，待真实 CLI 回归验证）。剩余 32 条 BLOCKED 待检查点 2 由用户处置。

## 7. 非功能需求验证

| NFR | 验证方式（对应 04 第 3 节安排） | 实测结果 | 结论 |
|-----|--------------------------------|----------|------|
| NFR-1 跨平台 | 双平台 CI 矩阵 + Windows 实机 | CI 未运行（仓库未推送）；Windows 实机待用户验收 | 🚫 未验证（TC-90/91/08） |
| NFR-2 性能 | 冷启动/1 万文件树/流式延迟基准 | `tree_10k_ms=30`（≤2s）PASS、流式投递 <300ms PASS；冷启动 SKIPPED（需桌面会话） | 🚫 部分（TC-85/86 ✅；TC-84 待人工） |
| NFR-3 安全 | 越界/脱敏/环境变量/抓包/确认框 | 越界（6 测）、脱敏（4 测）、env（4 测）、确认助手（2 测）全绿；抓包验收待人工 | 🚫 部分（TC-78/79/93/94 ✅；TC-92 待） |
| NFR-4 可靠性 | 损坏库/并发写/重启恢复/取消清理 | 损坏库备份、并发写 900 条、运行+消息恢复全绿；取消清理待真实 CLI 回归；终端 killpg 测试通过 | 🚫 部分（TC-80/81/82/99/100 ✅；TC-95 待回归） |
| NFR-5 可维护性与质量 | fmt/clippy/tsc/eslint/覆盖率 | fmt、clippy、tsc、eslint 全 0；覆盖率未测（缺 cargo-llvm-cov） | 🚫 部分（TC-87） |
| NFR-6 兼容容错 | 解析器喂损坏/未知事件 | claude/codex 损坏与未知事件测试通过 | ✅ 通过（TC-83） |
| NFR-7 国际化 | i18n 扫描脚本 + 键集合一致性 | 退出码 0 + fixture 检出；键集合相等 | ✅ 通过（TC-88） |
| NFR-8 可用性 | 快捷键表 + 三态组件 | hotkeys 表/匹配器 7 个测试通过；⌘K/⌘./⌘` 已接线 | ✅ 通过（TC-89/109；界面人工走查列 BLOCKED） |

## 8. 收敛核对（交付前自检）

- [x] 任务清单（03-tasks.md）核心任务已勾选（34/45；T9 夹具录制、T43 perf 冷启动、T44 lessons、T45 覆盖率等剩余项见说明）
- [x] 需求覆盖矩阵（04-test-cases.md）全部需求有用例，无缺口（95+15 条）
- [ ] NFR 全部验证（NFR-1/2/3/4/5 仍有 BLOCKED 项待人工处置）
- [ ] 无未处理的 BLOCKED 用例（32 条待用户处置）
- [ ] 00-constitution.md 质量底线：核心模块覆盖率 ≥70%（未测量）

## 9. 遗留问题与说明

- **未关闭缺陷**：仅 BUG-01（取消看门狗已修复，待真实 CLI 端到端回归；对应 TC-12/95 记 BLOCKED）。
- **BLOCKED 32 条**：UI 人工走查 14、Windows 实机 2、真实 CLI/CI/抓包/覆盖率/冷启动等 16；待检查点 2 由用户逐项走查或明确接受未验证范围。
- **缺陷关闭回填复现用例**：第 1~3 轮共新增 TC-96～TC-110（15 条），均在 04 变更记录登记并与 BUG 双向引用。
- **未测量项**：代码行覆盖率（无 cargo-llvm-cov）；冷启动耗时（需桌面会话）。
- **说明**：Stage 4 未进行真实 GUI 手工走查与真实 CLI 端到端运行；相关用例统一记 BLOCKED 并列入验收清单，不以静态阅读推断通过。

## 10. 产出物自检

- [x] 冻结用例全部执行（95 条逐条给出结果）+ 回填用例 15 条执行；本环境无法验证的标注 BLOCKED + 原因/解除条件
- [x] 无法执行的用例一律记为 🚫 BLOCKED 并填入第 4 节，没有“推断通过”
- [x] 构建/Lint/静态检查结果行已填（fmt/clippy/tsc/eslint/build/perf-smoke 全 0）
- [x] 每条 NFR 已验证或标注未验证原因
- [x] 缺陷每轮回填了根因/修复策略；趋势表显示收敛（18→10→0）
- [x] 每个已关闭缺陷都回填了复现用例（BUG ↔ TC 双向引用，04 变更记录已登记）
- [x] 报告结论与用例执行结果一致（已执行全绿但仍有 32 条未处置 BLOCKED，未写“可交付”）

## 11. 阶段 4 收尾增量记录（2027-01-01）

> 第 3 轮报告（§1–§10）为历史快照。其后完成了 UI 重设计、多项交互/功能补齐与缺陷修复，以及应用内更新器接入；本节记录增量验证结果。

### 11.1 新增缺陷与修复

| 编号 | 现象 | 根因 | 修复 | 复现/回归测试 |
|------|------|------|------|----------------|
| BUG-15 | 文件树点击文件打开不了、界面无变化 | `openFile` 只更新 tabs/activePath，未把 `centerMode` 切到 `editor`，界面停留在聊天页 | 新开/重复点击已有标签均切 `centerMode: "editor"` | `src/stores/app-store.test.ts`（3 例） |
| BUG-16 | Codex 可用但 SpecPilot 显示未登录（CC Switch 自定义供应商） | `codex login status` 只查 ChatGPT 登录态；CC Switch 在 `~/.codex/config.toml` 写自定义 provider + bearer token，无 `auth.json` | 解析 `CODEX_HOME/~/.codex/config.toml`：`experimental_bearer_token` / `env_key` / `requires_openai_auth=false` 判可用；`OPENAI_API_KEY` 兜底；CLI 已登录优先 | `agent::login` 6 例 + `cmd::agents` 1 例 |
| BUG-17 | GUI 启动时 Codex CLI 探测失败 | GUI 进程 PATH 缺少 `/opt/homebrew/bin`，npm 版 codex 脚本 `#!/usr/bin/env node` 找不到 node | `platform/env.rs` PATH 补齐 + `cli_find` 使用补齐后 PATH | Rust 单测；本机实机验证 |
| BUG-18 | 真实 Claude CLI（2.1.358）无法启动对话：退出报 `--print, --output-format=stream-json requires --verbose` | `agent/spawn.rs::claude_args` 未传 `--verbose` | 增加 `--verbose` 参数 | `agent::spawn` 参数单测；真实夹具录制成功（claude/*.jsonl） |
| BUG-19 | 真实 Codex CLI（0.180.0）续聊失败：`exec resume` 报 `unexpected argument '--sandbox'` | `codex_args` 在 resume 路径仍追加 `-C` 与 `--sandbox`，该子命令不支持 | resume 路径不传 `-C`，沙箱改用 `-c sandbox_mode="workspace-write"` | `agent::spawn::codex_new_and_resume_args`；真实 `codex/resume.jsonl` 录制成功 |
| BUG-20 | Claude 未登录场景被解析为 `Completed` 而非 `Error{AGENT_NOT_LOGGED_IN}`；Codex `turn.started/turn.completed` 被记为 Unknown | 真实 CLI 未登录时 `subtype=success` 但 `is_error=true` + `result="Not logged in…"`；turn 标记未列入忽略 | `claude.rs` success 分支前判定 `is_error`/鉴权文本；`codex.rs` 忽略 turn 标记 | 单测回归 + `tests/fixtures.rs::parse_all_fixtures` 真实夹具 |
| BUG-21 | Windows CI `Rust clippy` 失败：`FIXED_CANDIDATES_UNIX` never used（dead_code） | 该常量只在 `#[cfg(not(windows))]` 分支使用 | 常量加 `#[cfg(not(windows))]` | Windows CI 实跑（`run 53134023682` 全绿） |
| BUG-22 | Windows CI `Rust 单测` 3 项失败：`same_path` 未折叠 `..`；gitx 两个测试期望 LF 但 Windows runner `core.autocrlf=true` 输出 CRLF | `same_path` Windows 分支只做分隔符/盘符规范化；测试仓库未禁用 autocrlf | `same_path` 先 `normalize_lexical` 再 Windows 规范化并忽略大小写；gitx 测试仓库 `core.autocrlf=false` | Windows CI 实跑 + macOS 本地测试通过 |
| BUG-23 | 脱敏正则漏遮带环境前缀的键值（如 `OPENAI_API_KEY=sk-proj-...`） | `redact.rs` kv 模式以 `\b` 开头，`OPENAI_` 的 `_` 与 `A` 均属词字符导致 `API_KEY=` 不匹配 | 去掉前导 `\b`（保留 `API_KEY=` 后缀匹配，输出 `OPENAI_API_KEY=***`） | `redact::masks_bearer_and_key_values` + `logging::redacts_before_env_debug_output` |

### 11.2 功能/交互增量（人工验收项，检查点 2 走查）

- 自绘标题栏（Mac 仅图标 + 主题切换镜像红绿灯；Windows 图标 + 主题切换 + 自绘窗口控制）、纸飞机图标（`mark.svg` 唯一矢量源导出 PNG/ICO/ICNS）
- 6 套主题配色预设 + 深浅切换 + 主题切换按钮；设置弹窗拖拽、固定宽高、单列滚动 + scroll-spy 导航、语言切换、更新分区、关于页（GitHub/Gitee/邮箱/第三方许可）
- 三栏圆角卡片布局 + 可拖拽分隔条 + 左右侧栏显隐（持久化）；四个中心页签分色背景与右键菜单（新建会话/保存关闭文件/多终端/刷新运行）；多终端标签
- 文件树目录层级折叠展开（持久化、过滤自动展开）；快捷键帮助弹窗（`Mod+/` 或标题栏键盘按钮）
- 应用内更新：设置 → 更新开关/检查/状态/当前版本；`update://status` / `update://save-request` 事件；签名发版构建与 `latest.json` 生成

### 11.3 本机自动验证结果

| 项目 | 结果 |
|------|------|
| Rust `cargo test` | 158 lib passed + 3 fixtures 集成 passed / 0 failed / 1 ignored |
| Rust fmt / clippy | `cargo fmt --check` 0；`cargo clippy --all-targets -- -D warnings` 0（Rust 1.101.0 复现并修复 `needless_range_loop`） |
| 前端 vitest | 13 文件 / 49 用例全过（新增 layout/tree/terminal-store/update-store/app-store/hotkeys 用例） |
| 代码覆盖率（T45/TC-87） | 前端 `npx vitest run --coverage` 生成报告（`src/lib` 行覆盖 86.97%）；Rust `cargo llvm-cov --summary-only` 核心模块行覆盖均 ≥70%（pipeline/engine 89.66%、gate/evaluate 90.46%、agent/claude 93.38%、agent/codex 81.10%、agent/login 91.28%、skill 77.30%、gitx 89.09%、platform/paths 93.44%、store 95.78%、redact 100%；全仓合计 61.81%） |
| 冷启动（TC-84/T43） | `node scripts/perf-smoke.mjs`：`cold_start_ms=985`（wall 1656ms，预算 3000ms）PASS；`tree_10k_ms=32` PASS；`stream_latency=PASS` |
| 真实 CLI 夹具（T9） | `src-tauri/tests/fixtures/{claude,codex}/*.jsonl` + `manifest.json` 入库；`tests/fixtures.rs` 3 项通过；录制中发现并修复 BUG-18～20 |
| 静态检查 | `npx tsc --noEmit` 0；`npx eslint .` 0；`node scripts/check-i18n.mjs --fixture` 0 |
| 构建 | `npm run build` 0；`npm run dist:tauri:mac:signed` 0（版本 0.0.1：app 21.83 MiB、dmg 7.59 MiB、`SpecPilot.app.tar.gz` 7.80 MiB + `.sig`） |
| 签名/元数据 | 公钥与 `~/.tauri/specpilot-updater.key.pub` 一致；`scripts/make-tauri-latest.mjs` 生成 `latest.json` 验证通过；`extract-release-notes.mjs --strict` 在 `[Unreleased]` 未转正前按预期失败（发版前转正） |
| GitHub Actions CI | `run 53134023682`（commit `1782378` 之后）：**macOS-latest ✓ + Windows-latest ✓ 全绿**（lint/typecheck/vitest、i18n、Rust fmt/clippy/test、前端构建） |
| 发布链路 | `.github/workflows/release.yml` YAML 解析通过；未打 tag、未发布（按用户要求不发布版本） |

### 11.4 仍未验证 / 已补验证

- 已补：冷启动实测（TC-84：985ms PASS）、代码覆盖率（TC-87 核心模块 ≥70%）、真实 CLI 夹具录制与解析（T9，含 3 个真实 CLI 缺陷修复）、双平台 CI 矩阵全绿（T3/T45）
- 仍需检查点 2 人工处置：
  - GUI 人工走查旧 BLOCKED + 本节新增交互项（需用户实机走查）
  - 真实 Claude / Codex CLI 应用内端到端（含取消看门狗回归 TC-12/95；录制夹具时已验证 CLI 参数与解析）
  - Windows 实机（TC-08/91、VA-15 脚本 `scripts/va15-sandbox-check.ps1`、签名构建）
  - 发布链路未实际运行（无 tag/Release）；更新端点在新版本发布前 404，属预期
