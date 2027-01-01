//! SpecPilot 桌面端可执行入口：仅转调 `specpilot_lib::run`，不承载业务逻辑。
//!
//! @author chiangyang

// Prevents an additional console window on Windows in release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

/// 程序入口：交给 `specpilot_lib::run` 完成 Tauri 应用装配与事件循环。
///
/// @author chiangyang
fn main() {
    specpilot_lib::run()
}
