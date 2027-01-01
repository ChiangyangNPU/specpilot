# 经验复盘 —— SpecPilot（个人研发工作台）

> 阶段 4 收尾初稿（2027-01-01）。记录本项目用 SpecPilot 流水线自举开发过程中的验证结论、偏差与改进项。

## 1. VA 验证结论摘要

- **VA-1 / VA-2 / VA-6（Agent CLI 行为）**：`claude -p --output-format stream-json --include-partial-messages` 与 `codex exec --json` 均可统一解析为 `AgentEvent`；`codex login status` 退出码不可靠、只输出纯文本，须解析文本并结合 `~/.codex/config.toml`（CC Switch 自定义供应商）判断登录态（BUG-16）。
- **VA-3 / VA-4（续聊与取消）**：`--resume` / `exec resume` 参数已由假 CLI 单测覆盖；真实 CLI 取消/日志回归仍需检查点 2 实测确认（TC-12/95）。
- **VA-5（环境隔离）**：GUI 启动 PATH 极简导致 npm 版 CLI 探测失败（BUG-17），已用白名单 + PATH 补齐策略解决；凭证按 Agent 放行（`CODEX_HOME`、`OPENAI_API_KEY`、`ANTHROPIC_*` 等）。
- **VA-11 / VA-15（平台差异）**：沙箱能力在 macOS/Windows 存在差异，界面展示提示；Windows 实机验证（TC-08/91）待用户执行。

## 2. 缺陷趋势与质量

- 阶段 4 前三轮缺陷 18 → 10 → 0，附加回归 110 条用例；第 3 轮已执行用例通过率 100%（78/78），32 条 BLOCKED 待人工验收。
- 后续 UI 走查新发现并修复：文件树打开视图未切换（BUG-15）、Codex 自定义供应商误判未登录（BUG-16）、GUI PATH 探测失败（BUG-17）；已回填单测（Rust 148 / 前端 49）。
- 门禁引擎与 Python `specpilot.py` 对齐时发现 4 项缺陷（负结论、BLOCKED 处置前缀、覆盖矩阵缺行、轮次计数），已全部修正并有对照测试。

## 3. 估算与过程偏差

- UI 打磨迭代次数显著高于初版估算：经历整体视觉重设计、TMD 风格参考（标题栏/设置/主题）、圆角三栏与交互增强（页签色/右键菜单/多终端/侧栏显隐/目录树）多轮返工；说明桌面端视觉与交互需求最好尽早用真实界面确认。
- 「设置界面交互对齐 TMD」「图标规范化」等需求在实现后通过用户实机对比才收敛，后续应在设计阶段给出可点击原型或截图对照。
- 运行环境因素（crates.io 稀疏索引慢、子代理额度中断、GUI PATH 缺目录）造成额外耗时，已在 `docs/05-dev-doc.md` §8/§10 记录处理方式。
- 跨平台差异只有真跑 CI 才暴露：Windows 分支 `dead_code`、`same_path` 未折叠 `..`、测试仓库 CRLF 断言，以及 Rust 1.101 新 clippy lint；本地通过不代表矩阵通过。

## 4. 做得好的地方

- 纯状态机 + 效果（Effect）分离：流水线引擎、门禁、模板、路径校验等核心逻辑可脱离 Tauri 单测；Rust 148 例 / 前端 49 例提供回归安全网。
- SQLite 持久化 + 启动恢复（运行中断标记/续跑、流式消息恢复、损坏库备份）。
- 应用内更新链路完整复用 TMD 经验：minisign 验签、双源端点、`-Fix-N` 版本比较、保存握手、签名构建脚本与 `latest.json` 工具；公钥/私钥分离不进仓库。

## 5. 待改进项

- 检查点 2 人工验收（GUI 走查、真实 CLI 端到端、Windows 实机）尚未完成，BLOCKED 用例需逐项处置后才能 `gate final`。
- 代码行覆盖率未测量（缺 `cargo-llvm-cov`）；冷启动耗时需桌面会话实测。
- 发布链路（tag → CI 双平台签名构建 → GitHub/Gitee Release 与元数据）尚未实际运行，首次发版前需按 `docs/打包发布.md` §8 回归。
- 后续可补充：语言切换的更多文案校对、Windows 实机自动化冒烟、更新端到端新旧版本升级验证。
