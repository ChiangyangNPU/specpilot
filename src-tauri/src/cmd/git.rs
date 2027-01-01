//! Git 相关 commands：git_status / git_diff / git_commit / git_discard / git_init /
//! git_branches / git_merge_ff。

use std::path::Path;

use serde::{Deserialize, Serialize};
use tauri::State;

use crate::app_state::AppState;
use crate::error::{AppError, AppResult, ErrorCode};
use crate::gitx;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BranchDto {
    pub name: String,
    pub run_id: Option<String>,
    pub run_status: Option<String>,
    pub worktree_path: Option<String>,
    pub ahead_count: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GitBranchesDto {
    pub current: Option<String>,
    pub workbench: Vec<BranchDto>,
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
pub fn git_status(project_id: i64, state: State<'_, AppState>) -> AppResult<gitx::GitStatus> {
    let path = project_path(&state, project_id)?;
    gitx::status(Path::new(&path))
}

#[tauri::command]
pub fn git_diff(
    project_id: i64,
    path: String,
    state: State<'_, AppState>,
) -> AppResult<serde_json::Value> {
    let root = project_path(&state, project_id)?;
    let (diff, is_untracked) = gitx::diff(Path::new(&root), &path)?;
    Ok(serde_json::json!({"diff": diff, "isUntracked": is_untracked}))
}

#[tauri::command]
pub fn git_commit(
    project_id: i64,
    message: String,
    state: State<'_, AppState>,
) -> AppResult<serde_json::Value> {
    let root = project_path(&state, project_id)?;
    let short = gitx::commit(Path::new(&root), &message)?;
    Ok(serde_json::json!({"shortHash": short}))
}

#[tauri::command]
pub fn git_discard(project_id: i64, path: String, state: State<'_, AppState>) -> AppResult<()> {
    let root = project_path(&state, project_id)?;
    gitx::discard(Path::new(&root), &path)
}

#[tauri::command]
pub fn git_init(project_id: i64, state: State<'_, AppState>) -> AppResult<()> {
    let root = project_path(&state, project_id)?;
    gitx::init(Path::new(&root))
}

#[tauri::command]
pub fn git_branches(project_id: i64, state: State<'_, AppState>) -> AppResult<GitBranchesDto> {
    let root = project_path(&state, project_id)?;
    let root = Path::new(&root);
    let current = if gitx::is_repo(root) {
        gitx::current_branch(root)
    } else {
        None
    };
    let workbench = if gitx::is_repo(root) {
        gitx::workbench_branches(root)?
            .into_iter()
            .map(|name| {
                let run_id = name.strip_prefix("workbench/").map(|s| s.to_string());
                BranchDto {
                    name,
                    run_id,
                    run_status: None,
                    worktree_path: None,
                    ahead_count: 0,
                }
            })
            .collect()
    } else {
        Vec::new()
    };
    Ok(GitBranchesDto { current, workbench })
}

#[tauri::command]
pub fn git_merge_ff(
    project_id: i64,
    branch: String,
    state: State<'_, AppState>,
) -> AppResult<gitx::GitMergeResult> {
    let root = project_path(&state, project_id)?;
    gitx::merge_ff(Path::new(&root), &branch)
}
