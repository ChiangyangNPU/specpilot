//! CLI 跨平台发现：显式路径 → PATH（Windows 展开 PATHEXT）→ npm 全局 bin → 固定候选。
//!
//! @author chiangyang

use std::path::{Path, PathBuf};

/// Unix 平台兜底候选目录（`~/` 前缀按 `HOME` 展开）。
///
/// @author chiangyang
#[cfg(not(windows))]
const FIXED_CANDIDATES_UNIX: &[&str] = &[
    "/usr/local/bin",
    "/opt/homebrew/bin",
    "~/.local/bin",
    "~/.npm-global/bin",
];

/// agent id → 可执行文件名。DeepSeek Harness 的命令是 `dsh`，其余 agent 与 id 同名。
///
/// @author chiangyang
pub fn cli_name(agent_id: &str) -> &str {
    match agent_id {
        "deepseek" => "dsh",
        other => other,
    }
}

/// PATH 中可执行文件查找（Windows 上按 PATHEXT 后缀展开）。
///
/// @author chiangyang
pub fn find_in_path(name: &str, path_var: &str) -> Option<PathBuf> {
    let mut exts: Vec<String> = if cfg!(windows) {
        let pathext =
            std::env::var("PATHEXT").unwrap_or_else(|_| ".COM;.EXE;.BAT;.CMD".to_string());
        pathext
            .split(';')
            .filter(|s| !s.is_empty())
            .map(|s| s.to_ascii_lowercase())
            .collect()
    } else {
        vec![String::new()]
    };
    // Windows 上 npm 的全局 bin 会同时生成无扩展名的 sh shim 与 .cmd：
    // 前者 is_file() 为真却无法执行（os error 193），所以无扩展名只允许自带扩展名的名称按原名匹配。
    if !cfg!(windows) || Path::new(name).extension().is_some() {
        exts.insert(0, String::new());
    }
    for dir in std::env::split_paths(path_var) {
        for ext in &exts {
            let mut fname = name.to_string();
            if !ext.is_empty() && !fname.to_ascii_lowercase().ends_with(ext.as_str()) {
                fname.push_str(ext);
            }
            let cand = dir.join(&fname);
            if cand.is_file() && is_executable_candidate(&cand) {
                return Some(cand);
            }
        }
    }
    None
}

/// 判断候选路径是否可执行（Unix 检查可执行位；Windows 仅检查是文件）。
///
/// @author chiangyang
fn is_executable_candidate(p: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::metadata(p)
            .map(|m| m.permissions().mode() & 0o111 != 0)
            .unwrap_or(false)
    }
    #[cfg(windows)]
    {
        p.is_file()
    }
}

/// 自定义 PATH 参数的查找（测试用；不读 `which` crate 以保持行为可测）。
///
/// @author chiangyang
pub fn find_cli(name: &str, path_var: Option<&str>) -> Option<PathBuf> {
    let path = match path_var {
        Some(p) => p.to_string(),
        None => crate::platform::env::augmented_path(&std::env::var("PATH").unwrap_or_default()),
    };
    if let Some(found) = find_in_path(name, &path) {
        return Some(found);
    }
    if let Ok(found) = which::which(name) {
        return Some(found);
    }
    #[cfg(not(windows))]
    {
        let home = std::env::var("HOME").ok();
        for base in FIXED_CANDIDATES_UNIX {
            let dir = if let Some(rest) = base.strip_prefix("~/") {
                match &home {
                    Some(h) => PathBuf::from(h).join(rest),
                    None => continue,
                }
            } else {
                PathBuf::from(base)
            };
            let cand = dir.join(name);
            if is_executable_candidate(&cand) {
                return Some(cand);
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_executable_in_custom_path() {
        let dir = tempfile::tempdir().unwrap();
        let bin = dir.path().join("fakeclaude");
        std::fs::write(&bin, "#!/bin/sh\necho fake\n").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        #[cfg(not(unix))]
        {
            // Windows: 生成 .cmd
            let bin = dir.path().join("fakeclaude.cmd");
            std::fs::write(&bin, "@echo off\r\necho fake\r\n").unwrap();
        }
        let path = dir.path().to_string_lossy().to_string();
        let found = find_cli("fakeclaude", Some(&path));
        assert!(found.is_some(), "should find fakeclaude in custom path");
        let not_found = find_cli("definitely-not-a-real-cli-xyz", Some(&path));
        assert!(not_found.is_none());
    }

    #[test]
    fn missing_returns_none() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().to_string_lossy().to_string();
        assert!(find_cli("nope-xyz-123", Some(&path)).is_none());
    }

    #[cfg(windows)]
    #[test]
    fn windows_skips_extensionless_npm_shim_in_favor_of_cmd() {
        // npm 在 Windows 全局 bin 同时生成无扩展名 sh shim 与 .cmd，只有 .cmd 可执行
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("fakeclaude"), "#!/bin/sh\necho fake\n").unwrap();
        std::fs::write(
            dir.path().join("fakeclaude.cmd"),
            "@echo off\r\necho fake\r\n",
        )
        .unwrap();
        let path = dir.path().to_string_lossy().to_string();
        let found = find_cli("fakeclaude", Some(&path)).unwrap();
        assert_eq!(found.extension().unwrap(), "cmd", "picked: {found:?}");
        // 自带扩展名的名称仍按原名直接匹配
        let exact = find_cli("fakeclaude.cmd", Some(&path)).unwrap();
        assert_eq!(exact.file_name().unwrap(), "fakeclaude.cmd");
    }

    #[test]
    fn cli_name_maps_deepseek_to_dsh() {
        assert_eq!(cli_name("deepseek"), "dsh");
        assert_eq!(cli_name("claude"), "claude");
        assert_eq!(cli_name("codex"), "codex");
        // 查找时按映射后的名字命中
        let dir = tempfile::tempdir().unwrap();
        let bin = dir.path().join("dsh");
        std::fs::write(&bin, "#!/bin/sh\necho dsh\n").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        #[cfg(not(unix))]
        {
            std::fs::write(dir.path().join("dsh.cmd"), "@echo off\r\necho dsh\r\n").unwrap();
        }
        let path = dir.path().to_string_lossy().to_string();
        assert!(find_cli(cli_name("deepseek"), Some(&path)).is_some());
        assert!(find_cli("deepseek", Some(&path)).is_none());
    }
}
