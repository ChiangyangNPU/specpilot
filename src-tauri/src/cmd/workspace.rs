//! 工作区 commands：list_tree / read_file / write_file。

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use tauri::State;

use crate::app_state::AppState;
use crate::error::{AppError, AppResult, ErrorCode};
use crate::workspace::fs_ops;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FileEntryDto {
    pub path: String,
    pub is_dir: bool,
    pub size: Option<u64>,
    pub mtime_ms: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FileContentDto {
    pub path: String,
    pub content: String,
    pub eol: String,
    pub mtime_ms: u64,
    pub language: String,
    pub read_only: bool,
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

/// 文件树：尊重 .gitignore（containing git repo 或非 git 目录都可）；默认隐藏 .git 与 node_modules。
pub fn list_tree_entries(
    root: &Path,
    show_hidden: bool,
    max_entries: usize,
) -> AppResult<Vec<FileEntryDto>> {
    let root_norm = root.canonicalize().unwrap_or_else(|_| root.to_path_buf());
    let mut builder = ignore::WalkBuilder::new(&root_norm);
    builder
        .hidden(false)
        .git_ignore(true)
        .git_global(false)
        .git_exclude(false)
        .require_git(false)
        .follow_links(false);
    let mut out = Vec::new();
    for entry in builder.build() {
        let Ok(entry) = entry else { continue };
        let path = entry.path();
        if path == root_norm {
            continue;
        }
        let rel = path.strip_prefix(&root_norm).unwrap_or(path);
        let rel_str = rel.to_string_lossy().replace('\\', "/");
        let comps: Vec<&str> = rel
            .components()
            .filter_map(|c| c.as_os_str().to_str())
            .collect();
        if comps.contains(&".git") {
            continue;
        }
        if !show_hidden && comps.contains(&"node_modules") {
            continue;
        }
        let is_dir = entry.file_type().map(|t| t.is_dir()).unwrap_or(false);
        let meta = entry.metadata().ok();
        out.push(FileEntryDto {
            path: rel_str,
            is_dir,
            size: meta.as_ref().filter(|_| !is_dir).map(|m| m.len()),
            mtime_ms: meta.as_ref().map(|m| {
                m.modified()
                    .ok()
                    .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                    .map(|d| d.as_millis() as u64)
                    .unwrap_or(0)
            }),
        });
        if out.len() >= max_entries {
            break;
        }
    }
    out.sort_by(|a, b| b.is_dir.cmp(&a.is_dir).then(a.path.cmp(&b.path)));
    Ok(out)
}

#[tauri::command]
pub fn list_tree(
    project_id: i64,
    show_hidden: bool,
    state: State<'_, AppState>,
) -> AppResult<Vec<FileEntryDto>> {
    let path = project_path(&state, project_id)?;
    list_tree_entries(Path::new(&path), show_hidden, 20_000)
}

#[tauri::command]
pub fn read_file(
    project_id: i64,
    rel_path: String,
    state: State<'_, AppState>,
) -> AppResult<FileContentDto> {
    let root = PathBuf::from(project_path(&state, project_id)?);
    let fc = fs_ops::read_file(&root, &rel_path, false)?;
    Ok(FileContentDto {
        path: fc.path,
        content: fc.content,
        eol: serde_json::to_value(fc.eol)
            .ok()
            .and_then(|v| v.as_str().map(|s| s.to_string()))
            .unwrap_or_else(|| "lf".to_string()),
        mtime_ms: fc.mtime_ms,
        language: fc.language,
        read_only: fc.read_only,
    })
}

#[tauri::command]
pub fn write_file(
    project_id: i64,
    rel_path: String,
    content: String,
    expected_mtime: Option<u64>,
    state: State<'_, AppState>,
) -> AppResult<serde_json::Value> {
    let root = PathBuf::from(project_path(&state, project_id)?);
    let mtime = fs_ops::write_file(&root, &rel_path, &content, expected_mtime)?;
    Ok(serde_json::json!({"mtimeMs": mtime}))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn list_tree_respects_gitignore_and_hidden_dirs() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::write(root.join(".gitignore"), "ignored.txt\n").unwrap();
        std::fs::write(root.join("kept.txt"), "a").unwrap();
        std::fs::write(root.join("ignored.txt"), "b").unwrap();
        std::fs::create_dir_all(root.join("node_modules/pkg")).unwrap();
        std::fs::write(root.join("node_modules/pkg/x.js"), "x").unwrap();
        std::fs::create_dir_all(root.join(".git")).unwrap();
        std::fs::write(root.join(".git/HEAD"), "ref").unwrap();
        let entries = list_tree_entries(root, false, 1000).unwrap();
        let paths: Vec<&str> = entries.iter().map(|e| e.path.as_str()).collect();
        assert!(paths.contains(&"kept.txt"));
        assert!(
            !paths.iter().any(|p| p.contains("ignored.txt")),
            "{paths:?}"
        );
        assert!(
            !paths.iter().any(|p| p.contains("node_modules")),
            "{paths:?}"
        );
        assert!(
            !paths.iter().any(|p| *p == ".git" || p.starts_with(".git/")),
            "{paths:?}"
        );
        let with_hidden = list_tree_entries(root, true, 1000).unwrap();
        assert!(with_hidden.iter().any(|e| e.path.contains("node_modules")));
    }

    #[test]
    #[ignore]
    fn bench_tree_10k() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        for d in 0..100 {
            let sub = root.join(format!("d{d:03}"));
            std::fs::create_dir_all(&sub).unwrap();
            for f in 0..100 {
                std::fs::write(sub.join(format!("f{f:03}.txt")), "x").unwrap();
            }
        }
        let start = std::time::Instant::now();
        let entries = list_tree_entries(root, false, 20_000).unwrap();
        let ms = start.elapsed().as_millis();
        eprintln!("TREE_10K_MS={ms}");
        assert!(
            entries.len() >= 10_000,
            "expected 10k entries, got {}",
            entries.len()
        );
        assert!(ms <= 2000, "tree walk exceeded 2s: {ms}ms");
    }
}
