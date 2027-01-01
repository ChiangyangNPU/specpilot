//! 自绘标题栏的窗口控制命令（Windows/Linux 按钮调用；macOS 走系统红绿灯）。

#[tauri::command]
pub fn win_minimize(window: tauri::WebviewWindow) {
    let _ = window.minimize();
}

#[tauri::command]
pub fn win_max_toggle(window: tauri::WebviewWindow) {
    if window.is_maximized().unwrap_or(false) {
        let _ = window.unmaximize();
    } else {
        let _ = window.maximize();
    }
}

#[tauri::command]
pub fn win_close(window: tauri::WebviewWindow) {
    let _ = window.close();
}
