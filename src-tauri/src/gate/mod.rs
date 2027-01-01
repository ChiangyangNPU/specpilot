//! Rust 原生门禁：与 skill 仓库 `orchestrator/specpilot.py` 行为对齐，
//! 并修正四个已知缺陷（否定结论、BLOCKED 接受通路、矩阵整行缺失、轮次计数）。
//!
//! @author chiangyang

pub mod evaluate;
pub mod markdown;
pub mod report;
pub mod spec;

pub use evaluate::{evaluate, final_spec, gate1_spec, gate2_spec, gate3_spec};
pub use spec::{GateContext, GateReport, GateSpec, Problem};
