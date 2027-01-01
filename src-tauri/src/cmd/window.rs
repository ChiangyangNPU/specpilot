//! 自绘标题栏的窗口控制命令（Windows/Linux 按钮调用；macOS 走系统红绿灯）。
//! 另含 `report_ready`：前端首帧可交互后的冷启动打点。
//!
//! @author chiangyang

/// 最小化发起调用的窗口。
///
/// @author chiangyang
#[tauri::command]
pub fn win_minimize(window: tauri::WebviewWindow) {
    let _ = window.minimize();
}

/// 在最大化与还原之间切换发起调用的窗口（失败如不支持时静默忽略）。
///
/// @author chiangyang
#[tauri::command]
pub fn win_max_toggle(window: tauri::WebviewWindow) {
    if window.is_maximized().unwrap_or(false) {
        let _ = window.unmaximize();
    } else {
        let _ = window.maximize();
    }
}

/// 关闭发起调用的窗口（关闭失败时静默忽略）。
///
/// @author chiangyang
#[tauri::command]
pub fn win_close(window: tauri::WebviewWindow) {
    let _ = window.close();
}

/// 冷启动打点：前端首帧可交互后调用，返回自进程启动以来的毫秒数；
/// 若设置了 `SPECPILOT_STARTUP_FILE`，同时把 `{"readyMs":N}` 写入该文件
/// （供 `scripts/perf-smoke.mjs` 冷启动测量读取）。
///
/// @author chiangyang
#[tauri::command]
pub fn report_ready() -> u64 {
    let ms = crate::APP_START
        .get()
        .map(|t| t.elapsed().as_millis() as u64)
        .unwrap_or(0);
    if let Ok(path) = std::env::var("SPECPILOT_STARTUP_FILE") {
        if !path.trim().is_empty() {
            let _ = std::fs::write(&path, format!("{{\"readyMs\":{ms}}}"));
        }
    }
    ms
}
