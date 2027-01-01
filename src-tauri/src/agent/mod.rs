//! Agent 接入层：统一事件模型 + 两家 CLI 的事件解析、登录判定与参数构造。

pub mod claude;
pub mod codex;
pub mod event;
pub mod login;
pub mod spawn;

pub use event::*;
