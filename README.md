# SpecPilot

[简体中文](README.md) | [English](README-EN.md)

> 个人研发工作台——一个跨平台（macOS + Windows）的 Tauri 2 桌面应用：打开一个项目目录，选择本机已登录的 Agent CLI（Claude Code / Codex），即可对话式提问、一句话按 SpecPilot 流水线自动开发，并全程树形浏览与编辑代码。

**状态：阶段 4 收尾（版本 0.0.1，尚未发版）。** 自动测试与签名构建已通过，正在进行检查点 2 人工验收（GUI 走查 / 真实 CLI 端到端 / Windows 实机）。

本项目用 SpecPilot 流水线开发自身，产物链在 [docs/](docs/)：

- 项目约束 [docs/00-constitution.md](docs/00-constitution.md)
- 产品设计文档 / 需求基线 [docs/01-srs.md](docs/01-srs.md)
- 技术设计 [docs/02-design.md](docs/02-design.md)（含评审记录 [docs/02-design-review.md](docs/02-design-review.md)）
- 任务清单 [docs/03-tasks.md](docs/03-tasks.md)
- 冻结测试用例 [docs/04-test-cases.md](docs/04-test-cases.md)
- 开发文档 [docs/05-dev-doc.md](docs/05-dev-doc.md)
- 测试报告 [docs/06-test-report.md](docs/06-test-report.md)
- 经验复盘 [docs/lessons.md](docs/lessons.md)
- 提交推送规则 [docs/git-multi-remote.md](docs/git-multi-remote.md)（Gitee `master` / GitHub `main`，单推送与双推送）
- 打包发布指南 [docs/打包发布.md](docs/打包发布.md)（开发检查、打包命令、更新签名、CI 发布）

流水线知识来自 skill 仓库，本仓库不包含 skill 内容（应用运行时从远程拉取；开发调试用本地副本 `../spec-pilot-skill-local/`）：
[Gitee](https://gitee.com/ChiangyangNPU/spec-pilot) · [GitHub](https://github.com/ChiangyangNPU/spec-pilot)

## 功能概览

### 工作台与文件

- 三栏圆角卡片布局（左会话栏 / 中间主区 / 右侧文件树与 Git 面板），栏间分隔条可拖拽调整宽度并持久化；左右侧栏均可一键显示/隐藏并记住状态
- 打开项目目录、最近项目列表（SQLite 持久化）、失效目录提示与移除
- `.gitignore` 感知的**目录层级文件树**：按目录折叠/展开（状态持久化）、路径过滤（自动展开命中路径）、显示/隐藏 `node_modules` 开关
- CodeMirror 6 多标签编辑器（按语言高亮、⌘/Ctrl+S 保存、未保存圆点、外部变更自动重载）
- 快速打开（⌘/Ctrl+K 模糊搜索文件）
- Git 改动面板（改动列表、与 HEAD 的 diff、放弃更改、提交、初始化 Git、worktree 分支合并/清理）
- 内置多终端标签（xterm.js + portable-pty，可新建/切换/关闭单个终端，切换标签保留 shell 会话）

### Agent 与对话

- 本机 Agent 探测：`claude` / `codex` 的安装路径、版本、登录态、沙箱能力提示；GUI 启动时自动补齐 PATH（支持 Homebrew / npm 安装的 CLI）
- Codex 自定义供应商登录判定：兼容 CC Switch 写入的 `~/.codex/config.toml`（`experimental_bearer_token` / `env_key` / `requires_openai_auth = false`），不再误报未登录
- 流式对话：选 Agent 新建会话，Markdown 渲染、工具调用卡片（类型/目标/状态/退出码/输出）、停止生成；会话与消息持久化到 SQLite

### SpecPilot 流水线

- 一句话需求 → 启动运行 → 阶段条按 uiGroup 聚合推进；澄清卡片、检查点面板（确认/要求修改/接受 BLOCKED）、熔断面板（新指引清零）、Agent 实况流、门禁与命令记录 Tab
- TOML 流水线定义解析/校验、内置 SpecPilot 19 阶段定义；自定义流水线可在设置中新建/编辑/校验/复制/启停
- worktree 并行隔离（`workbench/<run-id>`）、并发上限排队、阶段快照提交、合并/清理
- Skill 源管理：设置页可拉取（Gitee→GitHub 镜像兜底）、检查更新、设为本地目录；每次运行保存 Skill 快照
- 运行审计与恢复：`run_events` 事件、命令/日志分片读取、退出时标记中断并可从断点续跑、待人工介入动作（重试/跳过/视为完成/作为澄清继续）
- Rust 原生门禁引擎（与 skill 仓库 `specpilot.py` 对齐，含四项缺陷修正）

### 界面与体验

- 自绘标题栏：不显示产品名，只显示应用图标；Mac 保留系统红绿灯并在右侧镜像放置「主题切换 + 图标」，Windows/Linux 在左侧镜像放置「图标 + 主题切换」并自绘最小化/最大化/关闭按钮；标题栏可拖拽、双击最大化
- 主题系统：6 套配色预设（简约白 / 深色 / 护眼米黄 / 护眼绿 / 液态玻璃 / 液态玻璃 Pro）+ 深浅模式（跟随系统/浅色/深色），标题栏主题按钮一键切换并持久化
- 中间四页签（对话/流水线/编辑器/终端）各自带主题色背景与选中高亮；右键菜单提供新建会话、保存/关闭文件、终端新建/关闭、刷新运行列表
- 设置弹窗（TMD 风格）：标题栏拖拽移动、固定宽高、单列滚动 + 左侧导航自动联动（scroll-spy）；外观 / Agent / Skill 源 / 流水线 / 通用 / 更新 / 关于
- 中英文语言切换（设置 → 通用 → 语言，实时生效并持久化）；快捷键帮助弹窗（`Mod+/` 或标题栏键盘按钮）
- 关于页：软件/版本/版权/邮箱 `chiangyangnpu@163.com`/GitHub/Gitee/MIT 许可/第三方组件清单；外链由系统默认程序打开
- 应用图标：`src/assets/mark.svg` 为唯一矢量源（纸飞机），Tauri CLI 导出 PNG / ICO / ICNS 与 Windows Store 图标

### 应用内更新

- 设置 → 更新：启动时自动检查开关、检查更新按钮、状态文案、当前版本号、立即更新/立即重启
- `tauri-plugin-updater` + minisign 签名校验；Gitee（主）→ GitHub（备）双源端点
- 支持 `-Fix-N` 热修复版本比较（`0.0.1 → 0.0.1-Fix-1 → 0.0.1-Fix-2`，按数字递增；beta/rc 不推给正式版）
- 下载完成安装后、重启前发 `update://save-request` 握手，自动保存所有未保存编辑器标签（5 秒超时放行）
- Mac 无 Apple 签名：应用为 Tauri ad-hoc 签名，更新包由 minisign 私钥签名、客户端内置公钥验签（与 TMD 工程一致）

### 工程与质量

- Rust 测试 161 例（158 单元 + 3 夹具集成）、前端 vitest 49 例；fmt、clippy、tsc、eslint、check-i18n、生产构建与签名构建全绿；核心模块行覆盖率均 ≥70%（详见 docs/06-test-report.md）
- 性能冒烟：`node scripts/perf-smoke.mjs`（1 万文件树 ≤2s、流式延迟 ≤300ms、冷启动到首帧可交互 ≤3s，macOS 实测 985ms）
- 提交前门禁 `.githooks/pre-commit`（Rust 改动跑 fmt，前端/脚本改动跑 tsc）
- 发布链路：`.github/workflows/release.yml`（tag `v*` 触发双平台签名构建、生成 `latest.json`、发布 GitHub/Gitee Release）

## 平台与安装说明

- **macOS**：Tauri 构建产物为 ad-hoc 签名，未做 Apple 公证；首次从网页下载安装的 `.dmg` 可能被 Gatekeeper 拦截，需到「系统设置 → 隐私与安全性」放行或右键打开。
- **Windows**：原生 CLI 与原生打包（NSIS 安装包），不使用 WSL。
- **Agent CLI 准备**：SpecPilot 只调用本机已安装的 CLI，不内置凭证。
  - Claude Code：按 [官方文档](https://docs.anthropic.com/en/docs/claude-code) 安装并登录（如 `claude auth status` 可查看状态）；
  - Codex：按 [openai/codex](https://github.com/openai/codex) 安装并登录（`codex login`），或使用 CC Switch 配置自定义供应商（SpecPilot 自动识别）。

## 快速开始

```bash
npm install
npm run tauri dev
```

开发检查、打包命令、更新签名与发布流程见 [docs/打包发布.md](docs/打包发布.md)；
仓库提交与推送规则（Gitee/GitHub 双远程、单推送/双推送）见 [docs/git-multi-remote.md](docs/git-multi-remote.md)。

## License

MIT
