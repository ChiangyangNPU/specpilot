# 项目约束（Constitution）

> 产生于阶段 0。技术栈边界、规范要点、质量底线——设计（02-design.md）与编码（阶段 3）必须逐条遵守；要改约束先改本文件。
>
> 来源：仓库既有 AGENTS.md / README"定制"节（三层归位）/ .github/workflows/ci.yml / .gitignore，以及用户在阶段 1 澄清中指定的技术选型、代码位置与平台范围。本项目由 SpecPilot 流水线开发自身，流程规则以 skill 仓库的 SKILL.md 为准（运行时拉取，本仓库不保存副本）。

## 技术栈边界

- **桌面框架**：Tauri 2（Rust 后端 + 系统 WebView：macOS WKWebView / Windows WebView2）。不引入 Electron 等其他桌面壳。
- **后端**：Rust stable（本机 1.99），异步运行时 tokio；前后端通信用 Tauri command + event，流式输出一律走 event。
- **前端**：React + TypeScript + Vite；代码编辑器 CodeMirror 6；终端 xterm.js；状态管理轻量库（zustand 或等价）；其余依赖在 02-design 选型并登记，遵循"生态成熟、确实掌握、不追新"。
- **包管理器**：npm（本机无 pnpm/yarn，不引入第二个包管理器）。
- **目标平台**：macOS 13+（Apple Silicon / Intel）与 Windows 10/11 x64，同一源码构建；按**原生 Windows** 设计（PowerShell / `.cmd` shim / CRLF / %APPDATA%），不以 WSL 为前提。
- **Agent 接入**：只通过本机已安装、已登录的 Agent CLI 子进程接入（v1：`claude`、`codex`、`deepseek`——DeepSeek Harness，命令为 `dsh`），以 CLI 的结构化输出流为唯一协议。**不内置模型、不直连模型 API、不保存模型凭证**。
- **Skill 来源**：本仓库**不包含** skill 内容（SKILL.md、模板、orchestrator 均不复制）。运行时从远程仓库拉取到应用数据目录——Gitee `https://gitee.com/ChiangyangNPU/spec-pilot`（分支 `master`）优先、GitHub `https://github.com/ChiangyangNPU/spec-pilot`（分支 `main`）兜底——或由用户指向本地目录。
- **本地存储**：应用数据放系统 app data dir（SQLite：会话/运行/设置；`skills/`：拉取的 skill；`pipelines/`：自定义流水线定义）。项目目录内只写 skill 契约规定的产物（`docs/`、`.pipeline-state.json`）与 git worktree。**除此之外项目目录之外不新建、修改、删除任何路径**（应用数据目录除外）。
- **外部程序依赖**：git（skill 拉取、改动面板、worktree）、用户自装的 Agent CLI。**不依赖 Python**：流水线门禁由 Rust 原生实现。
- **禁止**：遥测与任何未经用户知情的数据外发；在仓库内复制 skill 文件；硬编码 `/` 路径分隔符或平台专属路径。

## 规范要点

- **跨平台**：路径一律用 `Path`；换行不假定 LF（读取兼容 CRLF，写出跟随平台）；子进程在 Windows 上正确解析 `.cmd` / `.exe` shim，在 macOS 上解析 PATH 上的脚本；shell 相关功能按平台选择（macOS `$SHELL` / Windows PowerShell）。
- **三层归位**（继承自 README）：判断性规则写进设计文档或代码注释，结构性要求落到测试，可机械判定的落到 CI 与门禁。
- **流水线机械层在 Rust**：阶段状态机、门禁、修复轮次由工作台持有，不交给 Agent 自觉。门禁行为与 skill 仓库 `orchestrator/specpilot.py` 对齐（同类产物得出同样的通过/失败结论），并在 Rust 版中修正其已知缺陷：否定结论（"不可交付"）误判为通过、BLOCKED 行无"用户接受"通路、覆盖矩阵整行缺失不报、计数被单次成功清零。
- **角色分离由工作台保证**：每个流水线阶段是一个独立、干净上下文的 Agent 会话，输入只有上游产物；冻结用例与对抗式评审的会话不得接触代码或此前对话。
- **错误处理**：Rust 侧 `Result` + 可序列化的用户可读错误；CLI 事件解析失败降级为原文显示，任何子进程故障不得 panic 或拖垮应用；所有异步操作有进行中 / 成功 / 失败三态反馈。
- **代码风格**：`cargo fmt` + `cargo clippy`（`-D warnings`）；前端 eslint + `tsc --noEmit` 零错误；UI 文案集中管理（zh-CN 默认，预留 en-US），组件内不硬编码中文。
- **文档契约**：本仓库的 `docs/` 即 SpecPilot 产物链（00～06 + lessons），与代码同步演进；变更沿文档链向后传播，不允许只改代码。

## 质量底线

- `cargo test` 与前端单测（vitest）**真实运行、退出码 0** 才能进入阶段 4；CI 在 GitHub Actions 的 macOS 与 Windows 双平台矩阵上跑测试与构建。
- 核心模块（流水线状态机、门禁解析、CLI 事件解析、Skill 源管理、worktree 管理、路径/平台工具）每个公共函数至少覆盖正常路径、边界条件、异常场景三类单测。
- 子进程必须可取消、可清理：取消或退出后无残留进程；取消后状态正确落盘。
- 凭证不入盘、不进日志：日志对路径与输出做脱敏，不记录 CLI 的鉴权信息。
- 危险操作（放弃更改、删除会话、开启"完全自动"权限、合并分支覆盖）必须二次确认。
