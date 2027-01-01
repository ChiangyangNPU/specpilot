//! Tauri commands：项目、工作区、Git、Agent 探测、设置、对话、流水线运行、Skill 源、终端、流水线定义。
//! 各子模块按领域拆分，命令在 `lib.rs` 的 `generate_handler!` 中统一注册。
//!
//! @author chiangyang

pub mod agents;
pub mod chat;
pub mod git;
pub mod pipelines;
pub mod projects;
pub mod runs;
pub mod settings;
pub mod skill;
pub mod terminal;
pub mod window;
pub mod workspace;
