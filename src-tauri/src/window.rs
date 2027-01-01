//! 主窗口创建：自绘标题栏。
//! - macOS：`TitleBarStyle::Overlay` + 隐藏标题，原生红绿灯浮在自绘顶栏左侧
//! - Windows/Linux：`decorations(false)`，窗口按钮由前端自绘（最小化/最大化/关闭）
//!
//! @author chiangyang

/// 创建主窗口（label `main`）：基准尺寸 1400x900、最小 960x600，并按平台套用自绘标题栏方案。
/// 返回创建好的窗口；webview 构建失败时返回 tauri 错误。
///
/// @author chiangyang
pub fn create_main_window(app: &tauri::AppHandle) -> tauri::Result<tauri::WebviewWindow> {
    let builder = tauri::WebviewWindowBuilder::new(app, "main", tauri::WebviewUrl::default())
        .title("SpecPilot")
        .inner_size(1400.0, 900.0)
        .min_inner_size(960.0, 600.0);
    #[cfg(target_os = "macos")]
    let builder = builder
        .title_bar_style(tauri::TitleBarStyle::Overlay)
        .hidden_title(true)
        .traffic_light_position(tauri::LogicalPosition::new(16.0, 25.0));
    #[cfg(not(target_os = "macos"))]
    let builder = builder.decorations(false);
    builder.build()
}
