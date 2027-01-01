# AGENTS.md

Codex 等以 AGENTS.md 为项目指令约定的工具，在会话启动时自动读取本文件。

## SpecPilot 完整开发流程

本项目（SpecPilot——个人研发工作台）用 SpecPilot 流水线开发自身。当用户要求"自动开发""完整做一个项目""跑四阶段流水线""跑 SpecPilot"，或希望 AI 端到端完成"需求分析 → 设计 → 编码 → 测试"时：

**阅读 [../spec-pilot-skill-local/.agents/skills/spec-pilot/SKILL.md](../spec-pilot-skill-local/.agents/skills/spec-pilot/SKILL.md) 并严格遵循其中的流水线执行。**

- 该文档是唯一的流程规范：四阶段规则、两个人工检查点、熔断与变更处理都在其中；各阶段产物格式用同目录 `references/` 下的模板；
- 流程要求机械验证（阶段门禁、退出码采集、熔断计数）时，使用 `../spec-pilot-skill-local/orchestrator/specpilot.py`（`gate` / `test` / `reset`），在本仓库根目录运行（产物在 `docs/`）；
- skill 位于同级目录：**本仓库不包含 skill 内容**（产品运行时从远程仓库 https://gitee.com/ChiangyangNPU/spec-pilot / https://github.com/ChiangyangNPU/spec-pilot 拉取）。该目录缺失时，从上述任一地址克隆到 `../spec-pilot-skill-local/`；
- 宿主无子代理能力时，按 SKILL.md"上下文隔离"节的环境降级执行；
- 项目约束见 [docs/00-constitution.md](docs/00-constitution.md)，需求基线见 [docs/01-srs.md](docs/01-srs.md)；中断恢复按 SKILL.md 阶段 0 第 7 条，依据 `docs/` 现有产物与 `03-tasks.md` 勾选状态判定断点；
- 与上述无关的任务，不受本文件约束。
