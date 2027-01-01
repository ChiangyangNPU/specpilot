//! Git 相关 commands：git_status / git_diff / git_commit / git_discard / git_init /
//! git_branches / git_merge_ff。
//! 全部以项目根目录为仓库根，具体 git 操作在 `gitx` 模块。
//!
//! @author chiangyang

use std::path::Path;

use serde::{Deserialize, Serialize};
use tauri::State;

use crate::app_state::AppState;
use crate::error::{AppError, AppResult, ErrorCode};
use crate::gitx;

/// `workbench/*` 分支条目（每个 worktree 运行对应一个 `workbench/<run_id>` 分支）。
///
/// @author chiangyang
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BranchDto {
    /// 分支短名，形如 `workbench/<run_id>`。
    pub name: String,
    /// 分支名去掉 `workbench/` 前缀后的运行 id。
    pub run_id: Option<String>,
    /// 预留字段：对应运行的状态；当前恒为 `None`（未关联运行表）。
    pub run_status: Option<String>,
    /// 预留字段：对应 worktree 的路径；当前恒为 `None`。
    pub worktree_path: Option<String>,
    /// 预留字段：领先主分支的提交数；当前恒为 `0`。
    pub ahead_count: u32,
}

/// 分支列表：当前分支 + 全部 `workbench/*` 分支。
///
/// @author chiangyang
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GitBranchesDto {
    /// 当前分支短名；项目不是 git 仓库时为 `None`。
    pub current: Option<String>,
    /// `workbench/*` 分支；项目不是 git 仓库时为空数组。
    pub workbench: Vec<BranchDto>,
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

/// 项目仓库状态（当前分支、变更列表、冲突文件）；不是 git 仓库时 `isRepo` 为假、其余为空。
///
/// @author chiangyang
#[tauri::command]
pub fn git_status(project_id: i64, state: State<'_, AppState>) -> AppResult<gitx::GitStatus> {
    let path = project_path(&state, project_id)?;
    gitx::status(Path::new(&path))
}

/// 单文件与 HEAD 的统一 diff，返回 `{diff, isUntracked}`；`path` 相对项目根，未跟踪文件以
/// 「全文新增」形式给出且 `isUntracked` 为真。不是 git 仓库返回 `GIT_NOT_REPO`。
///
/// @author chiangyang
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

/// 暂存全部改动并提交，返回 `{shortHash}`；没有可提交内容返回 `GIT_NOTHING_TO_COMMIT`。
///
/// @author chiangyang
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

/// 放弃单个文件的更改：已跟踪文件还原到 HEAD（含暂存区），未跟踪文件直接从磁盘删除。
///
/// @author chiangyang
#[tauri::command]
pub fn git_discard(project_id: i64, path: String, state: State<'_, AppState>) -> AppResult<()> {
    let root = project_path(&state, project_id)?;
    gitx::discard(Path::new(&root), &path)
}

/// 在项目根目录执行 `git init`。
///
/// @author chiangyang
#[tauri::command]
pub fn git_init(project_id: i64, state: State<'_, AppState>) -> AppResult<()> {
    let root = project_path(&state, project_id)?;
    gitx::init(Path::new(&root))
}

/// 返回当前分支与全部 `workbench/*` 分支；项目不是 git 仓库时分别为 `None` 与空数组。
///
/// @author chiangyang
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
                // 分支名约定 workbench/<run_id>（由 worktree_add 创建），去掉前缀即运行 id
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

/// 把指定分支 fast-forward 合并到当前分支。分支没有新提交返回 `GIT_NOTHING_TO_MERGE`；
/// 无法快进返回 `GIT_NOT_FF`；合并冲突时自动 `merge --abort` 并返回 `result = conflict`
/// 及冲突文件列表。
///
/// @author chiangyang
#[tauri::command]
pub fn git_merge_ff(
    project_id: i64,
    branch: String,
    state: State<'_, AppState>,
) -> AppResult<gitx::GitMergeResult> {
    let root = project_path(&state, project_id)?;
    gitx::merge_ff(Path::new(&root), &branch)
}
