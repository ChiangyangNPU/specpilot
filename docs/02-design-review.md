# 技术设计评审 —— SpecPilot 02-design.md（阶段 2 对抗式评审）

> 评审输入：`docs/01-srs.md`（冻结基线）与 `docs/02-design.md`（1930 行）。证据列中 `L###` 指设计文档行号，`srs L###` 指需求文档行号。外部事实已核实：`claude --help`（2.1.358）、`codex exec --help`（0.180.0）、docs.rs process-wrap 11.1.0、crates.io portable-pty 0.9.0。评审日期 2027-01-01。

## 1. 评审概要

设计整体骨架正确：纯函数状态机 + Effect、引擎持有轮次、显式跳过记录、运行期 Skill 快照、进程树经 process-wrap Job Object（CREATE_SUSPENDED 已核实）、prompt 走 stdin——这些不要动。主要问题集中在四处：(1) **两条 Must 级 AC 的落点做不到 AC 说的结果**——worktree 分支从未提交所以"合并到主分支"必然空转，G1-5 的章节定位让"假设表非空"门禁在真实模板下永不触发；(2) **对 SRS 字面承诺的静默放宽或加严**（diff 改成对索引、Skill 结构校验远严于 AC-7.5、文件树额外隐藏目录）；(3) **"隔离"与"不保存凭证"两处安全承诺言过其实**（codex 读取不受限、Agent 原始输出未脱敏落盘、模板引擎无路径边界）；(4) **故障路径缺口**（命令阶段不可取消、对话崩溃后永久"思考中"、SQLite 无连接策略、并行运行互相覆盖 tag）。跨平台上，代理环境变量被白名单剥掉、`.cmd` 传 JSON 参数两条会在目标用户环境里直接出故障。

### 统计

| 严重度 | 数量 |
|--------|------|
| P0 | 2 |
| P1 | 21 |
| P2 | 17 |
| 合计 | 40 |

| 类别 | P0 | P1 | P2 | 小计 |
|------|----|----|----|----|
| AC 偏离 | 2 | 2 | 1 | 5 |
| 覆盖缺口 | 0 | 1 | 2 | 3 |
| 接口矛盾 | 0 | 3 | 6 | 9 |
| 时序漏洞 | 0 | 6 | 1 | 7 |
| 跨平台 | 0 | 4 | 0 | 4 |
| 安全 | 0 | 3 | 0 | 3 |
| 过度设计 | 0 | 1 | 2 | 3 |
| 可测试性 | 0 | 1 | 3 | 4 |
| 文档结构 | 0 | 0 | 2 | 2 |

### 评审清单逐项结论

| 清单项 | 结论 |
|--------|------|
| 1 AC 逐条符合性 | 67 条在附录 A 均有落点；与 AC 字面冲突 5 处（P0-1、P0-2、P1-12、P1-13、P2-4）；落点做不到 AC 结果 6 处（P1-1、P1-3、P1-16、P1-17、P2-6、P2-7） |
| 2 一致性 | 设计内部接口矛盾 9 处（见清单）；SRS 内部矛盾 3 处，设计选边但只登记了 1 处（D4），AC-9.3"一条回边"与 4.3"每阶段可选"、运行状态表无"等待澄清"未登记（P2-14） |
| 3 SRS 边界 | 越界 1 处（`next` 任意跳转，P1-20）；漏做 2 处（worktree 提交 P0-1、BLOCKED 补跑入口 P2-6） |
| 4 时序与故障 | 取消 2 条路径无人处理（P1-2）、对话崩溃不收敛（P1-3）、SQLite 写竞争（P1-4）、并行 tag 互覆（P1-11）、context_dir 重入丢产物（P1-18）、检查点期间产物可编辑（P2-11） |
| 5 跨平台 | 代理变量被剥（P1-5）、`.cmd` 传 JSON（P1-8）、Windows 路径规范化缺失（P1-21）、沙箱假设无 Windows 分支（P1-19）；编码问题 VA-14 已覆盖 |
| 6 安全 | 模板引擎无路径边界（P1-10）、原始输出未脱敏落盘（P1-9）、context_dir 隔离言过其实（P1-6） |
| 7 过度设计 | lite 流程路径、未用模板变量、`next`、`.pipeline-state.json` 镜像；第 4 节应拆出契约附录（P2-12） |
| 8 可测试性 | DTO 与枚举值未定义（P1-15）；无法自动化的 AC：2.4、3.1（界面部分）、4.2、4.7、6.2、8.5、8.11（面板）、10.4、12.2、12.3，AC-8.13 对齐测试在 CI 永不执行（P2-13） |
| 9 待验证假设 | 证伪即推翻设计的：VA-1、VA-2、VA-11（均无兜底）；缺失的推翻级 VA：跨 cwd 续聊（P1-7）、Windows 沙箱（P1-19）；其余证伪只微调 |

## 2. 发现清单

严重度：**P0** 不修就会做错需求或埋下必然故障；**P1** 显著影响质量/可维护性/跨平台，应在编码前修；**P2** 建议。

### P0

| 编号 | 严重度 | 类别 | 证据 | 问题 | 建议修订 |
|------|--------|------|------|------|----------|
| P0-1 | P0 | AC 偏离 | L979（`worktree add -b … HEAD`）、L981、L982（`git_merge_ff`）、L1253；srs L384（AC-5.5）、L414（AC-10.2） | worktree 分支自创建后**没有任何提交步骤**：所有阶段产物只是 worktree 目录里的未提交文件，`git merge --ff-only workbench/<id>` 必然返回 "Already up to date"（退出码 0），设计按成功报 `merged`，主工作区却什么都没拿到；并行运行的交付物被搁浅在 app_data。AC-5.5 的 ff 合并与 AC-10.2 的隔离并行端到端断裂。 | 4.8 增加引擎持有的"快照提交"：worktree 运行在每个 agent 阶段 Passed 后（至少在 `final` 通过后、合并前）执行 `git add -A && git commit`（无变更跳过）；`git_merge_ff` 先检查 `git rev-list --count HEAD..branch`，为 0 时返回新错误码 `GIT_NOTHING_TO_MERGE` 并提示；4.6.3 增加 `commit` command 阶段（`when = git_repo`、`cwd = worktree`、`continue_on_fail`）。 |
| P0-2 | P0 | AC 偏离 | L734（`extract_section`：第一个含关键词的 `##` 标题起到下一个 `## ` 止）、L774（G1-5 "标题含'假设'的章节中至少 1 行表格数据行"）、L678（cp1 摘要 `#假设`）；srs L522–538（`## 7. 待确认问题与默认假设` 之下同时含 7.1 与 7.2 两张表）、L395（AC-8.2） | G1-5 用关键词"假设"定位，在本仓库模板下命中的是 `## 7. 待确认问题与默认假设`，区间包含 7.1 待确认表——只要 7.1 非空，7.2 假设表为空也判通过，AC-8.2 "假设表非空"的门禁**永不触发**；反例夹具若只清空 7.2，测试照样绿。CP1 的"按默认值处理的假设"摘要块同理会混入 7.1 表。 | G1-5 与 cp1 摘要改用 `###` 级关键词"已按默认值处理"（模板原文），`extract_section` 增加 `level` 参数；反例夹具改为"7.1 有行、7.2 为空"；对齐测试补一例用真实 SRS 清空 7.2。 |

### P1

| 编号 | 严重度 | 类别 | 证据 | 问题 | 建议修订 |
|------|--------|------|------|------|----------|
| P1-1 | P1 | 接口矛盾 | L456、L488（`result.subtype≠success` → Error）、L490、L519–520、L524、L1116（`emit Stopped`）；srs L361、L367、L369 | 终止事件语义未定：(a) 鉴权失败由 `parse_line` 产出一个 Error，进程非 0 退出时 `map_exit` 再产出一个 → 同一回合两张错误卡；(b) 5.1 时序图 emit `Stopped`，但 4.3.2 `AgentEvent` 无此变体，"已停止"气泡没有事件依据；(c) "未登录"只靠 stderr 含 `login`/`auth` 子串，而 `-p` 模式下鉴权错误更可能以 `result.subtype=error` 走 stdout，stderr 规则永不触发，AC-2.2 的"未登录"卡退化为通用失败。 | 4.3.2 增加 `Stopped` 变体（或规定取消映射为 `Error{code: CANCELLED, fatal: true}`）；4.3.5 写出 `map_exit` 优先级表：已有 Error 时只允许升级错误码（`AGENT_TURN_FAILED → AGENT_NOT_LOGGED_IN`），否则返回 None；未登录判定同时匹配 `result` 行的 `subtype`/`is_error` 与 stderr，模式表作为可测试常量。 |
| P1-2 | P1 | 时序漏洞 | L582–583（Effect 只有 `StopAgent`）、L1011、L1519–1524（无 `Queued → Cancelled`）；srs L415 | 取消只覆盖 agent 会话：command 阶段运行中（最长 600s）取消运行没有对应 Effect，命令继续跑完；排队中的运行无法取消。AC-10.3 "被取消运行的进程被清理"在这两条路径上不成立。 | Effect 增加 `StopCommand(stage_id)`，CommandRunner 的进程句柄登记到 RunActor；7.1 补 `Queued --> Cancelled`；调度单测增加"取消排队中运行"与"取消命令阶段运行"。 |
| P1-3 | P1 | 时序漏洞 | L1425（`chat_messages.status` 含 pending/streaming）、L699（恢复只处理 runs）；srs L494（NFR-4） | 崩溃或退出时处于 pending/streaming 的对话消息永不收敛：重启后气泡永久"思考中"。NFR-4 "重启后恢复会话与运行状态"的会话一半没有设计。 | `recover_interrupted_runs` 旁增加 `recover_interrupted_messages`：启动时把 pending/streaming 置为 error（码 `INTERRUPTED`）；4.3.1 明确 chat 事件落库时机（建议 delta 仅内存批处理，回合结束一次落库）。 |
| P1-4 | P1 | 时序漏洞 | L13（"同步 API + spawn_blocking 足够"，无连接策略）、L975（默认 3 并行）、L598、L961（拉取"删旧 + rename"）与 L967（`pin_for_run` 复制检出目录）无互斥 | SQLite 访问策略缺失：rusqlite `Connection` 非 Sync，多个 RunActor + chat + UI 经 spawn_blocking 写 `run_events`/`command_runs`/`chat_events`，rusqlite 默认 `busy_timeout=0`，并行下必然 `SQLITE_BUSY`。另：拉取替换目录的窗口内启动运行会拷到半成品快照；崩溃遗留 `.tmp-<时间戳>` 无清理。 | 6.3 增加：单一 DB 线程持有 Connection（mpsc 串行）或 `Mutex<Connection>` + `busy_timeout=5000`；所有"先落库再发事件"的写入经该线程；补"3 个 RunActor 并发写 1000 条 run_events 无错误"单测。`pull_skill` 与 `pin_for_run` 共用互斥锁，启动时清理 `.tmp-*`。 |
| P1-5 | P1 | 跨平台 | L522（EnvPolicy 白名单）、L963（git 用同一策略）、L539（`npm config get prefix`） | 白名单不含 `HTTP_PROXY/HTTPS_PROXY/NO_PROXY/ALL_PROXY`（及 `TMPDIR`、`USER`、`LOGNAME`，Windows 的 `windir`、`ProgramData`、`ProgramFiles*`）：代理后用户的 claude/codex 连不上 API、`git clone` 拉不下来 Skill，且症状表现为"未登录/拉取失败"难以排查。目标用户（zh-CN、Gitee 优先）代理比例高。 | 4.3.5 白名单增加 `*_PROXY`/`NO_PROXY`（大小写不敏感）、`TMPDIR`、`USER`、`LOGNAME`、`windir`、`ProgramData`、`ProgramFiles*`、`OS`、`NUMBER_OF_PROCESSORS`；脱敏层对代理 URL 中的 userinfo 脱敏；单测断言代理变量透传。 |
| P1-6 | P1 | 安全 | L533（"codex 已是 workspace-write"）、L639（"评审与冻结会话因此接触不到源码"）、L630（`dir_listing` "Agent 只能看到这些"的证据）；claude `--help` 对 `--restricted` 的说明："ignores user, project and local settings files" | context_dir 隔离对 codex 不成立：codex sandbox 只限制写，读取不受限，评审/冻结会话仍可读全盘源码；claude `--restricted` 限制文件工具，但同时忽略用户 settings.json（apiKeyHelper、BASE_URL 等非沙箱配置）→ 第三方网关用户在隔离阶段鉴权失败。设计把"输入清单隔离"写成了"访问隔离"。 | 4.4.3 隔离表如实描述："保证的是工作台注入的输入只有清单文件（AC-8.5/8.6 字面）；codex 读取不受限；claude 文件工具受限但 settings 被忽略"；codex 评审阶段改用 `--sandbox read-only`（产出经 stdout 状态块由引擎落盘）；VA 增加 `--restricted` 下鉴权来源验证。 |
| P1-7 | P1 | 覆盖缺口 | L933（test：`reuse:freeze` / project）、L639（freeze 在 context_dir）、L700（只有中断续跑有 `session_recreated` 兜底）；srs L436（S6 = 会话 T 续） | 跨 cwd 续聊未被列为 VA：freeze 会话在 `<app_data>/…/ctx/freeze-N/` 创建，test 阶段要在项目根 resume 同一 CLI 会话。claude 会话按 cwd 归档，跨目录 `--resume` 可能找不到；若证伪，X3 跨隔离模式的 `reuse` 整体不成立，SRS 4.2 "会话 T（续）"无法兑现。 | 11.2 增加 VA-15"claude/codex 跨 cwd resume"；4.4.2 规定所有 resume 点失败一律走 `session_recreated`（把 4.4.10 的兜底推广）；备选：freeze 改 project 模式 + 仅提示词级输入隔离。 |
| P1-8 | P1 | 跨平台 | L530（`--settings {"sandbox":{…}}` 作为 argv）、L541（`.cmd` 经 std 批处理转义）；claude `--help`：`-p` 模式 "Settings files that fail validation are silently ignored in this mode"；srs L363（AC-2.4） | Windows 上 `claude.cmd`（npm shim）经 cmd.exe `%*` 二次展开，含 `"`、`{`、`:` 的 JSON 参数极易被改写；改写后的 settings 在 `-p` 模式被静默忽略 → 沙箱设置丢失而 VA-1 在 Windows 上"通过"。 | 4.3.6 改为 `--settings <file>`（`--help` 确认接受 `<file-or-json>`）：工作台把 JSON 写到 `<app_data>/agents/<id>/settings.json` 再传路径；VA-7 增加"经 `.cmd` 传 JSON 文件路径"用例；NFR-3 允许写入范围补上该路径。 |
| P1-9 | P1 | 安全 | L520（stderr 仅写日志文件）、L1476（Agent 原始输出写 `logs/`）、L1603（脱敏只挂 tracing 层）、L1430（`event_json` 落库） | Agent 原始 stdout/stderr 与工具输出**未经脱敏落盘**：Agent 执行 `env`、`cat ~/.claude/.credentials.json`、打印 token 的命令，输出会原样进入 `<app_data>/runs/*/logs/` 与 `chat_events.event_json`，违反 NFR-3 "不保存凭证"；脱敏层不覆盖这些 sink。 | 8.3 规定所有落盘 sink 共用同一 `Redactor`，至少覆盖 `sk-ant-`、`sk-`、`ghp_`、`Bearer `、`ANTHROPIC_API_KEY=`、`OPENAI_API_KEY=` 模式；`ToolCallEnd.output`/`Unknown.raw` 入库前过 Redactor；补脱敏单测夹具。 |
| P1-10 | P1 | 安全 | L947（`{{input:<rel>}}` 全文内联）、L946（`{{skill:<rel>}}`）、L909（校验只查"列于 inputs"）、L639（inputs 拷入隔离目录）、L1067（链接经 opener）；8.3 L1605 的边界只覆盖 `read_file/write_file` | 模板引擎的文件读取没有路径边界：自定义 TOML 写 `{{input:../../.ssh/id_rsa}}` 或 `{{skill:../../../..}}` 即可把项目外文件内联进提示词发给模型；opener 插件未限定 scheme，Agent 输出中的 `file:`/自定义协议链接可被点击。 | 4.6.2 校验增加 `PATH_OUTSIDE_PROJECT`（`{{input:}}` 经 `resolve_in_root`，`{{skill:}}` 经快照目录边界）；4.4.3 拷贝前同样校验；10 的 `capabilities/default.json` 把 opener scope 限定为 `http(s)://`；补越界单测。 |
| P1-11 | P1 | 时序漏洞 | L923、L937（`git tag -f …-{{run.date}}`）、L940（`-f` 的理由）、L978（同项目并行）；srs L103（UC-6 后置条件）、L404 | tag 名只含日期且 `-f` 强制覆盖：tag 是仓库级共享引用、不分 worktree，同日两次运行或同项目两个并行运行会互相把 `srs-baseline-<日期>`/`delivered-<日期>` 移到对方提交，先确认的运行其"冻结基线"被悄悄移走。另：tag 打在 HEAD 上而 `docs/` 产物从未提交，tag 并不包含被冻结的 SRS。 | tag 名加 run id（`srs-baseline-<date>-<runId>`，去 `-f`，存在即记录跳过）——需作为 SRS 澄清写入变更记录；4.4.7 明确 tag 语义是"冻结时刻的 HEAD 标记"，或先提交 `docs/` 再打 tag（复用 P0-1 的快照提交）。 |
| P1-12 | P1 | AC 偏离 | L1032（`git diff --no-color -- <path>`）、L1034（`git restore -- <path>`）、L1283；srs L381（"与 HEAD 的统一 diff"）、L382（"恢复为 HEAD 内容"） | `git diff <path>` 比较的是工作区与索引，`git restore` 从索引恢复：已 `git add` 的文件 diff 为空、"放弃更改"后仍保留暂存内容，与 AC-5.2/5.3 字面的 HEAD 不符。 | 4.9.4 改为 `git diff HEAD --no-color -- <path>` 与 `git restore --source=HEAD --staged --worktree -- <path>`；git 封装单测增加"已暂存文件"夹具。 |
| P1-13 | P1 | AC 偏离 | L964（结构校验要求 01～06 模板 + coding-checklist + lite-spec-template）、L968；srs L392（AC-7.5 仅要求 `SKILL.md`）、L13（核心问题 3：skill 更新不应迫使工具发版） | 拉取与本地目录的结构校验把 skill 仓库的文件清单硬编码进应用：模板改名、新增 07 模板、lite 模板缺失都会让整个 Skill 不可用（`SKILL_INVALID_DIR`）；而流水线真正依赖的文件已在 4.6.2 由 `VARS_MISSING` 按需校验。比 AC-7.5 更严，且重新制造了"skill 一更新工具就坏"的耦合。 | 4.7 结构校验只保留 AC-7.5 的 `SKILL.md`；模板存在性交给 4.6.2 的 `{{skill:}}` 校验与 `list_pipelines` 的 `valid` 标记；`lite-spec-template.md` 从校验移除。 |
| P1-14 | P1 | 接口矛盾 | L770–814（`Problem.message` 为中文字面量）、L591、L654、L659、L1013（`"未执行命令（项目未配置）"`）与 L1571（"后端只返回错误码与参数，不返回中文"）；srs L497（NFR-7） | 后端大量中文硬编码并落库显示（门禁问题文案、`skipped_reason`、Skipped 原因、跳过理由），与设计自己的 NFR-7 规则和 `check-i18n.mjs`（只扫 JSX）矛盾：这些字符串不在 i18n 树里，en-US 结构性扩展失效；冻结用例只能对中文串做字符串断言。唯一合理的中文写回是 `mark_blocked_accepted` 的报告文本（L694，属文档内容）。 | `Problem` 改为 `{code, params}`（如 `MISSING_FILE{path}`），`skipped_reason` 改为枚举码 + params，前端 `t('gate.<code>', params)` 渲染；GF-7 改为精确匹配引擎自己写入的格式，或与 `blocked_acceptances` 表交叉核对；只有写回 06 报告的文本保留中文并标注例外。 |
| P1-15 | P1 | 可测试性 | L1648（`AgentStatus` 无 `login` 枚举值）、L1661、L1670（`StartRunRequest` 未列表）、L1705–1706（`RunDto`/`StageDto` 未定义字段）、L1681、L1683、L1693、L1688（GitStatus 条目名 `FileChange` 与 `AgentEvent::FileChange` 撞名） | 第 9 节只给了 DTO 名字。阶段 4 要"仅凭 SRS + 设计"写断言，但 login 状态值、RunDto/StageDto/GateResultDto/CommandRunDto 字段、StartRunRequest 结构都没有定义。 | 9.2 后增加 9.2.1"DTO 定义"：逐个给出 TS interface（与 L668 `CheckpointPayload` 同等粒度），明确 `login: 'yes' / 'no' / 'unknown'`、`RunStatus` 序列化字符串、`StartRunRequest` 全字段；GitStatus 条目改名 `GitChange`。 |
| P1-16 | P1 | 接口矛盾 | L1875（AC-3.6 落点 `read_command_output`）、L1682（按 `commandId` 读 `cmd-<id>.log`）、L1465、L1476（Agent 原始输出只给了目录） | "查看日志"链路断裂：对话没有 runId/commandId，Agent 的 stdout/stderr 日志文件名未定义，`read_command_output` 读不到；运行内 agent 阶段的原始输出同样无命令可读。AC-3.6 的"查看日志"只有错误卡没有落点。 | 6.2 规定 Agent 回合日志路径 `<app_data>/<runs 或 chat>/<id>/logs/agent-<messageId 或 stageId>-<attempt>.log`；9.2 新增 `read_agent_log(ref, offset)`；ErrorCard 按来源选命令。 |
| P1-17 | P1 | 时序漏洞 | L655（无状态块且产物缺失 → Failed → on_fail）、L663（澄清只走 NEED_INPUT）；srs L395（AC-8.2）、L293 | 澄清检测只有状态块一条路：Agent 以自然语言提问并正常退出（LLM 常见行为）会被判 Failed("未找到状态块且产物缺失")，消耗门禁修复次数（上限 2）而非澄清轮次，两次即 NeedsAttention；AC-8.2 的"≤2 轮澄清"在真实模型行为下经常触发不了。 | 4.4.4 兜底细分为三分支：产物齐 → DONE；产物缺且文本含问句或 `Q:` 行 → 视为 NEED_INPUT（`end_status = fallback_need_input`，计入澄清轮次）；否则 Failed。7.3 写明"首次因无状态块失败不计入 on_fail 轮次"。 |
| P1-18 | P1 | 时序漏洞 | L639（`ctx/<stageId>-<attempt>/`）、L927（`freeze(2, pause)`）、L685 | context_dir 按尝试计数建目录：freeze 门禁失败回传时 attempt+1 → 全新空目录，续同一会话 T 却看不到上一轮已写的 04 文件，"修复"变成"重写"。 | 隔离目录按 (run, stage) 固定为 `ctx/<stageId>/`；重入时覆盖刷新 inputs、保留 outputs，InputManifest 记录 attempt。 |
| P1-19 | P1 | 跨平台 | L1810–1811（VA-1/VA-2 验证方法只写本机）、L530；srs L505（Windows 沙箱需实机）、L543（7.2-2 "越界请求拒绝并记录"） | "工作区内自动"档的两个沙箱假设只有 macOS 验证路径；claude 沙箱在 Windows 的可用性、codex Windows 沙箱的一次性配置都没有设计分支。若 Windows 上不可用，该档在 Windows 上等于"Bash 全放行、无沙箱"，SRS 7.2-2 在一半平台上不成立。 | 11.2 增加 VA-16"Windows 上两家沙箱可用性与一次性提权"；4.3.6 增加 Windows 降级列：沙箱不可用时参数改为 `--disallowedTools Bash` 或提示切"完全自动"，设置页显示"此平台无写沙箱"；参数生成单测按平台分表。 |
| P1-20 | P1 | 过度设计 | L559–560（`next` 指向任意阶段）、L597（Passed → next）、L911（环检查）；srs L515（不做 DAG，只做线性 + 修复回边）、L446 | X2 的 `next` 允许任意阶段跳转，加上每阶段 on_fail 与 `when`，引擎已是通用图解释器，越过 SRS 第 6 节"不做 DAG"边界；内置定义只需要 fix → build 一条"通过后回边"。 | 收窄：`next` 只允许指向序列中更早的阶段（回归重入），校验码 `INVALID_NEXT_FORWARD`；或改名 `on_pass` 与 on_fail 对称；11.1 X2 登记为 SRS 4.3 契约澄清。 |
| P1-21 | P1 | 跨平台 | L1398（只写"macOS 解析符号链接"）、L1605（`canonicalize` + `starts_with`） | Windows 路径规范未定义：`canonicalize` 返回 `\\?\C:\…`（UNC 为 `\\?\UNC\…`），`starts_with` 按字节比较且大小写敏感 → `C:\Users` 与 `c:\users` 被判越界或注册成两个项目；`\\?\` 前缀传给 git/cmd/claude 可能出错。 | `platform::paths` 增加：Windows 去 `\\?\` 前缀（`dunce::canonicalize` 或手工剥离）；比较用大小写折叠；`projects.path` 规范化规则分平台写明；补 UNC/盘符大小写单测（`#[cfg(windows)]`）。 |

### P2

| 编号 | 严重度 | 类别 | 证据 | 问题 | 建议修订 |
|------|--------|------|------|------|----------|
| P2-1 | P2 | 接口矛盾 | L580–581（`RunCommand` 无 `AcceptBlocked`）、L679（cp2 action kind `accept_blocked`）、L694 与 L1678（独立 command `accept_blocked`） | 同一动作两个入口：CheckpointPayload.actions 含 `accept_blocked`，又有独立 command；`RunCommand` 枚举没有对应变体，`transition` 如何处理不明。 | 二选一：删独立 command，走 `resolve_checkpoint(runId, 'accept_blocked')`；或在 `RunCommand` 增加 `AcceptBlocked` 并说明该 action 的 `enabled` 规则。 |
| P2-2 | P2 | 接口矛盾 | L903–912（10 个校验错误码）、L1622–1634（9.1 总表无 `DUPLICATE_STAGE_ID` 等） | 4.6.2 的校验错误码未进入 9.1 总表，前端 `t('error.<code>')` 键集合不完整，i18n 完整性单测会漏。 | 9.1 补齐校验码，或标注"校验码见 4.6.2"并让 i18n 键完整性单测覆盖两处。 |
| P2-3 | P2 | 接口矛盾 | L1554（"被 on_fail 指向的阶段评估失败时 +1"）、L597（失败阶段自身的边 +1）、L1440（`edge_key` 未定义构成） | 7.3 措辞把计数归到"被指向的阶段"，与 4.4.2 矛盾；design 同时有自环 `design(2)` 与 `review → design` 两条边，`edge_key` 规则未定义。 | 统一为"拥有该 on_fail 的阶段失败时 +1"，定义 `edge_key = "<from>-><target>"`。 |
| P2-4 | P2 | AC 偏离 | L990（硬编码排除 `target`/`dist`/`build`）；srs L372（只要求 `node_modules` 与 `.git` 默认隐藏） | 文件树额外硬编码隐藏三个目录，SRS 未授权；`build/` 在很多仓库是源码目录。 | 删除硬编码集合，只保留 `.git`/`node_modules`；其余交给 .gitignore 与"显示隐藏文件"。 |
| P2-5 | P2 | 可测试性 | L991（结构性变更后重遍，预算 1.2s）、L1000（200ms 合并 → 增量更新）、L1579；srs L378（1 秒内出现在文件树） | AC-4.7 的 1s 与重遍历预算 1.2s 冲突，只有"前端按事件增量插入"才满足，但增量插入不经过 .gitignore 过滤；设计没有说明增量与重遍历的仲裁。 | 4.9.2 明确：增量插入立即执行（满足 1s），重遍历结果到达后以其为准覆盖。 |
| P2-6 | P2 | 覆盖缺口 | L693（BLOCKED 时只有 accept_blocked / 取消）、L811（GF-7 接受补跑结果）；srs L112（UC-7 2d "补跑或经用户接受"）、L403 | "补跑"是 GF-7 承认的处置方式，但没有任何入口能触发补跑（无 command、无 reject_target）；UC-7 2d 只剩"接受"一条路。 | cp2 的 `reject_targets` 增加 `rerun_blocked` → 回到 test（resume 会话 T，消息"仅补跑以下 BLOCKED 用例并更新报告"），轮次不变。 |
| P2-7 | P2 | 覆盖缺口 | L649（发现明细"列在正文"）、L1452（`run_stages.summary` 一句话）；srs L398（AC-8.5 "评审发现可展开查看"） | 评审发现只存在于 Agent 文本流里，没有持久化落点；重启后"可展开查看"与追溯拿不到 F-n 列表。 | 状态块增加 `FINDINGS_LIST` 或由引擎解析正文 F-n 表，写入 `run_events{kind: review_findings}`；"全部处理"的核对以该列表为准。 |
| P2-8 | P2 | 接口矛盾 | L1447（`UNIQUE(run_id, stage_id)`）、L1448–1453（attempt 等字段被覆盖） | 阶段多次重入只保留最后一次尝试：AC-11.3 "各阶段起止时间"与"已回传修复（第 k/2 次）"的历史无法从 run_stages 回答。 | UNIQUE 改为 (run_id, stage_id, attempt)，RunDto 取最新 attempt，trace 列出全部。 |
| P2-9 | P2 | 接口矛盾 | L482–483（delta 拼接）、L487（`Completed.final_text ← result`）、L504（codex 取"最后一条 TextDelta"）；srs L366 | "最终输出"的权威来源未定义：claude `result` 只含最后一条消息文本，多步回合下与 delta 拼接不等；codex 状态块不在最后一条时会漏。codex 有 `-o, --output-last-message <FILE>`（已核实 `--help`）更可靠。 | 4.3.3 规定 Completed 到达时气泡文本 = delta 拼接（`result` 仅用于状态块解析与一致性校验）；codex 加 `-o <file>` 并以其解析状态块；补"多步回合"夹具。 |
| P2-10 | P2 | 过度设计 | L1488（`.pipeline-state.json` 写入项目 `docs/`）、L1033（`git add -A`） | 镜像文件会出现在 Git 改动面板并被一并提交，污染仓库；D1 的存在理由（skill 提示词与脚本可读）未给出证据。 | D1 收窄：若 skill 提示词确实读取该文件则保留并写入 `.git/info/exclude`；否则删除。 |
| P2-11 | P2 | 时序漏洞 | L998–1001（编辑器可保存任意项目文件）、L678（cp1 可打开 01-srs.md）；srs L101 | 检查点期间用户可直接编辑并保存 `docs/01-srs.md`/`04-test-cases.md`，确认后冻结的是未经门禁的版本，与面板摘要不一致。 | 活动运行已 Passed 阶段的 outputs 在编辑器置只读；或确认时比对 mtime，变化则重跑门禁并提示。 |
| P2-12 | P2 | 文档结构 | L178–1078（第 4 节 900 行）、L479–509（CLI 映射表）、L766–814（门禁规则表） | CLI 映射表与门禁规则表是"随 CLI/skill 演进的契约"，和长期稳定的架构混在一起；每次重录夹具都要改核心设计。 | 拆为附录 B（CLI 事件映射契约 + 夹具文件名）与附录 C（门禁规则表 + 反例夹具目录名）；4.10 前端独立成节。 |
| P2-13 | P2 | 文档结构 | L1858–1930（附录 A）、L1870（AC-3.1 → "乐观入列"）、L1879（AC-4.2 → 编辑器池）、L828 与 L72（对齐测试依赖 `SPECPILOT_SKILL_DIR`，CI 不设置） | 附录 A 只到"章节/组件"粒度，没有"可自动化断言/仅界面用例"标注；UI 性能类 AC 无法从设计推出断言；AC-8.13 对齐测试在 CI 永不执行。 | 附录 A 增加"验证层"列（cargo test / vitest / 界面用例 / Windows 实机）与夹具名；CI checkout 公开 skill 仓库并设置环境变量；明确列出 v1 无法自动化的 AC 清单供阶段 4 标注。 |
| P2-14 | P2 | 接口矛盾 | L1791–1804（11.1 未登记）、L1498（新增运行级状态 WaitingClarification）、L572（每阶段可 on_fail）；srs L410（AC-9.3 "一条可选修复回边"）、L446（"每个阶段可选 on_fail"）、L329（运行状态表无"等待澄清"） | 两处 SRS 内部矛盾设计选了边但没标注：AC-9.3 说"一条回边"而 4.3 说"每阶段可选"；运行状态表没有"等待澄清"而设计新增了运行级状态。 | 11.1 增加两行登记取舍；WaitingClarification 要么写回 SRS 3.2 状态表，要么降级为 stage 状态（run 仍为 Running）。 |
| P2-15 | P2 | 可测试性 | L1590（进程管理测试"cargo test（unix）+ Windows 实机"）、L72（windows-latest 矩阵）、L1046（30 行 FFI） | Windows 的 Job Object 杀树与 pty 清理只在"实机"验证，CI 的 windows-latest 不跑；NFR-5 要求"平台工具"核心模块 ≥70% 覆盖。 | 进程管理与 pty 清理测试写成 `#[cfg(windows)]`（tasklist/Job 句柄断言）与 `#[cfg(unix)]` 两套，矩阵里都执行；VA-7/VA-8 验证方法改为"windows-latest CI + 实机"。 |
| P2-16 | P2 | 过度设计 | L785、L797（lite 路径 G3-9）、L738（`spec_ids`）、L948、L952（`{{project.path}}`、`{{worktree.branch}}` 未被内置定义使用）、L928（code 阶段"用例 ID 清单（run 生成）"但 4.6.4 无对应变量） | 为 skill 的 lite 流程预留的规则与未使用的模板变量在 v1 范围外；反而 code 阶段实际需要的"用例 ID 清单"没有模板变量。 | 删除 lite 路径与未用变量（`UNKNOWN_VAR` 规则意味着以后删除是破坏性变更，不如现在不发）；4.6.4 增加 `{{run.case_ids}}`。 |
| P2-17 | P2 | 可测试性 | L543（`detect_all` "启动后 5s 内完成"，每个探测 5s 超时）；srs L360（AC-2.1） | 两个 Agent × 版本 + 登录态共 4 个子进程各 5s 超时，串行最坏 20s；设计没说并行与总预算，AC-2.1 的 5s 无法保证。 | 4.3.7 规定探测并行、共享 5s deadline（超时项 `login = unknown` 并后台重试）；补"慢 CLI"夹具。 |

## 3. 设计做对了、修订时不要动

- prompt 经 stdin 传入（L429）：同时规避 Windows 32K 命令行上限与 `.cmd` 的 `%` 转义。
- process-wrap `JobObject` + `KillOnDrop` + 取消后必 `wait()`（L515–518）：docs.rs 已核实 JobObject 包装器使用 CREATE_SUSPENDED，无"先 spawn 后入 Job"的竞态。
- `transition` 纯函数 + Effect（L578–584）：状态机可表驱动测试，是 8.2 的基础。
- 轮次只由引擎持有、命令成功不清零（7.3）：修正 ④ 正确且可测。
- X8 的显式跳过记录（`skipped_reason` + `command://finished`）：绝不静默跳过，与 SRS 7.2-8 一致。
- 状态块协议 + `fallback_done`/`end_status` 诚实记录（L655）：比"只认状态块"稳健；只需按 P1-17 细分兜底。
- `InputManifest` 带 sha256 与 `dir_listing`（L626–632）：对 AC-8.14 是实打实的证据；只需按 P1-6 改措辞。
- 运行期 Skill 快照（L967）：AC-7.6 的正确实现。
- 两级超时的镜像兜底（L962）：TCP 预探测解决 git lowSpeed 对 SYN 无响应无效的问题。
- worktree 放 app_data（D2）：主工作区 `git status` 干净是对的；P0-1 只是补上缺失的提交步骤。
- `write_file` 的 `expectedMtime` 乐观并发（L999）。
- Markdown 禁用 `rehype-raw`、Mermaid 按代码块显示（L1067）。
- "先落库再发事件"（L598）与恢复时区分 Interrupted 与保留的等待态（L699）。
- 修复反馈消息的固定格式（L602–607）：Agent 可读、日志可查。
- `session_recreated` 兜底（L700）：只需推广到所有 resume 点（P1-7）。

## 4. X1–X10、D1–D4 逐项裁定

| 项 | 裁定 | 理由 |
|----|------|------|
| X1 每阶段 `max_rounds` + `on_exhausted` | 保留 | AC-8.3（2 次 → 待介入）与 AC-8.9（5 轮 → 熔断）确实需要两种耗尽语义，meta 级单一上限表达不了 |
| X2 `next` + `continue_on_fail` + on_fail 任意目标 | **收窄** | `continue_on_fail` 与 on_fail 任意目标保留；`next` 只许回边（P1-20），内置定义只用到 fix → build 一条 |
| X3 `session` / `isolation` / `max_clarifications` / `timeout_secs` | 保留（改两处） | 必要；但 context_dir 须按 (run, stage) 固定（P1-18），隔离表的承诺要如实（P1-6），补跨 cwd resume 的 VA（P1-7） |
| X4 `review` 参数 | 保留 | SRS 4.3 只给了类型名，参数是必需的最小集 |
| X5 `checkpoint` 参数 | 保留（去重） | CP1/CP2 的多去向与 BLOCKED 接受需要它；`accept_blocked` 双入口要合并（P2-1） |
| X6 门禁声明式扩展 | **收窄** | `coverage.*`/`report`/`unchecked_tasks_file`/`self_check` 为 AC-8.13 所需；lite 路径（G3-9、`spec_ids`、`docs/changes`）无 AC 支撑，推迟（P2-16） |
| X7 模板变量扩展 | **收窄** | `{{project.commands.*}}`、`{{run.date}}`、`{{run.summary}}` 被 builtin 使用；`{{project.path}}`、`{{worktree.branch}}` 未用，删；补 `{{run.case_ids}}` |
| X8 `when` + 空命令显式跳过 | 保留 | 直接来自 SRS 7.2-8，"不得静默跳过"是正确实现 |
| X9 `ui_group` | 保留 | 19 个引擎阶段映射到 SRS 4.2 的 11 个节点，AC-8.1 需要 |
| X10 状态块协议 | 保留（补兜底） | 机器可判定的收尾信号是引擎的前提；兜底需按 P1-17 三分 |
| D1 `.pipeline-state.json` 只写镜像 | **收窄** | 存在理由未给出证据（skill 提示词是否读取它），且会进入 Git 改动面板（P2-10）；保留则写入 `.git/info/exclude` |
| D2 worktree 放 app_data | 保留 | `git status` 干净是对的；但必须补快照提交（P0-1），否则合并空转 |
| D3 CP2 "新缺陷" → test 并清零轮次 | 保留（回写 SRS） | 与 3.0.2 `CP2 --> S6` 一致；但它改写了 AC-8.11 "阶段 4" 的字面，应作为澄清写入 SRS 第 8 节变更记录，而不只在设计 11.1 登记 |
| D4 AC-8.7 "每个任务完成后" = 全部勾选后执行一次 | 保留（回写 SRS） | 与 3.0.2 `S5 --> C5` 一致、理由充分；同 D3，AC 字面被改写须经 SRS 变更记录确认，否则阶段 4 按 AC 字面生成的用例会与实现相悖 |

## 5. 修订时最容易改出新问题的地方

1. **P0-1 的快照提交**只在 worktree 运行上做；主工作区运行绝不自动提交。`git add -A` 前确认 `.pipeline-state.json`（P2-10）与日志不会被带入；Agent 自己的提交要保持原样。
2. **P1-14 把中文改成码**时，GF-7 对"用户已接受"的识别、`mark_blocked_accepted` 的写回文本、AC-8.10 的中文断言三处耦合，改一处要同步另外两处；写回 06 报告的文本必须保留中文。
3. **收窄 `next`（P1-20）**时别把 `continue_on_fail` 的 tag 阶段和 `fix → build` 回边误判为环；环检查只看 `next` 构成的图。
4. **`--settings` 改文件路径（P1-8）**后，NFR-3 "除 app 数据目录与项目目录外不写文件"的允许范围与 6.2 的目录布局要同步补 `<app_data>/agents/`。
5. **EnvPolicy 加代理变量（P1-5）**时别把含 userinfo 的 `HTTPS_PROXY` 值打进日志；脱敏层要先于 EnvPolicy 的调试输出。
6. **P1-6 把隔离表改如实**后，AC-8.5/8.6 的冻结用例应断言"输入清单"而不是"访问不到源码"，否则阶段 4 会写出设计无法满足的用例。
7. **P1-1 定义终止事件**时，chat 与 run 两条流共用 `AgentEvent`，加 `Stopped` 变体要同时更新 4.10.2 的卡片映射与 `chat_messages.status` 的 `stopped` 迁移路径。

## 处理记录（设计者）

> 修订日期 2027-01-01。裁定依据：需求方 23 条裁定（D4 反转、X2 收窄、X6/X7/D1 删除、tag 与快照提交、P0-2 锚定、P1-5/8/13/14/17/6/7/19/12/10/9/15/16/18/21 等）；其余按成本与价值自行裁定。修订已原地落入 `docs/02-design.md`，并登记到其 11.1。

| 编号 | 裁定（采纳 / 部分采纳 / 不采纳） | 处理（改了哪节、怎么改）或不改的理由 |
|------|----------------------------------|----------------------------------------|
| P0-1 | 采纳（按裁定 4） | 4.8 新增"快照提交"行：仅 worktree 运行，在每个有 `outputs` 且 Passed 的阶段后 `git add -A` 加 `git commit -m "specpilot(<stage-id>): <阶段名>"`，遵守 .gitignore、不提交引擎状态文件（已无状态文件可提交）；主工作区不自动提交。`git_merge_ff` 先 `git rev-list --count` 判 `GIT_NOTHING_TO_MERGE`（9.1 新码）。4.4.2 加入 `CommitSnapshot` Effect；4.6.3 说明线性顺序；5.5 时序图补提交步骤；11.1 登记 X14。未采纳"增加 commit command 阶段"的建议：提交是引擎持有的机械行为，不放进 TOML 以免被定义覆盖 |
| P0-2 | 采纳（按裁定 5） | 4.5.1 `extract_section` 增加 `level` 参数；G1-5 改为锚定三级标题"已按默认值处理的假设"的子节区间（`Some(3)`），`GateSpec` 新增 `non_empty_sections`；cp1 摘要改 `doc:docs/01-srs.md@3:已按默认值处理的假设`；4.5.4 反例夹具改为"7.1 有行、7.2 为空"并补对齐用例 |
| P1-1 | 采纳 | 4.3.2 `AgentEvent` 增加 `Stopped{reason}`；4.3.5 新增 `map_exit` 优先级表（已有 Error 只升级码、取消后 None）与 `AUTH_ERROR_PATTERNS` 常量；未登录判定同时看 `result` 行、`turn.failed`、stderr（4.3.3 / 4.3.4 映射表同步）；4.10.2 卡片映射加 `Stopped`，`chat_messages.status = stopped` 路径明确 |
| P1-2 | 采纳 | 4.4.1 Effect 增加 `StopCommand(stage_id)`，`CommandRunner::cancel` 把进程句柄登记到 RunActor；4.4.2 第 5 步写明取消覆盖命令阶段与排队中运行；7.1 补 `Queued --> Cancelled`；8.2 增加"调度与取消"测试行 |
| P1-3 | 采纳 | 4.3.1 新增"对话事件的落库时机"段：工具事件即时入库、TextDelta 仅内存、回合结束一次落库；启动时 `recover_messages` 把 pending / streaming 置 `error{INTERRUPTED}`；6.2 `chat_messages` 增 `error_code`、`process_run_id`；NFR-4 与 8.2 同步 |
| P1-4 | 采纳 | 1.1 / 6.3 改为单一 DB 线程持有 `Connection`（mpsc 串行，`busy_timeout=5000`），所有"先落库再发事件"经该线程；4.7 `pull_skill` 与 `pin_for_run` 共用互斥锁，启动清理 `.tmp-*`；8.2 增加"3 个 RunActor 并发各写 1000 条 run_events"单测 |
| P1-5 | 采纳（按裁定 6） | 4.3.5 EnvPolicy 保留 `HTTP(S)_PROXY / ALL_PROXY / NO_PROXY / TMPDIR / TEMP / TMP / LANG / LC_* / HOME / USERPROFILE / PATH`，并补 Windows 核心变量与 `USER` / `LOGNAME`；脱敏层对代理 userinfo 脱敏；8.2 增加环境变量策略单测 |
| P1-6 | 采纳（按裁定 11） | 4.4.3 隔离表改为如实措辞：引擎保证"提供的输入仅含清单文件、cwd 为 context_dir"，不保证 Agent 无法读取项目绝对路径；去掉 `--restricted`（4.3.6）；codex 评审阶段仍用 workspace-write（产出经隔离目录拷回，未改 read-only + stdout 落盘方案：改动面大且非裁定要求）；VA-11 改写为"不加 --restricted 时用户 settings 照常加载"；11.1 X3 登记 |
| P1-7 | 采纳（按裁定 12 与 SRS 变更） | S6 改为项目根新会话 T2：4.6.3 `test` 行改 `new / project`，输入 04 + 06 模板 + 项目命令；4.4.2 规定所有 resume 点失败一律 `session_recreated`；4.6.2 校验 `reuse` 仅限同一 isolation 模式；4.4.8、5.3 同步。未新增"跨 cwd resume"VA：内置定义已无跨 cwd 续聊，兜底覆盖残余风险 |
| P1-8 | 采纳（按裁定 7） | 4.3.6 改为 `--settings <app_data>/agents/<id>/settings.json` 文件路径，说明 `.cmd` 的 `%*` 二次展开与 `-p` 静默忽略问题；NFR-3 写入范围补 `<app_data>/agents/`；VA-1 / VA-7 同步；参数生成单测按平台分表 |
| P1-9 | 采纳（按裁定 16） | 新增 `redact.rs`（3.1、§2 架构图）；8.3 定义 `Redactor` 覆盖所有落盘 sink（Agent 日志、命令日志、`chat_events`、`run_events`、`ToolCallEnd.output`、`Unknown.raw`、`Error.message`）与模式表；4.3.1 / 4.3.2 / 4.9.3 同步；8.2 增加脱敏夹具单测 |
| P1-10 | 采纳（按裁定 15） | 4.4.3 新增"模板路径边界"：`{{input:}}` 经 `resolve_in_root(project_root)`、`{{skill:}}` 经 `resolve_in_root(skill_snapshot_dir)`，校验期与运行期（含拷入隔离目录前）都校验；4.6.2 增 `PATH_OUTSIDE_PROJECT` / `PATH_OUTSIDE_SKILL`；4.10.3 opener scope 限定 http/https；8.2 增加越界单测 |
| P1-11 | 采纳（按裁定 4） | 4.4.7 新增 tag 规则：名称含运行 id（`-{{run.id.short}}`）、禁止 `-f`、`when = [git_repo, outputs_committed]`，产物未提交记 `OUTPUTS_NOT_COMMITTED`；4.6.3 两个 tag 阶段同步；11.1 登记 X13 并注明为 SRS 澄清（需回写 SRS 变更记录） |
| P1-12 | 采纳（按裁定 14） | 4.9.4 改为 `git diff HEAD --no-color -- <path>` 与 `git restore --source=HEAD --staged --worktree -- <path>`，未跟踪文件删除在确认框单独列出；8.2 增加"已暂存文件"夹具 |
| P1-13 | 采纳（按裁定 8） | 4.7 结构校验只要求 `SKILL.md`；4.6.2 新增启动前 preflight：解析定义引用的全部 `{{skill:…}}`，缺失报 `SKILL_FILES_MISSING{files, version}`；删除硬编码模板清单；4.5.2 / 4.6.1 删除 lite 模板引用 |
| P1-14 | 采纳（按裁定 9） | 4.5.2 `Problem` 改为 `{code, params, file, line}` 并给出全部问题码；`skipped_reason` 改为 `skipped_code + skipped_params_json`（4.4.1 `SkipCode`，6.2 表）；GF-7 改为精确前缀匹配 `DOC_BLOCKED_ACCEPTED`（写回器与解析器共用常量，标注"文档契约文本"，4.4.9）；4.10.4 / NFR-7 要求 `check-i18n.mjs` 校验每个码都有 i18n 键；三处耦合（GF-7、写回文本、AC-8.10）已同步 |
| P1-15 | 采纳（按裁定 17） | 新增 9.2.1 DTO 定义：枚举（`LoginState`、`RunStatus`、`StageStatus`、`SkipCode`、`AttentionKind`、`AttentionAction`、`SkillState`）与 `AgentStatus`、`RunDto`、`StageDto`、`StartRunRequest`、`CheckpointPayload`、`BreakerPayload`、`GateResultDto`、`CommandRunDto`、`TraceInfo`、`GitChange`（原 `FileChange` 改名）等全部字段、类型与可空性 |
| P1-16 | 采纳（按裁定 18） | 4.3.1 `SpawnRequest.log_key` 与 `AgentSession.process_run_id`；日志落 `<app_data>/logs/<logKey>/<process_run_id>.log`（运行级 logKey = runId，对话级 = chat-<sessionId>）；`chat_messages.process_run_id` 落库；9.2 新增 `read_agent_log(processRunId, offset)`，ErrorCard 据此打开；AC-3.6 落点同步 |
| P1-17 | 采纳（按裁定 10 实现，不采用评审建议的三分支自动判定） | 4.4.4 兜底改为：无状态块且产物缺 → 不判 Failed、不消耗修复额度，运行转 NeedsAttention（`no_status_block`），展示 Agent 最后一条消息与两个按钮 `treat_as_clarification` / `treat_as_done`（4.4.5 新增 attention kinds 表与 `resolve_attention`）；不自动用问句启发式判澄清，避免误判 |
| P1-18 | 采纳（按裁定 19） | 4.4.3 隔离目录改为 `ctx/<stageId>/`（按阶段稳定），重入时覆盖刷新 inputs、保留 outputs，`InputManifest` 记录 attempt |
| P1-19 | 采纳（按裁定 13） | 4.3.6 重写为"平台 × CLI"有效行为矩阵（macOS / Windows × claude / codex），`SandboxCapability` 静态探测，`AgentStatus.sandbox` 驱动启动弹层与选择器的醒目横幅"当前平台无命令沙箱，命令不受限"；运行记录保存 `effectivePermission` 与 `sandbox`；新增 VA-15（Windows 沙箱可用性），核实前按不可用处理 |
| P1-20 | 采纳（按裁定 2） | 删除任意 `next`（4.4.1 类型、4.4.2 转换规则、4.6.1 示例、4.6.3 表列）；新增 `entry = "on_fail"`（X11）：修复阶段正常路径跳过、只能经 on_fail 进入，允许 `on_fail.target` 指向其后的修复阶段，前向跳转一律不支持；内置定义线性顺序改为 code → tasks_check → fix(on_fail) → build → lint → unittest → test，回边未被误伤；校验 `INVALID_ON_FAIL_TARGET` / `UNREACHABLE_STAGE` 取代环检查；11.1 X2 登记为收窄 |
| P1-21 | 采纳（按裁定 20） | 新增 4.9.6 Windows 路径规范（`normalize` 去 `\\?\` 前缀、还原 UNC、盘符大写；`same_path` 大小写不敏感等价比较；`resolve_in_root` 边界），集中于 `platform/paths.rs`；3.1 模块表、6.2 `projects.path`、8.2 测试、NFR-1 同步 |
| P2-1 | 采纳 | 删除独立 `accept_blocked` command（9.2），统一为 `resolve_checkpoint(runId, 'accept_blocked')`；`RunCommand::Checkpoint{action_id}` 已覆盖；4.4.7 写明 `enabled = blocked 非空且未接受` |
| P2-2 | 采纳 | 9.1 新增一行列出全部校验错误码（`DUPLICATE_STAGE_ID` 等 10 个）并说明与 `ErrorCode` 同一空间；4.10.4 要求 `check-i18n.mjs` 覆盖两处 |
| P2-3 | 采纳 | 7.3 措辞改为"拥有该 on_fail 的阶段评估失败时 +1"，定义 `edge = "<from>-><target>"`（4.4.2、6.2 `rounds_json` 同步） |
| P2-4 | 采纳 | 4.9.1 删除 `target` / `dist` / `build` 硬编码隐藏，默认只隐藏 `.git` 与 `node_modules`，其余交给 .gitignore 与开关 |
| P2-5 | 采纳 | 4.9.2 写明仲裁：后端先用同一 `ignore` 匹配器过滤事件再发 `workspace://changed`，前端立即增量插入（满足 1s），节流重遍历结果到达后以其为准覆盖 |
| P2-6 | 采纳 | 4.4.7 cp2 的 `reject_targets` 增加 `rerun_blocked`（回到 test，消息"仅补跑以下 BLOCKED 用例并更新报告"，轮次不变）；4.4.9 用户三选；4.6.3 同步 |
| P2-7 | 采纳 | 4.4.4 规定引擎解析正文 F-n 表并持久化到 `run_events{kind: review_findings}`，"全部处理"的核对以该列表为准 |
| P2-8 | 采纳 | 6.2 `run_stages` 改为 `UNIQUE(run_id, stage_id, attempt)`，每次尝试一行；4.4.10 与 `RunDetailDto.stages` / `TraceStage.attempts` 取最新并列出全部 |
| P2-9 | 采纳 | 4.3.3 规定气泡文本以 delta 拼接为准、claude `result` 只用于状态块与一致性校验；codex 加 `-o <file>`（`--output-last-message`）并从该文件解析状态块（4.3.4、4.3.6、4.4.4）；8.2 增加"多步回合"夹具 |
| P2-10 | 采纳（按裁定 3） | 6.4 重写：不写 `.pipeline-state.json`，SQLite 为唯一事实来源，项目目录不出现引擎状态文件；删除 `MirrorPipelineState` Effect 与 4.4.8 的镜像写入；11.1 登记 D1 撤销 |
| P2-11 | 采纳 | 4.4.7 新增冻结产物保护（X15）：已 Passed 阶段的 outputs 列入 `RunDto.frozenOutputs`，编辑器只读，后端 `write_file` 拒绝（`FILE_FROZEN`），检查点确认时比对 mtime，变化则重跑门禁；9.1 / 9.2 / 4.10.1 同步 |
| P2-12 | 部分采纳 | 不拆附录 B / C、不把 4.10 独立成节：模板 13 节编号固定，评审证据、AC 索引与需求覆盖表均按现有章节号引用，重排会使这些引用全部失效；改为在 4.3.3 / 4.3.4 / 4.5.3 的规则表与映射表旁标注"契约"性质，并在 10 的目录结构中给出夹具文件名对应关系（`tests/fixtures/` 下的 claude、codex、docs 子目录），重录夹具时只改映射表与规则表 |
| P2-13 | 采纳 | 附录 A 新增"验证层"列（cargo test / vitest / 界面用例 / Windows 实机），列出 v1 无法自动化的 AC 清单（AC-2.4、3.1 界面部分、4.2、4.7、6.2、8.11 面板、10.4、12.2、12.3）；1.4 / 4.5.4 / 10 规定 CI checkout 公开 skill 仓库并设置 `SPECPILOT_SKILL_DIR`，对齐测试在 CI 真实执行 |
| P2-14 | 采纳 | 11.1 登记两处 SRS 内部矛盾的取舍（AC-9.3"一条回边"按 4.3 每阶段可选实现；运行状态表无"等待澄清"）；澄清等待降为阶段级 WaitingInput，运行保持 Running（`RunDto.waitingFor`），7.1 删除 WaitingClarification 状态 |
| P2-15 | 采纳 | 1.4、4.9.5、8.2：进程树与 pty 清理测试分 `#[cfg(unix)]` 与 `#[cfg(windows)]`（tasklist / Job 句柄断言）两套，矩阵两边都执行；VA-7 / VA-8 验证方法改为"windows-latest CI 加实机" |
| P2-16 | 采纳（按裁定 3） | 删除 lite 路径（G3-9 lite 规则、`spec_ids`、`GateContext.changes`、`docs/changes` 引用）；删除未用变量 `{{project.path}}`、`{{worktree.branch}}`；新增 `{{run.case_ids}}` 供编码阶段引用；G3 规则重新编号（任务对照 G3-9、自检勾选 G3-10）并同步引用 |
| P2-17 | 采纳 | 4.3.7 改为 4 个探测子进程并行、共享 5s deadline，超时项 `login = unknown` 并后台重试；8.2 增加"慢 CLI"夹具 |

## 复核（主代理，2027-01-01）

> 评审员子代理在复核中途因额度中断（未产出复核节）。主代理按同一检查清单逐项抽查修订后的 `docs/02-design.md` 并对照更新后的 `docs/01-srs.md`，结论如下。

| 项 | 结论 | 证据（节号 / 行号） |
|----|------|---------------------|
| P0-2 G1-5 三级标题锚定 | 通过 | 4.4.4（L725 附近）；L829 `non_empty_sections` 含 `level`；L857 `extract_section(text, "已按默认值处理的假设", Some(3))` 区间到下一级别不深于 3 的标题止 |
| P0-1 / P1-11 快照提交与 tag | 通过 | 4.8（L1076 仅 worktree 运行、`git add -A` + `specpilot(<stage-id>): <阶段名>`）；L745 tag 名含运行 id、`when [git_repo, outputs_committed]`、禁 `-f`；L1077 `GIT_NOTHING_TO_MERGE` |
| P1-20 next 收窄 | 通过 | `next` 出现 0 处；`entry = "on_fail"` 6 处；L637 正常路径略过；4.6.3 内置顺序 code → tasks_check → fix(on_fail) → build → lint → unittest → test |
| D4 反转：逐任务验证 | 通过 | L694 `STATUS: DONE` 四选一含 `TASK_DONE`；L697 `TASK:`；L799 引擎收到 `TASK_DONE` 即执行项目命令、非 0 回传 ≤2 次；4.4.12 |
| P1-17 无状态块兜底 | 通过 | L705 产物齐全 → fallback_done；否则 NeedsAttention 不计轮次不耗修复额度；L711 两按钮入口 `resolve_attention` |
| P1-6 隔离措辞与 `--restricted` | 通过 | L573 不追加 `--restricted`（忽略用户 settings 副作用大）；L688 措辞改为"保证输入清单与 cwd，不保证不可读"；VA-11 已更新（L2022） |
| P1-7 S6 项目根新会话 | 通过 | L687、L752、L1029（new / project 会话 T2） |
| P1-14 后端只回码 | 通过 | L761 `DOC_BLOCKED_ACCEPTED` 单一常量；L893 GF-7 精确前缀匹配；L1179 前端 i18n |
| P1-19 平台 × CLI 权限矩阵 | 通过 | L560–571 矩阵、横幅键 `agent.sandboxUnavailable`、`start_run` 前确认 |
| P1-5 环境变量策略 | 通过 | L539 保留 `*_PROXY`、`NO_PROXY`、`TMPDIR`、`TEMP`、`LANG`、`LC_*` 等 |
| 等待澄清状态显示 | 已核对 | L725、L1641（运行保持 Running、`RunDto.waitingFor = clarification`）；SRS 状态表已补"等待澄清"（2027-01-01 同步）——前端按 `waitingFor` 渲染该文案 |
| 与更新后 SRS 一致 | 通过 | 3.0.2 / 4.2 / 4.3 / AC-8.7 / AC-8.11 / AC-9.3 / 7.2-2 与设计对应条目一致 |

复核结论：修订落地正确，未发现新问题。
