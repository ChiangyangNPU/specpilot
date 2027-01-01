//! 项目相关 commands：list_projects / open_project / remove_recent_project /
//! check_git_repo / detect_project_commands / set_project_commands。
//!
//! @author chiangyang

use std::path::Path;

use serde::{Deserialize, Serialize};
use tauri::State;

use crate::app_state::AppState;
use crate::error::{AppError, AppResult, ErrorCode};
use crate::gitx;
use crate::store::ProjectRow;

/// 项目的 build / lint / test 命令（shell 命令行字符串，供阶段模板 `{{project.commands.*}}` 使用）。
///
/// @author chiangyang
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectCommandsDto {
    /// 构建命令；未配置为 `None`。
    pub build: Option<String>,
    /// Lint 命令；未配置为 `None`。
    pub lint: Option<String>,
    /// 测试命令；未配置为 `None`。
    pub test: Option<String>,
}

/// 项目 DTO。
///
/// @author chiangyang
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectDto {
    /// 项目 id（SQLite 自增主键）。
    pub id: i64,
    /// 项目根目录路径。
    pub path: String,
    /// 展示名（登记时取目录名）。
    pub name: String,
    /// 目录当前是否存在于磁盘。
    pub exists: bool,
    /// 最近打开时间，Unix 毫秒；从未记录时为 `None`。
    pub last_opened_at: Option<i64>,
    /// 目录是否为 git 仓库；目录不存在时为 `None`。
    pub is_git_repo: Option<bool>,
    /// 项目命令；未探测 / 未配置时各字段为 `None`。
    pub commands: Option<ProjectCommandsDto>,
}

/// 存储行 → DTO，并实时检查目录是否存在及是否为 git 仓库。
///
/// @author chiangyang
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

/// 查项目根路径；项目不存在返回 `PROJECT_NOT_FOUND`。
///
/// @author chiangyang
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

/// 列出全部项目，按最近打开时间倒序（从未打开的排最后）。
///
/// @author chiangyang
#[tauri::command]
pub fn list_projects(state: State<'_, AppState>) -> AppResult<Vec<ProjectDto>> {
    let store = state
        .store
        .lock()
        .map_err(|_| AppError::new(ErrorCode::InternalError, "store lock"))?;
    let rows = store.list_projects()?;
    Ok(rows.into_iter().map(row_to_dto).collect())
}

/// 打开项目：校验目录存在后 upsert 项目记录（刷新 `last_opened_at`），并为该项目启动工作区文件
/// 监听，变更经 `workspace://changed` 推送 `{projectId, changes}`。目录不存在返回 `IO_ERROR`。
///
/// @author chiangyang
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

/// 从最近列表移除项目：只删数据库记录，不动磁盘目录。项目不存在返回 `PROJECT_NOT_FOUND`。
///
/// @author chiangyang
#[tauri::command]
pub fn remove_recent_project(project_id: i64, state: State<'_, AppState>) -> AppResult<()> {
    let store = state
        .store
        .lock()
        .map_err(|_| AppError::new(ErrorCode::InternalError, "store lock"))?;
    store.remove_project(project_id)
}

/// 判断项目目录是否为 git 仓库，返回 `{isRepo}`。
///
/// @author chiangyang
#[tauri::command]
pub fn check_git_repo(project_id: i64, state: State<'_, AppState>) -> AppResult<serde_json::Value> {
    let path = project_path(&state, project_id)?;
    Ok(serde_json::json!({"isRepo": gitx::is_repo(Path::new(&path))}))
}

/// 按生态清单文件探测项目的 build / lint / test 命令（见 `commands::detect`）；只返回结果，不落库。
///
/// @author chiangyang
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

/// 保存项目命令；全空白的值归一为 `None`（即清除该项）。项目不存在返回 `PROJECT_NOT_FOUND`。
///
/// @author chiangyang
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
