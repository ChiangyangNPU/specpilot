# 测试用例（编码前冻结）—— SpecPilot（个人研发工作台）

> 产生于"冻结测试用例"环节（设计后、编码前）。仅依据 `docs/01-srs.md` 与 `docs/02-design.md` 生成，**未参考任何实现代码**。执行中发现用例本身有错须修正时，在文末变更记录注明原因。
>
> **验证层标记**（写在"步骤"列开头）：
> - `[cargo]` Rust 单测 / 集成测试：`cargo test --manifest-path src-tauri/Cargo.toml <筛选>`
> - `[vitest]` 前端单测：`npx vitest run <路径>`
> - `[UI]` 界面人工检查（`npm run tauri dev` 实机走查）
> - `[win]` Windows 实机或 `windows-latest` CI
> - `[trace]` 通过运行记录 / 数据库 / 文件系统检查可观察状态

## 1. 用例清单

### 1.1 功能验收用例（AC 逐条对应，TC-01 ～ TC-67）

| 用例 ID | 来源需求/验收标准 | 前置条件 | 步骤 | 输入 | 预期结果 | 失效检测点（实现错成什么样时本用例会失败） |
|---------|-------------------|----------|------|------|----------|--------------------------------------------|
| TC-01 | AC-1.1 / FR-1 | 应用已启动，无已打开项目（欢迎页） | [UI] 点"打开目录"，选择一个含 a.txt 的临时目录 p1；确认 | 目录路径 p1 | 顶栏显示目录名 p1 与完整路径；左栏"会话"显示空态文案"还没有会话——在下方输入框开始提问"，"流水线运行"显示空态文案"还没有运行——选择'按流水线开发'，说一句需求即可开始" | 顶栏缺完整路径、空态文案缺失或显示旧项目数据时失败 |
| TC-02 | AC-1.2 / FR-1 | 已打开 p1、p2 两个项目 | [UI] 关闭应用并重新启动；查看最近项目列表；点击 p2 | 无 | 重启后列表仍含 p1、p2 且顺序不变（最近打开的在前）；点击 p2 后顶栏路径变为 p2 | 顺序变化、条目丢失、点击不切换时失败 |
| TC-03 | AC-1.3 / FR-1 | p1 有一个进行中的运行；p2 已打开 | [UI] 顶栏切到 p2，查文件树根与终端 cwd；切回 p1 看运行状态 | 无 | 文件树根为 p2 路径；终端 `pwd` 输出 p2 路径；p1 运行仍为进行中、未被取消 | 文件树仍显示 p1、终端 cwd 未变、p1 运行被取消或状态重置时失败 |
| TC-04 | AC-1.4 / FR-1 | 最近项目含一个已被删除的目录 | [UI] 打开欢迎页查看该条目；点"移除" | 无 | 条目标灰并显示"目录不存在"，有"移除"按钮；点击后条目消失且重启后不出现 | 目录缺失仍可正常打开、无"目录不存在"提示、移除后复活时失败 |
| TC-05 | AC-2.1 / FR-2 | claude 已安装（PATH 中），codex 未安装（伪造 PATH） | [cargo] 调 `list_agents` / `refresh_agents` 断言 5s 内返回；[UI] 打开设置页 Agent 栏对照 `<cli> --version` 输出 | 伪造可执行文件夹具 | 5 秒内列出检测结果：claude 版本号与 `--version` 输出一致；codex 显示"未检测到"与安装指引链接 | 超过 5 秒仍无结果、版本号不一致、未安装项无提示时失败 |
| TC-06 | AC-2.2 / FR-2 | codex 未安装；claude 已安装但返回鉴权错误（夹具） | [cargo] 用鉴权错误夹具断言映射为 `AGENT_NOT_LOGGED_IN`；[UI] 看选择器并发送一条消息 | 消息 "hi"；非法凭证夹具 | 未安装的 Agent 在选择器禁用标灰；发消息后对话内显示"未登录"错误卡片与登录命令 | 未安装项可选、发消息后无错误卡片或出现 traceback、应用崩溃时失败 |
| TC-07 | AC-2.3 / FR-2 | claude 已安装 | [cargo] 设模型 "claude-x" 与权限"完全自动"，重启后读设置并检查 `spawn_args`；再设模型为空检查参数 | model=claude-x；permission=full-auto | 重启后设置保留；启动参数含 `--model claude-x` 与 `--dangerously-skip-permissions`；模型留空时不带 `--model` | 重启丢失、参数与设置不符、空模型仍传 `--model` 时失败 |
| TC-08 | AC-2.4 / FR-2 | Windows 实机或 windows-latest CI，npm 安装的 claude.cmd / codex.cmd | [win] 探测 Agent 并执行 `--version` | 无 | `cli_find` 解析到 `.cmd` 并执行返回版本号 | 无法解析 `.cmd`、参数转义错误或探测失败时失败 |
| TC-09 | AC-3.1 / FR-3 | 已打开项目并创建会话 | [vitest] 假定时器断言发送后入列时序；[UI] 发送消息后观察输入框、占位气泡与首个增量 | "hello" | 发送后 ≤300ms 用户消息入列、输入框清空、出现 Agent 占位气泡；首个文本增量到达即渲染 | 超过 300ms 才入列、输入框未清空、等整轮结束才显示时失败 |
| TC-10 | AC-3.2 / FR-3 | Agent 输出夹具含 Read / Write / Bash 工具事件 | [cargo] 事件 → 卡片映射断言；[UI] 回放夹具观察卡片与展开 | 事件夹具 | 每次工具调用显示类型（读文件/写文件/执行命令/其他）、目标路径或命令、状态（进行中→成功/失败）、命令退出码；卡片可展开显示原始输出 | 缺退出码、状态不更新、展开无内容、未知事件不是"其他"时失败 |
| TC-11 | AC-3.3 / FR-3 | Agent 回复夹具含表格与带语言标注的代码块 | [vitest] MarkdownView 渲染断言；[UI] 完成一轮对话 | 夹具回复 | Markdown 渲染正确、代码块按语言高亮；流式结束后渲染文本与 Agent 最终输出一致 | 显示原始 Markdown 源码、代码未高亮、结束文本与最终输出不一致时失败 |
| TC-12 | AC-3.4 / FR-3 | Agent 正在运行长驻任务（sleep 30 夹具） | [cargo] 启动后取消，2s 内查进程表；[UI] 点"停止"观察气泡 | 无 | 2 秒内进程树无残留（unix pgrep / windows tasklist）；气泡标记"已停止"；已生成内容保留 | 进程仍在、超过 2 秒、气泡内容丢失时失败 |
| TC-13 | AC-3.5 / FR-3 | 已完成一轮对话的会话 | [cargo] 断言第二次请求参数；[UI] 重启应用打开历史会话再发一条 | 第二条消息 | 参数携带 CLI 会话 id（claude `--resume <sid>`、codex `exec resume <sid>`）；不重复渲染历史；重启后仍可续聊 | 每次新开会话、未带 --resume、历史重复渲染时失败 |
| TC-14 | AC-3.6 / FR-3 | 准备 CLI 不存在、非零退出、输出含未知事件三类夹具 | [cargo] 解析器喂损坏行与未知 type；[UI] 触发错误查看卡片与日志入口 | 损坏 JSON、未知 type 事件 | 对话内红色错误卡片含错误摘要与"查看日志"；不可识别事件显示为原文卡片；应用不崩溃 | 应用 panic、错误被吞、无日志入口、未知事件中断流时失败 |
| TC-15 | AC-3.7 / FR-3 | 存在至少一个会话 | [cargo] 调 `delete_session` 后查库；[UI] 点删除并重启 | 无 | 弹出确认框；确认后从列表与本地库移除，重启后不再出现 | 无确认框、只删前端未删库、重启后重现时失败 |
| TC-16 | AC-3.8 / FR-3 | 项目含 src/a.rs | [UI] 输入框键入 `@`，从补全选 "src/a.rs" 后发送 | 消息文本 | 弹出文件路径补全；选中后路径以文本进入消息并发送给 Agent | 无补全列表、插入错误路径、消息不含路径时失败 |
| TC-17 | AC-4.1 / FR-4 | 临时仓库含 .gitignore（忽略 ignored.txt）、node_modules/、.git/ | [cargo] `ignore::WalkBuilder` 夹具断言；[UI] 打开文件树并切换"显示隐藏文件" | 夹具目录 | 不显示被忽略路径、node_modules、.git；"显示隐藏文件"开关生效 | 显示被忽略文件、node_modules 可见、开关无效时失败 |
| TC-18 | AC-4.2 / FR-4 | 项目有 10 个文件 | [UI] 单击 file1（预览斜体）、双击 file2（固定）、打开 10 个后切换计时、⌘/Ctrl+W 关闭 | 无 | 单击为斜体预览 Tab；双击或编辑后固定；⌘/Ctrl+W 关闭；切换耗时 <100ms | 单击即固定、快捷键失效、切换超时时失败 |
| TC-19 | AC-4.3 / FR-4 | 项目含 ts / tsx / js / rs / py / md / json / toml / yaml / html / css / sh 文件与 docs/01-srs.md | [vitest] 语言映射断言；[UI] 逐个打开并切换 Markdown 预览 | 各类型文件 | 各语言语法高亮生效；docs 下的 md 可切换"预览"渲染表格与代码块，Mermaid 以代码块显示 | 某种语言无高亮、预览渲染失败、Mermaid 导致崩溃时失败 |
| TC-20 | AC-4.4 / FR-4 | 打开一个可编辑文件 | [cargo] 读写单测；[UI] 编辑 → ⌘/Ctrl+S；再编辑看圆点；关闭 Tab | 修改后的内容 | 保存后磁盘内容与编辑器一致；未保存时 Tab 显示圆点；关闭有改动的 Tab 弹"保存/放弃/取消" | 磁盘未改、无圆点、关闭不提示直接丢弃时失败 |
| TC-21 | AC-4.5 / FR-4 | 打开文件，分别构造无未保存改动与有未保存改动两种情况 | [cargo] 监听单测；[UI] 外部修改该文件观察重载与横幅 | 外部写入内容 | 无改动时自动重载；有改动时顶部显示"文件已在磁盘上修改"并提供"重新加载/保留我的修改" | 不刷新、覆盖用户编辑、无提示时失败 |
| TC-22 | AC-4.6 / FR-4 | 项目含二进制文件与 2.1MB 文本文件 | [cargo] `read_file` 断言错误码；[UI] 打开两文件看提示 | 二进制文件、2.1MB 文件 | 均不加载，显示"无法预览"及原因（FILE_BINARY / FILE_TOO_LARGE） | 尝试解码失败崩溃、显示乱码、超限文件被加载时失败 |
| TC-23 | AC-4.7 / FR-4 | 项目已打开，已打开一个未修改的 Tab | [UI] 模拟 Agent 新建 b.txt 并修改已打开文件，计时观察文件树与 Tab | 新建与修改的文件 | 1 秒内文件树出现 b.txt，已打开且未修改的 Tab 自动刷新 | 需手工刷新、超过 1 秒时失败 |
| TC-24 | AC-4.8 / FR-4 | 项目含 src/editor.ts | [UI] ⌘/Ctrl+K 输入 "ed" 计时，回车 | "ed" | 弹出快速打开面板；≥2 字符后 200ms 内显示匹配；回车打开首个结果 | 无匹配、超过 200ms、回车无反应时失败 |
| TC-25 | AC-5.1 / FR-5 | 临时 git 仓库，含修改、新增、删除、未跟踪文件 | [cargo] `git_status` 夹具仓库断言；[UI] 打开 Git 改动面板看徽标 | 临时仓库 | 列出 `git status --porcelain` 改动文件并带状态标记（新增/修改/删除/未跟踪）；Tab 徽标显示数量 | 缺状态标记、数量不对、未跟踪文件缺失时失败 |
| TC-26 | AC-5.2 / FR-5 | 一个已暂存的修改文件与一个未跟踪文件 | [UI] 点击两个文件看 diff | 无 | 显示与 HEAD 的统一 diff（增删行着色）；未跟踪文件显示全文为新增 | 显示为空（对索引而非 HEAD 的错误）、暂存后无 diff、未跟踪无内容时失败 |
| TC-27 | AC-5.3 / FR-5 | 仓库有两个改动文件 | [cargo] commit / discard 夹具仓库断言；[UI] 打开文件、放弃更改（确认）、输入信息提交 | 提交信息 "feat: x" | 打开到代码区；放弃后文件恢复 HEAD 内容（暂存区一致）；提交后显示短哈希 | 放弃后暂存区残留、提交失败、无短哈希时失败 |
| TC-28 | AC-5.4 / FR-5 | 非 git 目录已打开 | [UI] 打开 Git 面板，点"初始化 Git" | 无 | 显示"当前目录不是 Git 仓库"与"初始化 Git"按钮；点击后初始化并刷新面板 | 面板报错崩溃、无初始化入口、初始化后不刷新时失败 |
| TC-29 | AC-5.5 / FR-5 | 场景 A：worktree 分支有新提交；场景 B：构造合并冲突 | [cargo] `git_merge_ff` 夹具断言；[UI] 看分支区并点"合并到主分支" | 分支名 | 分支区显示 `workbench/<run-id>` 与运行状态；ff 成功显示结果；冲突时列出冲突文件且不自动解决（已 abort）；无新提交返回 GIT_NOTHING_TO_MERGE | 分支不可见、无新提交仍报 merged、冲突被静默覆盖时失败 |
| TC-30 | AC-6.1 / FR-6 | 项目 p1 已打开；worktree 运行已启动 | [cargo] pty 集成单测执行 `pwd`；[UI] 打开终端执行 `pwd` | `pwd` | 启动默认 shell（macOS `$SHELL` / Windows PowerShell）；输出 cwd 等于项目根；worktree 运行时为 worktree 路径 | shell 错误、cwd 不是项目根、无输出时失败 |
| TC-31 | AC-6.2 / FR-6 | 终端已打开 | [UI] 输出多行中文与 ANSI 颜色；Ctrl+C 中断 sleep；拉大窗口后 `stty size` | 终端命令 | 多行可滚动、中文与颜色码正确渲染、Ctrl+C 中断当前命令、resize 后 pty 尺寸同步 | 中文乱码、颜色码原样显示、Ctrl+C 无效、尺寸不同步时失败 |
| TC-32 | AC-6.3 / FR-6 | 终端已启动并运行 `sleep 100` | [cargo] 关闭终端/退出钩子后查进程表 | 无 | 进程树无残留（unix pgrep / windows tasklist） | sleep 进程仍存在时失败 |
| TC-33 | AC-7.1 / FR-7 | 未拉取 skill；镜像指向本地 bare 仓库夹具（Gitee master → GitHub main） | [cargo] 拉取单测；[UI] 看入口禁用、点"拉取"后看版本显示 | 无 | 未就绪时流水线入口禁用并提示；拉取成功显示来源、commit 短哈希与日期 | 未禁用入口、版本信息缺失、拉取后状态未刷新时失败 |
| TC-34 | AC-7.2 / FR-7 | 首选镜像 URL 不可达；次选可用；另构造两者均失败 | [cargo] 兜底单测计时；[UI] 两镜像全失败看错误块与按钮 | 镜像 URL | 30 秒内自动切换下一镜像并成功；全失败显示各镜像错误摘要与"重试/切换镜像/使用本地目录" | 不切换、超过 30 秒、失败无操作入口时失败 |
| TC-35 | AC-7.3 / FR-7 | 本地 clone 某 commit 的 bare 夹具 | [cargo] `check_skill_update` 断言；向 bare 追加提交后再检查并更新 | 无 | 无新提交显示"已是最新"；有新提交显示"可更新"，更新后版本号变化 | 永远显示可更新、更新后版本不变时失败 |
| TC-36 | AC-7.4 / FR-7 | 已拉取 skill，断网（无外网） | [cargo] 离线读取快照断言；[UI] 启动阶段 1 看输入清单 | 需求文本 | 提示词能读到 SKILL.md 与 references/*.md 内容（输入清单含这些文件，from 快照） | 离线读取失败、提示词为空、仍试图联网时失败 |
| TC-37 | AC-7.5 / FR-7 | 目录 A 含 SKILL.md；目录 B 不含 | [cargo] `set_skill_source` 断言；[UI] 设为 B 看提示 | 本地目录路径 | A 可用且流水线使用该目录文件；B 标红并拒绝启用（SKILL_INVALID_DIR） | B 被启用、不校验 SKILL.md、未使用该目录时失败 |
| TC-38 | AC-7.6 / FR-7 | 运行 R 启动时快照 v1；随后把 skill 更新到 v2 | [cargo] 版本锁定单测；[UI] 在 R 下一阶段看输入清单；启动新运行 R2 | 无 | R 后续阶段仍读 v1 快照；R2 读 v2；R 记录保存所用 commit | R 混用 v2、R2 用 v1、运行记录无 commit 时失败 |
| TC-39 | AC-8.1 / FR-8 | 项目已打开，Agent 可用，Skill 就绪 | [cargo] 状态机单测；[UI] 输入需求 → 选 SpecPilot 与 Agent → 点"开始" | "做一个命令行待办工具" | 左栏出现状态"进行中"的新运行；进入流水线视图；阶段条显示 4.2 定义的 11 个节点阶段序列 | 无新运行、状态错误、阶段条缺节点时失败 |
| TC-40 | AC-8.2 / FR-8 | 阶段 1 Agent 返回 NEED_INPUT 问题列表（夹具）；第 2 轮后仍 NEED_INPUT | [cargo] 状态机单测；[UI] 观察澄清卡片、回答、第 2 轮后继续 | 回答文本 | 显示"澄清问题"卡片（问题列表+回答框）与"第 n/2 轮"；回答后继续；第 2 轮后自动继续且 `01-srs.md` 的 7.2 假设表非空 | 卡片未显示、轮次计数错、出现第 3 轮等待、假设表为空仍通过时失败 |
| TC-41 | AC-8.3 / FR-8 | 门禁失败夹具（SRS 缺章节）；修复后仍失败 | [cargo] 门禁单测 + 状态机单测；[UI] 看阶段节点与问题列表 | 门禁失败输出 | 通过显示 ✓ 与"产物完整、覆盖无缺口"；失败显示 ✗ 与逐条问题并自动回传该阶段会话修复，最多 2 次；仍失败运行状态"待人工介入" | 失败仍进入下一阶段、回传超过 2 次、不进入待人工介入时失败 |
| TC-42 | AC-8.4 / FR-8 | 01-srs.md 门禁通过；另起一运行构造"要求修改" | [cargo] 状态机单测；[UI] 查看检查点面板并点"确认"；另一运行提交修改意见 | 修改意见 "补充导出需求" | 状态"等待确认"，面板渲染四块摘要；确认后进入设计阶段；要求修改提交意见后回到阶段 1 且沿用同一会话 id | 未暂停、摘要缺块、修改后新建会话时失败 |
| TC-43 | AC-8.5 / FR-8 | 阶段设计完成，进入评审 | [cargo] 输入清单单测；[UI] 查看评审发现列表 | 无 | 评审为独立会话，输入仅含 01-srs.md 与 02-design.md；发现可展开查看；全部处理后才进入任务拆解 | 输入含代码或其他阶段对话、未处理发现仍进入下一阶段时失败 |
| TC-44 | AC-8.6 / FR-8 | 任务拆解完成 | [cargo] 冻结阶段输入清单单测；[UI] 查看输入清单 | 无 | 输入仅含 01-srs.md、02-design.md 与 04 模板，不含任何源码文件与其他阶段对话；一致性检查通过后才进入编码 | 输入含源码、检查未过仍进入编码时失败 |
| TC-45 | AC-8.7 / FR-8 | 项目配置 build/lint/test 命令；编码阶段任务 T1、T2 | [cargo] 状态机 + 命令运行器单测；[UI] 观察逐任务命令记录 | 状态块 `STATUS: TASK_DONE`、`TASK: T1`；命令退出码 1 与 0 夹具 | 每完成一个任务即真实执行项目命令并采集退出码；非 0 回传修复该任务 ≤2 次，通过才进下一任务；全部任务完成后再全量运行一次；项目未配置命令时显式记录"未执行命令（项目未配置）" | 等全部任务完才跑一次、命令非 0 不阻断、空命令静默跳过时失败 |
| TC-46 | AC-8.8 / FR-8 | 06-test-report.md 含 ❌ 行（夹具） | [cargo] 报告解析 + 状态机单测；[UI] 看阶段条轮次 | 报告夹具 | 存在 ❌ → 缺陷表回传编码会话 → 全量回归 → 轮次 +1；阶段条显示"第 n/5 轮" | 未识别 ❌、未回传、轮次不增、显示错误时失败 |
| TC-47 | AC-8.9 / FR-8 | 连续 5 轮测试失败（夹具） | [cargo] 状态机单测（5 轮→熔断→reset）；[UI] 观察第 5 轮后面板并提交新指引 | guidance "改方案 B" | 第 5 轮后运行状态"已熔断"，不再向 Agent 发指令；熔断面板展示趋势、未通过用例、根因分析；提交新指引后轮次归零并从修复阶段继续 | 第 6 轮仍启动、未熔断、reset 后轮次未清零时失败 |
| TC-48 | AC-8.10 / FR-8 | 06 报告含 🚫 BLOCKED 行（夹具） | [cargo] 解析与状态机单测；[UI] 到 cp2 看面板与按钮状态，选择"接受该范围未验证" | 报告夹具 | BLOCKED 不计失败与通过率；cp2 显著列出原因/解除条件/受影响需求；"验收通过"在用户接受前禁用；接受后写入 06 处置列并能过 gate final | BLOCKED 被当失败、未列清单仍可验收、接受后门禁仍阻断时失败 |
| TC-49 | AC-8.11 / FR-8 | 收敛核对通过；项目为 git 仓库且产物已提交 | [cargo] 状态机 + tag 单测；[UI] 查看 CP2 面板、点"验收通过"、查 tag；另一运行"不通过"选新需求 | 无；意见文本 | 面板展示交付清单、报告结论、NFR 结果、可复制的两分钟验收路径与 UI 人工检查清单；通过后执行复盘并打 `delivered-<日期>-<runid>` tag（不覆盖已有 tag）；不通过并输入意见后按选择回到阶段 1 或 4 | 缺验收路径、tag 名错误、tag 覆盖已有、不通过无去向时失败 |
| TC-50 | AC-8.12 / FR-8 | 数据库写入一个运行中的运行（模拟应用退出） | [cargo] 持久化单测后调 `resume_run`；[UI] 重启应用看运行状态与按钮 | 无 | 重启后该运行显示"已中断"并列出断点（已完成/进行中/未开始）；"从断点续跑"从断点阶段继续，已冻结的 SRS 与用例不重新生成 | 运行丢失或仍显示进行中、续跑从头重跑、重新生成已冻结产物时失败 |
| TC-51 | AC-8.13 / FR-8 | `SPECPILOT_SKILL_DIR=../spec-pilot-skill-local` 的 todo-cli 产物；自编门禁夹具 | [cargo] 跑 `alignment_todo_cli` 与三个缺陷反例夹具 | 夹具文档 | 四道门禁与 `specpilot.py` 得出同样通过结论；结论"不可交付"判为不通过；BLOCKED 行带"用户已接受"处置时不阻断；覆盖矩阵缺少某条需求整行时判为缺口 | 任一缺陷反例通过、对齐结论不同时失败 |
| TC-52 | AC-8.14 / FR-8 | 运行进行到某阶段 | [cargo] 输入清单单测；[UI] 查看运行详情"追溯信息" | 无 | 每个阶段会话的输入只包含 4.2 规定的上游产物；追溯信息中可见各阶段输入文件清单 | 输入含额外文件、追溯无清单时失败 |
| TC-53 | AC-9.1 / FR-9 | 内置 SpecPilot 定义可用 | [cargo] 存储单测（写内置 → PIPELINE_READ_ONLY）；[UI] 点"复制为新定义" | 无 | 流水线定义以 TOML 保存在 app 数据目录 `pipelines/`；内置定义只读；复制产生可保存的新定义 | 内置可改、复制失败、文件不在 `pipelines/` 时失败 |
| TC-54 | AC-9.2 / FR-9 | 打开流水线编辑器 | [cargo] 校验单测（坏 TOML、重复阶段 id、引用不存在变量、无 agent 阶段）；[UI] 表单与源码切换并保存 | 各类错误 TOML | 表单与源码切换内容同步；保存前校验 TOML 可解析、阶段 id 唯一、引用文件与变量存在、至少一个 agent 阶段；错误定位到字段并给出中文说明 | 不同步、坏 TOML 被保存、错误无定位时失败 |
| TC-55 | AC-9.3 / FR-9 | 自定义 TOML 含 agent + command + checkpoint，以及 on_fail 回边与 entry=on_fail 修复阶段 | [cargo] 状态机单测 + 校验单测；[UI] 运行最小流水线 | 自定义定义 | 支持五类阶段；`on_fail` 指向修复阶段且受轮次上限；修复阶段只能经 `on_fail` 进入、正常路径跳过；前向跳转被拒（INVALID_ON_FAIL_TARGET / UNREACHABLE_STAGE）；最小流水线跑通 | 接受前向跳转、正常路径进入修复阶段、回边不生效时失败 |
| TC-56 | AC-9.4 / FR-9 | 有 skill 快照与项目文件 | [cargo] 模板渲染单测；[UI] 点预览查看渲染结果 | 定义含 `{{skill:references/01-srs-template.md}}`、`{{input:docs/00-constitution.md}}`、`{{project.name}}`、`{{requirement}}` | 四类变量正确渲染；预览显示渲染结果与 inputs 清单 | 变量原样输出、预览与运行不一致时失败 |
| TC-57 | AC-9.5 / FR-9 | 两个自定义定义（一个可禁用） | [UI] 禁用一个后打开启动弹层 | 无 | 启动弹层只列出已启用且校验通过的定义 | 禁用定义仍列出、无效定义仍列出时失败 |
| TC-58 | AC-10.1 / FR-10 | 并行上限设为 2 | [cargo] 调度单测；[UI] 启动 3 个不同项目的运行 | 无 | 前 2 个同时进行且输出互不串扰；第 3 个显示"排队中"；释放许可后按序启动 | 超过上限并发、输出串扰、无排队状态时失败 |
| TC-59 | AC-10.2 / FR-10 | 项目是 git 仓库且已有一个进行中的运行 | [cargo] worktree 单测（临时仓库）；[UI] 启动第二个运行并确认 | 无 | 提示将使用独立 worktree；确认后创建分支 `workbench/<run-id>` 与 worktree；Agent 在 worktree 内工作；主工作区 `git status` 无新增改动 | 两运行写同一目录、主工作区出现改动、分支名不符时失败 |
| TC-60 | AC-10.3 / FR-10 | 两个运行进行中 | [cargo] 调度单测；[UI] 取消其中一个 | 无 | 运行列表同时显示多个状态；取消其中一个不影响另一个；被取消运行的进程被清理 | 取消一个连带另一个、进程残留、状态不同步时失败 |
| TC-61 | AC-10.4 / FR-10 | 非 git 项目已有一个运行 | [UI] 启动第二个运行看提示与按钮 | 无 | 提示"需要 Git 仓库才能并行"并提供"初始化 Git"按钮 | 直接失败无提示、无初始化入口时失败 |
| TC-62 | AC-11.1 / FR-11 | 运行正在执行命令 | [UI] 打开底部"运行"Tab 观察 | 无 | 实时显示每条命令（命令行、cwd、开始时间）与输出流；结束显示退出码与耗时 | 无 cwd/开始时间、无退出码/耗时、输出不流式时失败 |
| TC-63 | AC-11.2 / FR-11 | 已有门禁结果 | [UI] 打开"门禁"Tab，点复制 | 无 | 列出阶段、时间、通过/失败、问题列表；可一键复制 | 无问题列表、复制失败、缺时间时失败 |
| TC-64 | AC-11.3 / FR-11 | 一个已完成的运行 | [cargo] 存储 / trace 单测；[UI] 查看运行详情 trace | 无 | 运行记录含流水线定义及版本、Skill commit、Agent 与模型、各阶段起止时间、轮次、门禁结果，且在追溯信息中可见 | 任一字段缺失时失败 |
| TC-65 | AC-12.1 / FR-12 | 应用已启动 | [cargo] 设置存储单测；[UI] 打开设置看分页，改一项后重启 | 修改后的设置 | 分页为 Agent / Skill 源 / 流水线 / 外观 / 通用；修改即时保存，重启后保留 | 分页缺失、重启丢失时失败 |
| TC-66 | AC-12.2 / FR-12 | 应用已启动 | [UI] 切换主题三态；调节字号至 10、20 及越界值 | 无 | 主题（跟随系统/浅色/深色）切换立即生效；编辑器字号 10～20 可调，越界被拒 | 需重启生效、字号可设 9 或 21 时失败 |
| TC-67 | AC-12.3 / FR-12 | 应用已启动 | [UI] 在通用页设置并行上限与镜像顺序；看语言项 | 无 | 可配置并行上限、镜像顺序；语言项显示"中文（简体）"与"English（即将支持）" | 无镜像顺序配置、语言项缺失时失败 |

### 1.2 接口 / 集成用例（Tauri commands 全表覆盖，TC-68 ～ TC-77）

> 设计 §9.2 全部 59 个对外命令均至少出现下列一条用例的"来源"列；每组为同族命令的契约集成测试。

| 用例 ID | 来源需求/验收标准 | 前置条件 | 步骤 | 输入 | 预期结果 | 失效检测点（实现错成什么样时本用例会失败） |
|---------|-------------------|----------|------|------|----------|--------------------------------------------|
| TC-68 | 接口：list_projects、open_project、remove_recent_project、check_git_repo、detect_project_commands、set_project_commands | 临时目录（git 与非 git 各一，含 Cargo.toml / package.json） | [cargo] 依次 invoke 各命令，对已删除目录查 `list_projects`，对非 git 目录 `check_git_repo`，`set_project_commands` 传全空 | 目录路径；空命令对象 | 返回 ProjectDto（含 exists、name、path、lastOpenedAt）；已删除目录 exists=false；remove 后条目消失；非 git 返回 `{isRepo:false}`；detect 返回可空的 build/lint/test；全空命令合法 | 缺 exists 字段、全空命令被拒、detect 对未知生态报错时失败 |
| TC-69 | 接口：list_agents、refresh_agents、set_agent_settings、get_settings、update_settings | 伪造可执行文件 PATH；已打开项目 | [cargo] invoke 全部命令；`set_agent_settings` 传未知 agentId；`update_settings` 传并行上限 0；`get_settings` 回读 | agentId、settings patch | 返回 AgentStatus[]（id、installed、path、version、login、settings）；refresh 5s 内返回；未知 agentId → AGENT_NOT_FOUND；并行上限 0 → VALIDATION_FAILED；get_settings 返回更新后值 | DTO 字段缺失、非法值被接受、更新后读回旧值时失败 |
| TC-70 | 接口：list_sessions、create_session、list_messages、send_message、stop_message、delete_session | 已打开项目，Agent 可用（假 CLI 夹具） | [cargo] 依次 invoke：create → send → list → stop → send → delete；对不存在 sessionId 调 list_messages；并发第二次 send | 文本消息 | `send_message` 立即返回 `{messageId}` 并发 `agent://event`；stop 后产生 Stopped 事件；delete 级联删除消息与事件；不存在 → SESSION_NOT_FOUND；并发 send → AGENT_BUSY | send 阻塞到回合结束、事件不带 sessionKey、级联未删除、错误码不符时失败 |
| TC-71 | 接口：get_skill_status、pull_skill、check_skill_update、set_skill_source | 本地 bare 仓库夹具充当镜像 | [cargo] pull_skill、check_skill_update；set_skill_source 指向缺 SKILL.md 的目录；两镜像全失败夹具 | source 对象 | pull 返回 SkillStatus 并推进 `skill://status` 进度事件；check_skill_update 返回 up_to_date / update_available；缺 SKILL.md → SKILL_INVALID_DIR；全失败 → SKILL_PULL_FAILED 含 mirrors | 无进度事件、错误码不符、缺文件目录被接受时失败 |
| TC-72 | 接口：list_pipelines、get_pipeline、save_pipeline、set_pipeline_enabled、duplicate_pipeline、validate_pipeline、format_pipeline、parse_pipeline、preview_template | 内置 SpecPilot 定义可用 | [cargo] list/get；save 坏 TOML；save 改内置；duplicate；set_enabled；validate；format→parse 往返；preview_template；get 不存在 id | TOML 字符串、id | list 返回含 enabled / valid 的摘要；坏 TOML → PIPELINE_INVALID 带行列；写内置 → PIPELINE_READ_ONLY；duplicate 生成新 id；validate 返回 ok 与 errors；format 与 parse 往返一致；preview 返回 rendered 与 inputs；不存在 → PIPELINE_NOT_FOUND | 坏 TOML 保存成功、内置可写、往返丢字段、错误无行列时失败 |
| TC-73 | 接口：start_run、list_runs、get_run、cancel_run、resume_run、rollback_run、answer_clarification、resolve_checkpoint、resolve_attention、reset_breaker、cleanup_worktree | 项目与 skill 就绪；构造各运行状态 | [cargo] `start_run`（skill 未就绪与正常）；非法状态调 resume_run / rollback_run；cancel_run；resolve_*；reset_breaker（未熔断）；get_run（存在与不存在）；cleanup_worktree | StartRunRequest 等 | 未就绪 → SKILL_NOT_READY 或 SKILL_FILES_MISSING；正常 start 返回 `{runId}` 并先发 Queued；非法状态 → RUN_STATE_INVALID；cancel 杀进程树；get_run 返回 stages 全部尝试与 trace；不存在 → RUN_NOT_FOUND；cleanup 移除 worktree | preflight 缺失仍建运行、非法操作被接受、cancel 不杀树时失败 |
| TC-74 | 接口：list_command_runs、read_command_output、read_agent_log、list_gate_results | 运行已执行命令、产生门禁结果与 Agent 日志 | [cargo] 依次 invoke；read_command_output 与 read_agent_log 分页读至 eof；read_agent_log 传不存在 id | offset、processRunId | list_command_runs 返回 CommandRunDto[]（命令行、cwd、exitCode、durationMs、skipped）；read_command_output 分页返回 `{chunk, eof}` 且内容已脱敏；read_agent_log 不存在 → LOG_NOT_FOUND；list_gate_results 返回 GateResultDto[] | 未脱敏、分页边界丢数据、缺 skipped 字段时失败 |
| TC-75 | 接口：list_tree、read_file、write_file | 项目含 a.txt、bin.dat、2.1MB 文件、冻结产物 | [cargo] list_tree（showHidden false/true）；read_file 正常、二进制、越界 `../outside`；write_file 正常、陈旧 expectedMtime、冻结路径 | relPath、content、expectedMtime | list_tree 返回条目数组；read 返回 content、eol、mtimeMs、language；二进制 → FILE_BINARY；越界 → PATH_OUTSIDE_PROJECT；mtime 冲突 → FILE_MODIFIED_ON_DISK；冻结 → FILE_FROZEN | 越界可读、二进制崩溃、mtime 不校验、冻结可写时失败 |
| TC-76 | 接口：git_status、git_diff、git_commit、git_discard、git_init、git_branches、git_merge_ff | 临时 git 仓库；非 git 目录 | [cargo] 依次 invoke；非 git 目录调 git_status；对 git_status 各状态；git_commit 无改动；构造合并冲突 | path、message、branch | 非 git → GIT_NOT_REPO；git_init 后 isRepo=true；git_status 返回改动列表；git_diff 对 HEAD 比较；git_commit 返回 shortHash，无改动 → GIT_NOTHING_TO_COMMIT；git_discard 恢复 HEAD；git_branches 返回 current 与 workbench[]；git_merge_ff 无新提交 → GIT_NOTHING_TO_MERGE，非 ff → GIT_NOT_FF，冲突 → GIT_CONFLICT 带 files[] | 放弃后暂存区残留、无新提交仍报 merged、冲突不列出时失败 |
| TC-77 | 接口：terminal_open、terminal_write、terminal_resize、terminal_close | 项目已打开 | [cargo] terminal_open 取 terminalKey；write `pwd\n`；resize；close；再对不存在 key 操作 | terminalKey、data、cols、rows | 返回 `{terminalKey}`；`terminal://output` 推送输出；resize 后 pty 尺寸同步；close 后发 `terminal://closed`；启动失败 → PTY_SPAWN_FAILED | 无输出事件、close 后进程残留、错误码不符时失败 |

### 1.3 非功能与故障注入用例（TC-78 ～ TC-95）

| 用例 ID | 来源需求/验收标准 | 前置条件 | 步骤 | 输入 | 预期结果 | 失效检测点（实现错成什么样时本用例会失败） |
|---------|-------------------|----------|------|------|----------|--------------------------------------------|
| TC-78 | NFR-3 | 项目外有 /tmp/secret.txt；项目内含指向外部的 symlink | [cargo] read_file / write_file 对 `../secret.txt`、symlink、绝对路径；模板 `{{input:../x}}`、`{{skill:../x}}` | 越界路径 | 全部被拒（PATH_OUTSIDE_PROJECT / PATH_OUTSIDE_SKILL），不泄露内容 | 任一越界可读可写、symlink 绕过、模板可读项目外文件时失败 |
| TC-79 | NFR-3 | 夹具输出含 `sk-ant-` 前缀、`ghp_`、`Bearer `、`API_KEY=`、代理 userinfo | [cargo] 经 Redactor 写日志、入库事件、工具输出 | 含凭证的文本 | 落盘文件、数据库与界面显示均为脱敏后文本，原值不出现 | 任一 sink 含原值、只脱敏日志未脱敏事件时失败 |
| TC-80 | NFR-4 | 数据库文件写入垃圾字节 | [cargo] 启动恢复流程 | 损坏 DB 文件 | 检测损坏并备份为 .bak 文件，不静默清空原文件，应用不崩溃 | 直接清空、崩溃、无备份时失败 |
| TC-81 | NFR-4 | 3 个并发写者 | [cargo] 并发各写 1000 条 run_events | 3000 条事件 | 无 SQLITE_BUSY 错误，总数为 3000 | 有写失败、丢行时失败 |
| TC-82 | NFR-4 | 库中写入 Running 运行与 streaming 消息；WaitingCheckpoint 运行 | [cargo] 执行恢复并重载 | 无 | Running 运行 → Interrupted；streaming 消息 → error{INTERRUPTED}；WaitingCheckpoint 原样保留 | 状态不回退、消息永远 pending 时失败 |
| TC-83 | NFR-6 | 损坏行、未知 type、缺字段的 CLI 输出夹具 | [cargo] `parse_line` 逐行解析 | 夹具 JSONL | 不崩溃；未知事件 → Unknown 并原文显示；流不中断 | panic、流中断、未知事件被丢弃时失败 |
| TC-84 | NFR-2 | 全新 app 数据目录 | [UI] 运行 `scripts/perf-smoke.mjs` 冷启动打点（macOS 实测；Windows 由实机回填） | 无 | 冷启动到主界面可交互 ≤ 3s | 超过 3s 时失败 |
| TC-85 | NFR-2 | 生成 1 万文件的临时目录 | [cargo] `workspace::tree::bench_10k --ignored`；[UI] 打开项目计时 | 1 万文件目录 | 文件树遍历与渲染 ≤ 2s | 超过 2s 时失败 |
| TC-86 | NFR-2 | 录制夹具（多段增量） | [cargo] 打点 CLI 增量输出到前端收到事件；[UI] 观察端到端延迟 | 夹具流 | Agent 流式输出端到端延迟 ≤ 300ms | 超过 300ms 时失败 |
| TC-87 | NFR-5 | 全量代码已就绪 | [cargo] `cargo fmt --check`、`cargo clippy -- -D warnings`、`npx tsc --noEmit`、`npx eslint .`、`cargo llvm-cov --summary`、`npx vitest run --coverage` | 无 | 全部退出码 0；核心模块（状态机、门禁、事件解析、Skill 源、worktree、路径/平台工具、store、redact）行覆盖率 ≥ 70% | 任一非 0 或覆盖率低于 70% 时失败 |
| TC-88 | NFR-7 | 全量前端源码 | [vitest] 断言 en-US 键集合等于 zh-CN、错误码/问题码/跳过码/attention 每值有键；运行 `node scripts/check-i18n.mjs` 及 `--fixture` 植入中文 JSX | 夹具 | 扫描退出码 0，植入夹具时脚本报错；键集合相等 | 漏报硬编码中文、缺键、键集合不等时失败 |
| TC-89 | NFR-8 | 应用已启动 | [vitest] 快捷键注册表断言全部快捷键；AsyncBadge 三态渲染；[UI] 依快捷键表逐项触发 | 无 | SRS 3.2 快捷键表全部可触发；异步操作有进行中/成功/失败三态反馈 | 快捷键缺失、无三态反馈时失败 |
| TC-90 | NFR-1 | macOS 与 Windows runner | CI 在 macOS 与 Windows 矩阵跑 fmt、clippy、test、vitest、tsc、eslint、`tauri build` 冒烟 | 无 | 两平台 job 全绿 | 任一平台失败、workflow 只在单平台跑时失败 |
| TC-91 | NFR-1 | Windows 实机（用户）与安装包 | [win] 安装包安装启动；npm 安装的 claude.cmd/codex.cmd 被探测；终端中文；含空格与中文的路径；worktree 并行 | 安装包 | 安装、启动、Agent 探测、终端中文、中文路径与 worktree 均正常 | 任一场景异常时失败 |
| TC-92 | NFR-3 | 应用运行中 | [UI] 抓包确认外联 | 无 | 除 Skill 拉取时访问镜像外无任何外联（无遥测、无自动更新） | 出现未声明外联时失败 |
| TC-93 | NFR-3 | 子进程启动夹具 | [cargo] 断言子进程环境变量：`HTTP(S)_PROXY`、`ALL_PROXY`、`NO_PROXY`、`TMPDIR`、`TEMP`、`TMP`、`LANG`、`LC_*`、`HOME`、`USERPROFILE`、`PATH` 保留；凭证仅按 agent 前缀透传 | 无 | 白名单变量透传；无关凭证变量不透传 | 代理变量被剥导致 clone/CLI 失败、无关凭证泄漏时失败 |
| TC-94 | NFR-3 | 无 | [UI] 逐项触发危险操作：放弃更改、删除会话、开启"完全自动"、合并分支覆盖、清理 worktree | 无 | 每项均弹出二次确认框，确认后才执行 | 任一操作无需确认直接执行时失败 |
| TC-95 | NFR-4 | 存在运行中的 Agent、命令、终端进程 | [cargo] 取消运行、命令超时、关闭应用后查进程表（unix pgrep / windows tasklist） | 无 | 无残留进程；取消与超时状态正确落盘 | 有僵尸进程、状态未落盘时失败 |

| TC-96 | 回填 BUG-02（AC-4.5 / AC-4.7） | 临时目录启动 watcher | [cargo] 启动 `workspace::watch::spawn_watcher`，写入 a.txt，等待合并回调 | 写入 a.txt | 回调（200ms 合并后）包含 `a.txt` | 未监听/未合并/未回调时失败（复现 BUG-02：监听未实现） |
| TC-97 | 回填 BUG-04（AC-7.6） | 源目录含 SKILL.md、references/ 与 .git/ | [cargo] 调 `skill::snapshot_skill` 复制到目标目录 | 源目录 | 目标含 SKILL.md 与 references/ 文件，且不含 `.git` | 未复制或复制了 .git 时失败（复现 BUG-04：无运行期快照） |
| TC-98 | 回填 BUG-09（NFR-4） | 数据库文件写入非 SQLite 字节 | [cargo] `Store::open` 后执行一次 upsert | 损坏的 specpilot.db | 原文件被重命名为 `.bak-*` 备份，新库可正常读写 | 崩溃/清空原文件/无备份时失败（复现 BUG-09） |
| TC-99 | 回填 BUG-11（AC-8.12 / NFR-4） | 会话含 streaming 与 done 两条消息 | [cargo] `Store::recover_messages` | 无 | streaming → status=error、error_code=INTERRUPTED；done 保持 | streaming 永远悬挂时失败（复现 BUG-11） |
| TC-100 | 回填 BUG-10（NFR-4） | 文件库 + 3 个线程 | [cargo] 3 线程各写 300 条 `run_events` | 900 条事件 | 无 SQLITE_BUSY 错误，总数 900 | 有写失败/丢行时失败（复现 BUG-10） |

| TC-101 | 回填 BUG-03（AC-6.3） | unix 终端启动 `sh -c "sleep 30 & sleep 30 & wait"` | [cargo] 记录 pty 子进程 pid，`session.kill()` 后轮询 `libc::kill(pid, 0)` | 无 | 3 秒内进程组消失（killpg SIGTERM→SIGKILL） | 子进程残留时失败（复现 BUG-03） |
| TC-102 | 回填 BUG-05（AC-8.11） | 临时 docs/x.md 含二级与三级标题 | [cargo] `resolve_summary_source` 对 `doc:…\#功能需求` 与 `doc:…@3:已按默认值处理的假设` | 摘要源字符串 | 命中时返回正文且 missing=false；缺文件时 missing=true | 抽取错误或缺失判断错误时失败（复现 BUG-05） |
| TC-103 | 回填 BUG-06（AC-9.2） | 内置 SpecPilot 定义 | [cargo] `format_pipeline` 序列化 → `parse_definition` 重解析 → validate | Definition JSON | 重新解析成功、阶段数一致、校验零错误 | 序列化丢失字段/校验失败时失败（复现 BUG-06） |
| TC-104 | 回填 BUG-07（AC-8.11） | 迷你流水线跑到 test 阶段 | [cargo] 引擎 `RunCommand::Rollback("req")` | 无 | 目标及之后阶段重置为 Pending，status=Running，重入 req | 阶段未重置/仍停在 test 时失败（复现 BUG-07） |
| TC-105 | 回填 BUG-07（AC-10.2） | 临时仓库创建 `workbench/r-del` worktree 后移除 | [cargo] `gitx::branch_delete` | 分支名 | 分支列表中不再包含该分支 | 分支残留时失败（复现 BUG-07） |
| TC-106 | 回填 BUG-08（TC-74） | 文本含 ASCII 与中文 | [cargo] `slice_chunk` 偏移分片与越界 | 文本、offset、max | 分片正确、eof 判断正确、越界返回空+eof | 分片错位/中文截断/越界死循环时失败（复现 BUG-08） |
| TC-107 | 回填 BUG-12（NFR-2，TC-85） | 临时目录生成 10,000 个文件（100 目录×100 文件） | [cargo] `bench_tree_10k` 计时 `list_tree_entries` | 1 万文件目录 | 遍历耗时 ≤ 2000ms（实测 30ms） | 超过 2s 时失败（复现 BUG-12 文件树基准缺失） |
| TC-108 | 回填 BUG-12（NFR-2，TC-86） | 批处理器（33ms 间隔） | [vitest] 真实定时器 push 一项并计时到 emit | 一项事件 | 投递延迟 < 300ms（实测 ~33ms） | 超过 300ms 时失败（复现 BUG-12 流式延迟无基准） |
| TC-109 | 回填 BUG-13（NFR-8，TC-89） | 无 | [vitest] `HOTKEY_TABLE` 覆盖 SRS 3.2 快捷键表，`matchHotkey`/`hotkeyOf` 行为断言 | KeyLike 事件 | 8 个快捷键齐全；Mod+K/Escape 等匹配正确；未知键返回 null | 快捷键缺失或匹配错误时失败（复现 BUG-13） |
| TC-110 | 回填 BUG-14（NFR-3，TC-94） | 无 | [vitest] mock `window.confirm` 断言 `confirmDanger` 返回值与传参；各危险操作均调用该助手 | 提示文案 | 确认/取消分别返回 true/false，且以文案调用 confirm | 危险操作绕过确认时失败（复现 BUG-14） |

## 2. 需求覆盖矩阵

### 2.1 验收标准覆盖（67 条）

| 验收标准编号 | 对应用例 ID | 覆盖情况 |
|--------------|-------------|----------|
| AC-1.1 | TC-01 | ✅ 已覆盖 |
| AC-1.2 | TC-02 | ✅ 已覆盖 |
| AC-1.3 | TC-03 | ✅ 已覆盖 |
| AC-1.4 | TC-04 | ✅ 已覆盖 |
| AC-2.1 | TC-05 | ✅ 已覆盖 |
| AC-2.2 | TC-06 | ✅ 已覆盖 |
| AC-2.3 | TC-07 | ✅ 已覆盖 |
| AC-2.4 | TC-08 | ✅ 已覆盖 |
| AC-3.1 | TC-09 | ✅ 已覆盖 |
| AC-3.2 | TC-10 | ✅ 已覆盖 |
| AC-3.3 | TC-11 | ✅ 已覆盖 |
| AC-3.4 | TC-12 | ✅ 已覆盖 |
| AC-3.5 | TC-13 | ✅ 已覆盖 |
| AC-3.6 | TC-14 | ✅ 已覆盖 |
| AC-3.7 | TC-15 | ✅ 已覆盖 |
| AC-3.8 | TC-16 | ✅ 已覆盖 |
| AC-4.1 | TC-17 | ✅ 已覆盖 |
| AC-4.2 | TC-18 | ✅ 已覆盖 |
| AC-4.3 | TC-19 | ✅ 已覆盖 |
| AC-4.4 | TC-20 | ✅ 已覆盖 |
| AC-4.5 | TC-21 | ✅ 已覆盖 |
| AC-4.6 | TC-22 | ✅ 已覆盖 |
| AC-4.7 | TC-23 | ✅ 已覆盖 |
| AC-4.8 | TC-24 | ✅ 已覆盖 |
| AC-5.1 | TC-25 | ✅ 已覆盖 |
| AC-5.2 | TC-26 | ✅ 已覆盖 |
| AC-5.3 | TC-27 | ✅ 已覆盖 |
| AC-5.4 | TC-28 | ✅ 已覆盖 |
| AC-5.5 | TC-29 | ✅ 已覆盖 |
| AC-6.1 | TC-30 | ✅ 已覆盖 |
| AC-6.2 | TC-31 | ✅ 已覆盖 |
| AC-6.3 | TC-32 | ✅ 已覆盖 |
| AC-7.1 | TC-33 | ✅ 已覆盖 |
| AC-7.2 | TC-34 | ✅ 已覆盖 |
| AC-7.3 | TC-35 | ✅ 已覆盖 |
| AC-7.4 | TC-36 | ✅ 已覆盖 |
| AC-7.5 | TC-37 | ✅ 已覆盖 |
| AC-7.6 | TC-38 | ✅ 已覆盖 |
| AC-8.1 | TC-39 | ✅ 已覆盖 |
| AC-8.2 | TC-40 | ✅ 已覆盖 |
| AC-8.3 | TC-41 | ✅ 已覆盖 |
| AC-8.4 | TC-42 | ✅ 已覆盖 |
| AC-8.5 | TC-43 | ✅ 已覆盖 |
| AC-8.6 | TC-44 | ✅ 已覆盖 |
| AC-8.7 | TC-45 | ✅ 已覆盖 |
| AC-8.8 | TC-46 | ✅ 已覆盖 |
| AC-8.9 | TC-47 | ✅ 已覆盖 |
| AC-8.10 | TC-48 | ✅ 已覆盖 |
| AC-8.11 | TC-49 | ✅ 已覆盖 |
| AC-8.12 | TC-50 | ✅ 已覆盖 |
| AC-8.13 | TC-51 | ✅ 已覆盖 |
| AC-8.14 | TC-52 | ✅ 已覆盖 |
| AC-9.1 | TC-53 | ✅ 已覆盖 |
| AC-9.2 | TC-54 | ✅ 已覆盖 |
| AC-9.3 | TC-55 | ✅ 已覆盖 |
| AC-9.4 | TC-56 | ✅ 已覆盖 |
| AC-9.5 | TC-57 | ✅ 已覆盖 |
| AC-10.1 | TC-58 | ✅ 已覆盖 |
| AC-10.2 | TC-59 | ✅ 已覆盖 |
| AC-10.3 | TC-60 | ✅ 已覆盖 |
| AC-10.4 | TC-61 | ✅ 已覆盖 |
| AC-11.1 | TC-62 | ✅ 已覆盖 |
| AC-11.2 | TC-63 | ✅ 已覆盖 |
| AC-11.3 | TC-64 | ✅ 已覆盖 |
| AC-12.1 | TC-65 | ✅ 已覆盖 |
| AC-12.2 | TC-66 | ✅ 已覆盖 |
| AC-12.3 | TC-67 | ✅ 已覆盖 |

### 2.2 需求覆盖矩阵

| 需求编号 | 对应用例 ID | 覆盖情况 |
|----------|-------------|----------|
| FR-1 | TC-01、TC-02、TC-03、TC-04 | ✅ 已覆盖 |
| FR-2 | TC-05、TC-06、TC-07、TC-08 | ✅ 已覆盖 |
| FR-3 | TC-09、TC-10、TC-11、TC-12、TC-13、TC-14、TC-15、TC-16 | ✅ 已覆盖 |
| FR-4 | TC-17、TC-18、TC-19、TC-20、TC-21、TC-22、TC-23、TC-24 | ✅ 已覆盖 |
| FR-5 | TC-25、TC-26、TC-27、TC-28、TC-29 | ✅ 已覆盖 |
| FR-6 | TC-30、TC-31、TC-32 | ✅ 已覆盖 |
| FR-7 | TC-33、TC-34、TC-35、TC-36、TC-37、TC-38 | ✅ 已覆盖 |
| FR-8 | TC-39、TC-40、TC-41、TC-42、TC-43、TC-44、TC-45、TC-46、TC-47、TC-48、TC-49、TC-50、TC-51、TC-52 | ✅ 已覆盖 |
| FR-9 | TC-53、TC-54、TC-55、TC-56、TC-57 | ✅ 已覆盖 |
| FR-10 | TC-58、TC-59、TC-60、TC-61 | ✅ 已覆盖 |
| FR-11 | TC-62、TC-63、TC-64 | ✅ 已覆盖 |
| FR-12 | TC-65、TC-66、TC-67 | ✅ 已覆盖 |
| NFR-1 | TC-90、TC-91 | ✅ 已覆盖 |
| NFR-2 | TC-84、TC-85、TC-86 | ✅ 已覆盖 |
| NFR-3 | TC-78、TC-79、TC-92、TC-93、TC-94 | ✅ 已覆盖 |
| NFR-4 | TC-80、TC-81、TC-82、TC-95 | ✅ 已覆盖 |
| NFR-5 | TC-87 | ✅ 已覆盖 |
| NFR-6 | TC-83 | ✅ 已覆盖 |
| NFR-7 | TC-88 | ✅ 已覆盖 |
| NFR-8 | TC-89 | ✅ 已覆盖 |

> 接口覆盖：设计 §9.2 的 59 个 Tauri commands 全部出现在 TC-68 ～ TC-77 的来源列（核对脚本：从 02-design.md §9.2 提取命令名并在本文档搜索，0 缺失）。

## 3. 非功能需求验证安排

| NFR 编号 | 验证方式 | 对应用例 ID / 手段 |
|----------|----------|--------------------|
| NFR-1 跨平台 | 双平台 CI 矩阵（macOS + Windows）+ Windows 实机冒烟 | TC-90、TC-91 |
| NFR-2 性能 | 冷启动打点、1 万文件临时目录实测、流式时间戳差 | TC-84、TC-85、TC-86 |
| NFR-3 安全 | 越界单测、脱敏单测、抓包、环境变量断言、危险操作确认 | TC-78、TC-79、TC-92、TC-93、TC-94 |
| NFR-4 可靠性 | 故障注入（损坏 DB、并发写、重启恢复、取消清理） | TC-80、TC-81、TC-82、TC-95 |
| NFR-5 可维护性与质量 | 真实运行 fmt / clippy / tsc / eslint / 覆盖率工具看退出码与数值 | TC-87 |
| NFR-6 兼容容错 | 解析器喂损坏 / 未知事件夹具 | TC-83 |
| NFR-7 国际化 | i18n 扫描脚本 + 键集合断言 + 中文夹具 | TC-88 |
| NFR-8 可用性 | 快捷键注册表 + 三态组件单测 + 界面走查 | TC-89 |

**本环境无法自动验证、需外部条件的项**（与 SRS 5.1 一致）：

| 项 | 所需条件 | 说明 |
|----|----------|------|
| Windows 界面实机行为、安装包、WebView2 | 用户 Windows 实机（已有） | TC-08、TC-91 由用户实机执行；本机 macOS 不可自动验证 |
| GitHub Actions 双平台矩阵 | 仓库推送到 GitHub（需用户授权） | TC-90 在推送后执行；推送前标注"待推送验证" |
| Windows 性能数值 | Windows 实机 | TC-84 的 Windows 数值由实机回填 |

**界面人工检查点清单**（阶段 4 降级留待验收时逐项核对）：TC-01、TC-02、TC-03、TC-04、TC-16、TC-18、TC-23、TC-24、TC-28、TC-31、TC-42、TC-47、TC-49、TC-57、TC-61、TC-62、TC-63、TC-65、TC-66、TC-67、TC-94。

## 4. 用例变更记录

> 冻结规则：进入编码后不得因实现细节修改用例。仅两种变更允许登记于此：①发现用例本身有错时修正；②阶段 4 缺陷修复后，回填一条能复现该缺陷的新用例（与测试报告缺陷表双向引用）——这是冻结集查漏补缺的合法入口，严禁借"变更"之名把断言改成迁就实现的行为。

| 日期 | 用例 | 变更 | 原因 |
|------|------|------|------|
| 2027-01-01 | TC-96 | 新增：文件监听合并回调（workspace::watch 测试） | 阶段 4 缺陷 BUG-02 关闭回填（AC-4.5/4.7） |
| 2027-01-01 | TC-97 | 新增：Skill 快照复制（排除 .git） | 阶段 4 缺陷 BUG-04 关闭回填（AC-7.6） |
| 2027-01-01 | TC-98 | 新增：损坏数据库备份重建 | 阶段 4 缺陷 BUG-09 关闭回填（NFR-4） |
| 2027-01-01 | TC-99 | 新增：streaming 消息恢复为 INTERRUPTED | 阶段 4 缺陷 BUG-11 关闭回填（AC-8.12） |
| 2027-01-01 | TC-100 | 新增：并发写 run_events 无 BUSY | 阶段 4 缺陷 BUG-10 关闭回填（NFR-4） |
| 2027-01-01 | TC-101 | 新增：终端 killpg 清理进程组 | 阶段 4 缺陷 BUG-03 关闭回填（AC-6.3） |
| 2027-01-01 | TC-102 | 新增：检查点摘要源抽取（# 与 @3:） | 阶段 4 缺陷 BUG-05 关闭回填（AC-8.11） |
| 2027-01-01 | TC-103 | 新增：流水线 format/parse 往返 | 阶段 4 缺陷 BUG-06 关闭回填（AC-9.2） |
| 2027-01-01 | TC-104 | 新增：引擎 Rollback 重置阶段 | 阶段 4 缺陷 BUG-07 关闭回填（AC-8.11） |
| 2027-01-01 | TC-105 | 新增：git 删除 workbench 分支 | 阶段 4 缺陷 BUG-07 关闭回填（AC-10.2） |
| 2027-01-01 | TC-106 | 新增：日志/命令输出分片读取 | 阶段 4 缺陷 BUG-08 关闭回填（TC-74） |
| 2027-01-01 | TC-107 | 新增：1 万文件树遍历 ≤2s 基准 | 阶段 4 缺陷 BUG-12 关闭回填（NFR-2） |
| 2027-01-01 | TC-108 | 新增：流式批处理延迟 <300ms 基准 | 阶段 4 缺陷 BUG-12 关闭回填（NFR-2） |
| 2027-01-01 | TC-109 | 新增：快捷键表与匹配器测试 | 阶段 4 缺陷 BUG-13 关闭回填（NFR-8） |
| 2027-01-01 | TC-110 | 新增：危险操作确认助手测试 | 阶段 4 缺陷 BUG-14 关闭回填（NFR-3） |

## 5. 产出物自检

- [x] 用例在编码前生成，来源仅为 SRS/设计，未参考任何实现代码
- [x] 每条用例有唯一 ID、明确的前置条件、步骤、输入与可观察的预期结果
- [x] 覆盖矩阵无缺口：每条验收标准与可验证 NFR 至少对应一条用例（67/67 AC + 12 FR + 8 NFR）
- [x] 边界、异常、失败场景用例已覆盖，不只写正常路径（TC-12、14、21、22、34、47、50、78～95）
- [x] 设计接口定义表中的每个对外接口至少一条用例（59 个 Tauri commands 全部覆盖，TC-68～TC-77）
- [x] 每条用例的"失效检测点"成立：能指出至少一种具体实现错误会使该用例失败
- [x] 性能/容量/并发类用例写明了数据量级与负载构造方式（TC-81 三个写者各 1000 条；TC-84 冷启动；TC-85 生成 1 万文件临时目录；TC-86 夹具流打点；TC-58 并发上限 2 起 3 个运行）
- [x] 全部用例可通过外部可观察行为执行（真实命令 / 真实子进程 / 真实调用方代码；UI 人工检查点已列清单），不依赖读取内部实现
