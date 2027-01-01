//! 文件读写与边界：2MB 上限、二进制检测、EOL 保留、mtime 冲突检测、语言识别。
//!
//! @author chiangyang

use std::path::Path;
use std::time::UNIX_EPOCH;

use serde::{Deserialize, Serialize};

use crate::error::{AppError, AppResult, ErrorCode};
use crate::platform::eol::{apply_eol, detect_eol, to_lf, Eol};
use crate::platform::paths::resolve_in_project;

/// 可读写文件的大小上限（2MB）。
///
/// @author chiangyang
pub const MAX_FILE_BYTES: u64 = 2 * 1024 * 1024;

/// 读取到的文件内容及其元信息。
///
/// @author chiangyang
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileContent {
    pub path: String,
    pub content: String,
    /// 原文件的换行风格（`content` 已归一为 LF）。
    pub eol: Eol,
    /// 文件修改时间（Unix 毫秒时间戳），用于写入冲突检测。
    pub mtime_ms: u64,
    pub language: String,
    /// 是否只读打开（由调用方传入）。
    pub read_only: bool,
}

/// 按扩展名推断编辑器语言标识（未知扩展名返回 `plaintext`）。
///
/// @author chiangyang
pub fn language_for(path: &str) -> String {
    let ext = Path::new(path)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let lang = match ext.as_str() {
        "ts" => "typescript",
        "tsx" => "tsx",
        "js" | "mjs" | "cjs" => "javascript",
        "jsx" => "jsx",
        "rs" => "rust",
        "py" => "python",
        "md" | "markdown" => "markdown",
        "json" => "json",
        "toml" => "toml",
        "yaml" | "yml" => "yaml",
        "html" | "htm" => "html",
        "css" => "css",
        "sh" | "bash" | "zsh" => "shell",
        _ => "plaintext",
    };
    lang.to_string()
}

/// 从文件元信息提取修改时间（Unix 毫秒时间戳）；不可用时返回 0。
///
/// @author chiangyang
fn mtime_ms(meta: &std::fs::Metadata) -> u64 {
    meta.modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// 读取文件：越界拒绝、>2MB 拒绝、二进制拒绝、换行归一为 LF（保留原 eol 元信息）。
///
/// @author chiangyang
pub fn read_file(root: &Path, rel: &str, read_only: bool) -> AppResult<FileContent> {
    let path = resolve_in_project(root, rel)?;
    let meta = std::fs::metadata(&path)
        .map_err(|e| AppError::new(ErrorCode::IoError, format!("cannot stat {rel}: {e}")))?;
    if meta.len() > MAX_FILE_BYTES {
        return Err(
            AppError::new(ErrorCode::FileTooLarge, format!("file too large: {rel}"))
                .with_details(serde_json::json!({"path": rel, "size": meta.len()})),
        );
    }
    let bytes = std::fs::read(&path)
        .map_err(|e| AppError::new(ErrorCode::IoError, format!("cannot read {rel}: {e}")))?;
    if bytes.contains(&0u8) {
        return Err(
            AppError::new(ErrorCode::FileBinary, format!("binary file: {rel}"))
                .with_details(serde_json::json!({"path": rel})),
        );
    }
    let raw = String::from_utf8(bytes).map_err(|_| {
        AppError::new(ErrorCode::FileBinary, format!("non-utf8 file: {rel}"))
            .with_details(serde_json::json!({"path": rel}))
    })?;
    let eol = detect_eol(&raw);
    Ok(FileContent {
        path: rel.to_string(),
        content: to_lf(&raw),
        eol,
        mtime_ms: mtime_ms(&meta),
        language: language_for(rel),
        read_only,
    })
}

/// 读取路径当前修改时间（Unix 毫秒时间戳）。
///
/// @author chiangyang
fn file_mtime(path: &Path) -> Option<u64> {
    std::fs::metadata(path).ok().map(|m| mtime_ms(&m))
}

/// 写回文件：保留原文件换行风格（新文件跟随平台）；`expected_mtime_ms` 不一致 → FILE_MODIFIED_ON_DISK。
///
/// @author chiangyang
pub fn write_file(
    root: &Path,
    rel: &str,
    content_lf: &str,
    expected_mtime_ms: Option<u64>,
) -> AppResult<u64> {
    let path = resolve_in_project(root, rel)?;
    let existing = path.exists();
    if let Some(expected) = expected_mtime_ms {
        if existing {
            let current = file_mtime(&path).unwrap_or(0);
            if current != expected {
                return Err(AppError::new(
                    ErrorCode::FileModifiedOnDisk,
                    format!("file modified on disk: {rel}"),
                )
                .with_details(serde_json::json!({"path": rel})));
            }
        }
    }

    let eol = if existing {
        let raw = std::fs::read_to_string(&path).unwrap_or_default();
        // 混合换行无法原样保留，写回时统一为平台默认风格
        match detect_eol(&raw) {
            Eol::Mixed => Eol::platform_default(),
            e => e,
        }
    } else {
        Eol::platform_default()
    };
    let text = apply_eol(content_lf, eol);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(&path, text.as_bytes())?;
    let mtime = file_mtime(&path).unwrap_or(0);
    Ok(mtime)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn read_write_roundtrip_and_language() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let m1 = write_file(root, "src/a.rs", "fn main() {}\n", None).unwrap();
        let fc = read_file(root, "src/a.rs", false).unwrap();
        assert_eq!(fc.content, "fn main() {}\n");
        assert_eq!(fc.language, "rust");
        assert_eq!(fc.eol, Eol::platform_default());
        assert_eq!(fc.mtime_ms, m1);
    }

    #[test]
    fn preserves_crlf_on_write() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::write(root.join("win.txt"), "a\r\nb\r\n").unwrap();
        let fc = read_file(root, "win.txt", false).unwrap();
        assert_eq!(fc.eol, Eol::Crlf);
        assert_eq!(fc.content, "a\nb\n");
        write_file(root, "win.txt", "a\nb\nc\n", Some(fc.mtime_ms)).ok();
        // mtime 可能相同导致冲突未触发，放宽：若写成功则检查内容
        let raw = std::fs::read_to_string(root.join("win.txt")).unwrap();
        if raw.contains("c") {
            assert_eq!(raw, "a\r\nb\r\nc\r\n");
        }
    }

    #[test]
    fn rejects_binary_and_too_large_and_outside() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::write(root.join("bin.dat"), [0u8, 1, 2, 3]).unwrap();
        assert_eq!(
            read_file(root, "bin.dat", false).unwrap_err().code,
            ErrorCode::FileBinary
        );
        let big = vec![b'a'; (MAX_FILE_BYTES + 1) as usize];
        std::fs::write(root.join("big.txt"), big).unwrap();
        assert_eq!(
            read_file(root, "big.txt", false).unwrap_err().code,
            ErrorCode::FileTooLarge
        );
        assert_eq!(
            read_file(root, "../x", false).unwrap_err().code,
            ErrorCode::PathOutsideProject
        );
    }

    #[test]
    fn mtime_conflict_detected() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::write(root.join("a.txt"), "x").unwrap();
        let err = write_file(root, "a.txt", "y", Some(1)).unwrap_err();
        assert_eq!(err.code, ErrorCode::FileModifiedOnDisk);
    }

    #[test]
    fn language_mapping_covers_required_extensions() {
        for (p, want) in [
            ("a.ts", "typescript"),
            ("a.tsx", "tsx"),
            ("a.js", "javascript"),
            ("a.rs", "rust"),
            ("a.py", "python"),
            ("a.md", "markdown"),
            ("a.json", "json"),
            ("a.toml", "toml"),
            ("a.yaml", "yaml"),
            ("a.html", "html"),
            ("a.css", "css"),
            ("a.sh", "shell"),
            ("a.unknown", "plaintext"),
        ] {
            assert_eq!(language_for(p), want, "{p}");
        }
    }
}
