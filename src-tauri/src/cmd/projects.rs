//! 项目相关 commands：list_projects / open_project / remove_recent_project /
//! check_git_repo / detect_project_commands / set_project_commands。

use std::path::Path;

use serde::{Deserialize, Serialize};
use tauri::State;

use crate::app_state::AppState;
use crate::error::{AppError, AppResult, ErrorCode};
use crate::gitx;
use crate::store::ProjectRow;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectCommandsDto {
    pub build: Option<String>,
    pub lint: Option<String>,
    pub test: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectDto {
    pub id: i64,
    pub path: String,
    pub name: String,
    pub exists: bool,
    pub last_opened_at: Option<i64>,
    pub is_git_repo: Option<bool>,
    pub commands: Option<ProjectCommandsDto>,
}

pub fn row_to_dto(row: ProjectRow) -> ProjectDto {
    let exists = Path::new(&row.path).is_dir();
    let is_git_repo = if exists {
        Some(gitx::is_repo(Path::new(&row.path)))
    } else {
        None
    };
    ProjectDto {
        id: row.id,
        path: row.path,
        name: row.name,
        exists,
        last_opened_at: row.last_opened_at,
        is_git_repo,
        commands: Some(ProjectCommandsDto {
            build: row.commands_build,
            lint: row.commands_lint,
            test: row.commands_test,
        }),
    }
}

fn project_path(state: &State<'_, AppState>, project_id: i64) -> AppResult<String> {
    let store = state
        .store
        .lock()
        .map_err(|_| AppError::new(ErrorCode::InternalError, "store lock"))?;
    let row = store.get_project(project_id)?.ok_or_else(|| {
        AppError::new(
            ErrorCode::ProjectNotFound,
            format!("project not found: {project_id}"),
        )
    })?;
    Ok(row.path)
}

#[tauri::command]
pub fn list_projects(state: State<'_, AppState>) -> AppResult<Vec<ProjectDto>> {
    let store = state
        .store
        .lock()
        .map_err(|_| AppError::new(ErrorCode::InternalError, "store lock"))?;
    let rows = store.list_projects()?;
    Ok(rows.into_iter().map(row_to_dto).collect())
}

#[tauri::command]
pub fn open_project(
    path: String,
    app: tauri::AppHandle,
    state: State<'_, AppState>,
) -> AppResult<ProjectDto> {
    let p = Path::new(&path);
    if !p.is_dir() {
        return Err(AppError::new(
            ErrorCode::IoError,
            format!("not a directory: {path}"),
        ));
    }
    let name = p
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or(&path)
        .to_string();
    let row = {
        let store = state
            .store
            .lock()
            .map_err(|_| AppError::new(ErrorCode::InternalError, "store lock"))?;
        store.upsert_project(&path, &name)?
    };
    // 启动文件监听（每个项目一个 watcher；已存在则复用）
    {
        let mut watchers = state
            .watchers
            .lock()
            .map_err(|_| AppError::new(ErrorCode::InternalError, "watchers lock"))?;
        if let std::collections::hash_map::Entry::Vacant(slot) = watchers.entry(row.id) {
            let app_cb = app.clone();
            let pid = row.id;
            if let Ok(w) = crate::workspace::watch::spawn_watcher(
                std::path::Path::new(&row.path),
                move |changes| {
                    use tauri::Emitter;
                    let _ = app_cb.emit(
                        crate::events::WORKSPACE_CHANGED,
                        serde_json::json!({"projectId": pid, "changes": changes}),
                    );
                },
            ) {
                slot.insert(w);
            }
        }
    }
    Ok(row_to_dto(row))
}

#[tauri::command]
pub fn remove_recent_project(project_id: i64, state: State<'_, AppState>) -> AppResult<()> {
    let store = state
        .store
        .lock()
        .map_err(|_| AppError::new(ErrorCode::InternalError, "store lock"))?;
    store.remove_project(project_id)
}

#[tauri::command]
pub fn check_git_repo(project_id: i64, state: State<'_, AppState>) -> AppResult<serde_json::Value> {
    let path = project_path(&state, project_id)?;
    Ok(serde_json::json!({"isRepo": gitx::is_repo(Path::new(&path))}))
}

#[tauri::command]
pub fn detect_project_commands(
    project_id: i64,
    state: State<'_, AppState>,
) -> AppResult<ProjectCommandsDto> {
    let path = project_path(&state, project_id)?;
    let d = crate::commands::detect(Path::new(&path));
    Ok(ProjectCommandsDto {
        build: d.build,
        lint: d.lint,
        test: d.test,
    })
}

#[tauri::command]
pub fn set_project_commands(
    project_id: i64,
    commands: ProjectCommandsDto,
    state: State<'_, AppState>,
) -> AppResult<()> {
    let store = state
        .store
        .lock()
        .map_err(|_| AppError::new(ErrorCode::InternalError, "store lock"))?;
    store.set_project_commands(
        project_id,
        commands.build.as_deref().filter(|s| !s.trim().is_empty()),
        commands.lint.as_deref().filter(|s| !s.trim().is_empty()),
        commands.test.as_deref().filter(|s| !s.trim().is_empty()),
    )
}
