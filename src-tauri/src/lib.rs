//! SpecPilot —— 个人研发工作台（Tauri 2 后端入口）。
//!
//! @author chiangyang

use std::sync::OnceLock;
use std::time::Instant;

use tauri::Manager;

/// 进程启动时刻（供冷启动打点命令 report_ready 计算耗时）
///
/// @author chiangyang
pub static APP_START: OnceLock<Instant> = OnceLock::new();

pub mod agent;
pub mod app_state;
pub mod cmd;
pub mod commands;
pub mod error;
pub mod events;
pub mod gate;
pub mod gitx;
pub mod logging;
pub mod pipeline;
pub mod platform;
pub mod redact;
pub mod skill;
pub mod store;
pub mod terminal;
pub mod updater;
pub mod window;
pub mod workspace;

/// 读取持久化的「启动时自动检查更新」开关（`app_settings.general.autoCheckUpdate`）；
/// 未设置或解析失败时视为关闭。
///
/// @author chiangyang
fn initial_auto_check_update(state: &app_state::AppState) -> bool {
    state
        .store
        .lock()
        .ok()
        .and_then(|store| store.get_setting("app_settings").ok().flatten())
        .and_then(|raw| serde_json::from_str::<serde_json::Value>(&raw).ok())
        .and_then(|v| {
            v.get("general")
                .and_then(|g| g.get("autoCheckUpdate"))
                .and_then(|b| b.as_bool())
        })
        .unwrap_or(false)
}

/// 装配并启动 Tauri 应用：记录启动时刻 → 初始化日志与 `AppState` → 注册插件（dialog / opener / updater）
/// → 创建主窗口、安排自动更新检查 → 注册全部 command → 进入事件循环。
/// 收到退出事件时终止全部终端进程并取消所有活动运行，避免残留。
///
/// @author chiangyang
pub fn run() {
    let _ = APP_START.set(Instant::now());
    let boot_data_dir = app_state::default_data_dir();
    logging::init(&boot_data_dir);
    tracing::info!(version = env!("CARGO_PKG_VERSION"), "SpecPilot starting");
    let state = app_state::AppState::new_default();
    let auto_check_update = initial_auto_check_update(&state);
    let app = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        // 自动更新：端点与公钥在 tauri.conf.json 的 plugins.updater 配置；
        // 自定义版本比较器让 -Fix-N 热修复能在正式版之上被识别为更新
        .plugin(
            tauri_plugin_updater::Builder::new()
                .default_version_comparator(|current, release| {
                    updater::is_update(&current, &release)
                })
                .build(),
        )
        .setup(move |app| {
            app.manage(updater::UpdaterState::new(auto_check_update));
            window::create_main_window(app.handle())?;
            updater::schedule_auto_check(app.handle().clone());
            Ok(())
        })
        .manage(state)
        .invoke_handler(tauri::generate_handler![
            cmd::projects::list_projects,
            cmd::projects::open_project,
            cmd::projects::remove_recent_project,
            cmd::projects::check_git_repo,
            cmd::projects::detect_project_commands,
            cmd::projects::set_project_commands,
            cmd::workspace::list_tree,
            cmd::workspace::read_file,
            cmd::workspace::write_file,
            cmd::git::git_status,
            cmd::git::git_diff,
            cmd::git::git_commit,
            cmd::git::git_discard,
            cmd::git::git_init,
            cmd::git::git_branches,
            cmd::git::git_merge_ff,
            cmd::agents::list_agents,
            cmd::agents::refresh_agents,
            cmd::agents::set_agent_settings,
            cmd::chat::list_sessions,
            cmd::chat::create_session,
            cmd::chat::list_messages,
            cmd::chat::send_message,
            cmd::chat::stop_message,
            cmd::chat::delete_session,
            cmd::runs::start_run,
            cmd::runs::list_runs,
            cmd::runs::get_run,
            cmd::runs::cancel_run,
            cmd::runs::answer_clarification,
            cmd::runs::resolve_checkpoint,
            cmd::runs::reset_breaker,
            cmd::runs::resolve_attention,
            cmd::runs::resume_run,
            cmd::runs::rollback_run,
            cmd::runs::cleanup_worktree,
            cmd::runs::read_command_output,
            cmd::runs::read_agent_log,
            cmd::runs::list_gate_results,
            cmd::runs::list_command_runs,
            cmd::skill::get_skill_status,
            cmd::skill::pull_skill,
            cmd::skill::check_skill_update,
            cmd::skill::set_skill_source,
            cmd::terminal::terminal_open,
            cmd::terminal::terminal_write,
            cmd::terminal::terminal_resize,
            cmd::terminal::terminal_close,
            cmd::pipelines::list_pipelines,
            cmd::pipelines::get_pipeline,
            cmd::pipelines::save_pipeline,
            cmd::pipelines::set_pipeline_enabled,
            cmd::pipelines::duplicate_pipeline,
            cmd::pipelines::validate_pipeline,
            cmd::pipelines::preview_template,
            cmd::pipelines::parse_pipeline,
            cmd::pipelines::format_pipeline,
            cmd::settings::get_settings,
            cmd::window::win_minimize,
            cmd::window::win_max_toggle,
            cmd::window::win_close,
            cmd::window::report_ready,
            cmd::settings::update_settings,
            updater::update_check,
            updater::update_download,
            updater::update_install,
            updater::update_save_result,
        ])
        .build(tauri::generate_context!())
        .expect("error while building tauri application");
    app.run(|app_handle, event| {
        // 退出钩子：杀全部终端进程组、取消全部活动运行（避免残留进程）
        if let tauri::RunEvent::Exit = event {
            use tauri::Manager;
            if let Some(st) = app_handle.try_state::<app_state::AppState>() {
                if let Ok(mut map) = st.terminals.lock() {
                    for (_, term) in map.drain() {
                        term.kill();
                    }
                }
                if let Ok(map) = st.active_runs.lock() {
                    for tx in map.values() {
                        let _ = tx.send(pipeline::engine::RunCommand::Cancel);
                    }
                }
            }
        }
    });
}
