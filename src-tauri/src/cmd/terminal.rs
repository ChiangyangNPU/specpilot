//! 终端 commands：terminal_open / terminal_write / terminal_resize / terminal_close。

use std::path::PathBuf;

use serde_json::{json, Value};
use tauri::{AppHandle, Emitter, State};

use crate::app_state::AppState;
use crate::error::{AppError, AppResult, ErrorCode};
use crate::platform::shell::default_shell;
use crate::terminal::{spawn_terminal, TerminalSession};

#[tauri::command]
pub fn terminal_open(
    project_id: Option<i64>,
    cols: Option<u16>,
    rows: Option<u16>,
    app: AppHandle,
    state: State<'_, AppState>,
) -> AppResult<Value> {
    let cwd: PathBuf = match project_id {
        Some(pid) => {
            let store = state
                .store
                .lock()
                .map_err(|_| AppError::new(ErrorCode::InternalError, "store lock"))?;
            let row = store.get_project(pid)?.ok_or_else(|| {
                AppError::new(
                    ErrorCode::ProjectNotFound,
                    format!("project not found: {pid}"),
                )
            })?;
            PathBuf::from(row.path)
        }
        None => std::env::var("HOME")
            .or_else(|_| std::env::var("USERPROFILE"))
            .map(PathBuf::from)
            .unwrap_or_else(|_| PathBuf::from(".")),
    };
    if !cwd.is_dir() {
        return Err(AppError::new(
            ErrorCode::IoError,
            format!("cwd missing: {}", cwd.display()),
        ));
    }
    let shell = default_shell();
    let key = uuid::Uuid::new_v4().to_string();
    let key_out = key.clone();
    let app_out = app.clone();
    let session = spawn_terminal(
        &shell.program,
        &shell.args,
        &cwd,
        cols.unwrap_or(80),
        rows.unwrap_or(24),
        move |bytes| {
            let _ = app_out.emit(
                crate::events::TERMINAL_OUTPUT,
                json!({"terminalKey": key_out, "data": String::from_utf8_lossy(&bytes)}),
            );
        },
        {
            let app_closed = app.clone();
            let key_closed = key.clone();
            move |reason| {
                let _ = app_closed.emit(
                    crate::events::TERMINAL_CLOSED,
                    json!({"terminalKey": key_closed, "reason": reason}),
                );
            }
        },
    )
    .map_err(|e| {
        AppError::new(ErrorCode::PtySpawnFailed, e).with_details(json!({"reason": "spawn"}))
    })?;
    let mut map = state
        .terminals
        .lock()
        .map_err(|_| AppError::new(ErrorCode::InternalError, "term lock"))?;
    map.insert(key.clone(), std::sync::Arc::new(session));
    Ok(json!({"terminalKey": key}))
}

fn with_session<T>(
    state: &State<'_, AppState>,
    key: &str,
    f: impl FnOnce(&TerminalSession) -> Result<T, String>,
) -> AppResult<T> {
    let session = {
        let map = state
            .terminals
            .lock()
            .map_err(|_| AppError::new(ErrorCode::InternalError, "term lock"))?;
        map.get(key).cloned()
    };
    match session {
        Some(s) => f(&s).map_err(|e| AppError::new(ErrorCode::InternalError, e)),
        None => Err(AppError::new(
            ErrorCode::ValidationFailed,
            format!("unknown terminal: {key}"),
        )),
    }
}

#[tauri::command]
pub fn terminal_write(
    terminal_key: String,
    data: String,
    state: State<'_, AppState>,
) -> AppResult<()> {
    with_session(&state, &terminal_key, |s| s.write(data.as_bytes()))
}

#[tauri::command]
pub fn terminal_resize(
    terminal_key: String,
    cols: u16,
    rows: u16,
    state: State<'_, AppState>,
) -> AppResult<()> {
    with_session(&state, &terminal_key, |s| s.resize(cols, rows))
}

#[tauri::command]
pub fn terminal_close(terminal_key: String, state: State<'_, AppState>) -> AppResult<()> {
    let session = {
        let mut map = state
            .terminals
            .lock()
            .map_err(|_| AppError::new(ErrorCode::InternalError, "term lock"))?;
        map.remove(&terminal_key)
    };
    if let Some(s) = session {
        s.kill();
    }
    Ok(())
}
