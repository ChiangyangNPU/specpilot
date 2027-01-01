//! 工作区 commands：list_tree / read_file / write_file。
//! 读写经 `workspace::fs_ops` 执行，越界路径 / 文件大小 / 二进制 / 换行风格均在那一层处理。
//!
//! @author chiangyang

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use tauri::State;

use crate::app_state::AppState;
use crate::error::{AppError, AppResult, ErrorCode};
use crate::workspace::fs_ops;

/// 文件树条目（扁平列表，由前端按 `path` 组装成树）。
///
/// @author chiangyang
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FileEntryDto {
    /// 相对项目根的路径，分隔符统一为 `/`。
    pub path: String,
    /// 是否为目录。
    pub is_dir: bool,
    /// 文件大小（字节）；目录为 `None`。
    pub size: Option<u64>,
    /// 修改时间，Unix 毫秒；元数据不可读时为 `None`，修改时间不可用时为 `Some(0)`。
    pub mtime_ms: Option<u64>,
}

/// 文件内容（编辑器打开时的模型）。
///
/// @author chiangyang
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FileContentDto {
    /// 相对项目根的路径。
    pub path: String,
    /// 文件正文，换行已归一为 LF（保存时按 `eol` 还原）。
    pub content: String,
    /// 原文件换行风格：`lf` / `crlf` / `mixed`；序列化失败时为 `lf`。
    pub eol: String,
    /// 读取时的修改时间，Unix 毫秒；保存时作为乐观锁的 `expected_mtime` 原样回传。
    pub mtime_ms: u64,
    /// 按扩展名推断的语言 id（如 `typescript` / `rust`），未知扩展名为 `plaintext`。
    pub language: String,
    /// 是否只读打开；本命令固定传 `false`。
    pub read_only: bool,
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

/// 文件树：尊重 .gitignore（containing git repo 或非 git 目录都可）；默认隐藏 .git 与 node_modules。
/// `path` 相对 `root` 且用 `/` 分隔；`.git` 恒不返回，`node_modules` 仅在 `show_hidden` 为真时返回。
/// 收集到 `max_entries` 条即停止遍历（上限作用于排序前）；最终目录在前、文件在后，各自按路径升序。
///
/// @author chiangyang
pub fn list_tree_entries(
    root: &Path,
    show_hidden: bool,
    max_entries: usize,
) -> AppResult<Vec<FileEntryDto>> {
    let root_norm = root.canonicalize().unwrap_or_else(|_| root.to_path_buf());
    // hidden(false)：不做隐藏文件过滤，改由下方手动排除 .git / node_modules（其余点文件需可见）；
    // require_git(false)：非 git 目录也应用 .gitignore；global / exclude 关闭，只认项目内 .gitignore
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

/// 列出项目文件树（扁平列表，最多 20 000 条）；`show_hidden` 为假时过滤 `node_modules`。
/// 项目不存在返回 `PROJECT_NOT_FOUND`。
///
/// @author chiangyang
#[tauri::command]
pub fn list_tree(
    project_id: i64,
    show_hidden: bool,
    state: State<'_, AppState>,
) -> AppResult<Vec<FileEntryDto>> {
    let path = project_path(&state, project_id)?;
    list_tree_entries(Path::new(&path), show_hidden, 20_000)
}

/// 读取项目内文件，返回编辑器模型。`rel_path` 相对项目根；越界、超过 2 MB、二进制或非 UTF-8
/// 文件分别返回 `PATH_OUTSIDE_PROJECT` / `FILE_TOO_LARGE` / `FILE_BINARY`。
///
/// @author chiangyang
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

/// 写回项目内文件，返回写入后的 `{mtimeMs}`（Unix 毫秒）。`content` 为 LF 文本，按原文件换行风格还原
/// （新文件跟随平台）。`expected_mtime` 为打开时读到的 `mtimeMs`：与磁盘不一致返回
/// `FILE_MODIFIED_ON_DISK`，传 `None` 跳过该检查。
///
/// @author chiangyang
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
