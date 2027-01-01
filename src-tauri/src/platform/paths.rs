//! 路径规范化与越界防护。
//!
//! Windows 规则（4.9.6，可跨平台单测）：
//! - 去 `\\?\` 扩展长度前缀；UNC 形式 `\\?\UNC\server\share` 还原为 `\\server\share`
//! - 盘符统一大写
//! - 比较时大小写不敏感
//!
//! 越界防护：`resolve_under` 拒绝绝对路径、`..` 逃逸、符号链接逃逸与不存在路径的祖先逃逸。
//!
//! @author chiangyang

use std::path::{Component, Path, PathBuf};

use crate::error::{AppError, AppResult, ErrorCode};

/// 纯字符串的 Windows 规范化（可在任意平台单测）。
///
/// @author chiangyang
pub fn normalize_windows_str(input: &str) -> String {
    let mut t = input.replace('/', "\\");
    if let Some(rest) = t.strip_prefix("\\\\?\\UNC\\") {
        t = format!("\\\\{rest}");
    } else if let Some(rest) = t.strip_prefix("\\\\?\\") {
        t = rest.to_string();
    }
    let bytes = t.as_bytes();
    if bytes.len() >= 2 && bytes[1] == b':' && (bytes[0] as char).is_ascii_lowercase() {
        let mut chars = t.chars();
        let first = chars.next().unwrap_or('c').to_ascii_uppercase();
        t = format!("{first}{}", chars.as_str());
    }
    t
}

/// 词法规范化：折叠 `.` 与可消解的 `..`（不访问文件系统）。
///
/// @author chiangyang
pub fn normalize_lexical(p: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for comp in p.components() {
        match comp {
            Component::CurDir => {}
            Component::ParentDir => {
                if !out.pop() {
                    // 无可消解的父目录时保留 `..`
                    out.push("..");
                }
            }
            other => out.push(other.as_os_str()),
        }
    }
    if out.as_os_str().is_empty() {
        out.push(".");
    }
    out
}

/// 去掉 Windows verbatim 前缀（`\\?\`），非 Windows 下原样返回。
///
/// @author chiangyang
pub fn strip_verbatim(p: &Path) -> PathBuf {
    #[cfg(windows)]
    {
        let s = p.to_string_lossy();
        if s.starts_with("\\\\?\\") {
            return PathBuf::from(normalize_windows_str(&s));
        }
    }
    p.to_path_buf()
}

/// 路径等价比较：Windows 大小写不敏感；其他平台按词法规范化比较。
///
/// @author chiangyang
pub fn same_path(a: &Path, b: &Path) -> bool {
    #[cfg(windows)]
    {
        // 先折叠 . / ..，再做 Windows 规范化（分隔符、verbatim、盘符）并忽略大小写
        let a_norm = normalize_windows_str(&normalize_lexical(a).to_string_lossy());
        let b_norm = normalize_windows_str(&normalize_lexical(b).to_string_lossy());
        a_norm.to_lowercase() == b_norm.to_lowercase()
    }
    #[cfg(not(windows))]
    {
        normalize_lexical(a) == normalize_lexical(b)
    }
}

/// 尽量规范化路径（解析符号链接）；路径不存在时退化为词法规范化。
///
/// @author chiangyang
fn canonical_or_lexical(p: &Path) -> PathBuf {
    std::fs::canonicalize(p).unwrap_or_else(|_| normalize_lexical(p))
}

/// 最近的已存在祖先是否（规范化后）仍位于 base 内。
///
/// @author chiangyang
fn ancestor_within_base(base_canon: &Path, lexical: &Path) -> bool {
    let mut probe = lexical.to_path_buf();
    // 向上找到最近存在的祖先并 canonicalize，检测目标尚未创建时经由符号链接目录的逃逸
    loop {
        if probe.exists() {
            return match std::fs::canonicalize(&probe) {
                Ok(c) => c.starts_with(base_canon),
                Err(_) => false,
            };
        }
        if !probe.pop() {
            return false;
        }
    }
}

/// 把 `rel` 解析到 `base` 之下；越界返回 `code` 指定的错误。
///
/// 拒绝：绝对路径 / 带盘符前缀、词法逃逸（`..`）、符号链接逃逸、不存在目标的祖先逃逸。
///
/// @author chiangyang
pub fn resolve_under(base: &Path, rel: &str, code: ErrorCode) -> AppResult<PathBuf> {
    let rel_path = Path::new(rel);
    // 绝对路径或带盘符前缀一律拒绝
    if rel_path.is_absolute() || matches!(rel_path.components().next(), Some(Component::Prefix(_)))
    {
        return Err(AppError::new(code, format!("path is absolute: {rel}")));
    }

    let base_canon = canonical_or_lexical(base);
    let joined = base_canon.join(rel_path);
    let lexical = normalize_lexical(&joined);

    if !lexical.starts_with(&base_canon) {
        return Err(AppError::new(code, format!("path escapes base: {rel}")));
    }
    if !ancestor_within_base(&base_canon, &lexical) {
        return Err(AppError::new(code, format!("symlink escapes base: {rel}")));
    }
    Ok(lexical)
}

/// 解析项目相对路径（错误码固定为 PATH_OUTSIDE_PROJECT）。
///
/// @author chiangyang
pub fn resolve_in_project(root: &Path, rel: &str) -> AppResult<PathBuf> {
    resolve_under(root, rel, ErrorCode::PathOutsideProject)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_normalization_removes_verbatim_and_uppercases_drive() {
        assert_eq!(
            normalize_windows_str("\\\\?\\c:\\work\\a.txt"),
            "C:\\work\\a.txt"
        );
        assert_eq!(
            normalize_windows_str("\\\\?\\UNC\\server\\share\\a.txt"),
            "\\\\server\\share\\a.txt"
        );
        assert_eq!(normalize_windows_str("c:/work/a.txt"), "C:\\work\\a.txt");
        assert_eq!(normalize_windows_str("D:\\WORK\\A.TXT"), "D:\\WORK\\A.TXT");
    }

    #[test]
    fn lexical_normalization_collapses_dot_segments() {
        assert_eq!(
            normalize_lexical(Path::new("/a/./b/../c")),
            PathBuf::from("/a/c")
        );
        assert_eq!(normalize_lexical(Path::new("a/../b")), PathBuf::from("b"));
        assert_eq!(normalize_lexical(Path::new("..")), PathBuf::from(".."));
    }

    #[test]
    fn resolve_under_accepts_simple_and_dotted_inside_paths() {
        let base = tempfile::tempdir().unwrap();
        let p = resolve_under(base.path(), "a/b.txt", ErrorCode::PathOutsideProject).unwrap();
        assert_eq!(p, base.path().canonicalize().unwrap().join("a/b.txt"));
        let p2 = resolve_under(base.path(), "./x/../y.txt", ErrorCode::PathOutsideProject).unwrap();
        assert!(p2.ends_with("y.txt"));
    }

    #[test]
    fn resolve_under_rejects_parent_escape_and_absolute() {
        let base = tempfile::tempdir().unwrap();
        let err = resolve_under(base.path(), "../outside.txt", ErrorCode::PathOutsideProject)
            .unwrap_err();
        assert_eq!(err.code, ErrorCode::PathOutsideProject);
        let err =
            resolve_under(base.path(), "/etc/passwd", ErrorCode::PathOutsideProject).unwrap_err();
        assert_eq!(err.code, ErrorCode::PathOutsideProject);
        let err = resolve_under(
            base.path(),
            "a/../../outside.txt",
            ErrorCode::PathOutsideSkill,
        )
        .unwrap_err();
        assert_eq!(err.code, ErrorCode::PathOutsideSkill);
    }

    #[cfg(unix)]
    #[test]
    fn resolve_under_rejects_symlink_escape() {
        let base = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        std::fs::write(outside.path().join("secret.txt"), "top secret").unwrap();
        std::os::unix::fs::symlink(outside.path(), base.path().join("link")).unwrap();
        let err = resolve_under(
            base.path(),
            "link/secret.txt",
            ErrorCode::PathOutsideProject,
        )
        .unwrap_err();
        assert_eq!(err.code, ErrorCode::PathOutsideProject);
    }

    #[test]
    fn same_path_compares_lexically() {
        assert!(same_path(Path::new("/a/b/../c"), Path::new("/a/c")));
        assert!(!same_path(Path::new("/a/c"), Path::new("/a/d")));
    }
}
