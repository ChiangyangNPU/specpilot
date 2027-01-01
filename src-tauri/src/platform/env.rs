//! 子进程环境变量策略（EnvPolicy）：白名单透传 + 按 Agent 放行凭证，避免无关凭证泄漏。
//! 保留代理与编码相关变量（评审 P1-5）：代理用户与中文环境不能被剥坏。
//!
//! @author chiangyang

/// 通用白名单（名称匹配大小写不敏感）。
///
/// @author chiangyang
const COMMON_VARS: &[&str] = &[
    "PATH",
    "HOME",
    "USERPROFILE",
    "USER",
    "LOGNAME",
    "TMPDIR",
    "TEMP",
    "TMP",
    "LANG",
    "SYSTEMROOT",
    "COMSPEC",
    "APPDATA",
    "LOCALAPPDATA",
    "PATHEXT",
    "HTTP_PROXY",
    "HTTPS_PROXY",
    "ALL_PROXY",
    "NO_PROXY",
];

/// 通用前缀白名单（locale 变量 `LC_*`，名称匹配大小写不敏感）。
///
/// @author chiangyang
const COMMON_PREFIXES: &[&str] = &["LC_"];

/// Claude Code 专用凭证与环境变量（仅在 `agent_id` 为 `claude` 时放行）。
///
/// @author chiangyang
const CLAUDE_VARS: &[&str] = &[
    "ANTHROPIC_API_KEY",
    "ANTHROPIC_AUTH_TOKEN",
    "ANTHROPIC_BASE_URL",
    "CLAUDE_CONFIG_DIR",
];

/// Codex 专用凭证与环境变量（仅在 `agent_id` 为 `codex` 时放行）。
///
/// @author chiangyang
const CODEX_VARS: &[&str] = &[
    "OPENAI_API_KEY",
    "OPENAI_BASE_URL",
    "OPENAI_ORG_ID",
    "CODEX_HOME",
];

/// DeepSeek Harness（dsh）：API 密钥与 home 目录（`DSH_HOME`，默认 `~/.dsh`）。
///
/// @author chiangyang
const DEEPSEEK_VARS: &[&str] = &["DEEPSEEK_API_KEY", "DSH_HOME"];

/// 判断变量名是否命中给定列表（大小写不敏感）。
///
/// @author chiangyang
fn matches_list(name: &str, list: &[&str]) -> bool {
    list.iter()
        .any(|allowed| allowed.eq_ignore_ascii_case(name))
}

/// 判断某个环境变量是否允许透传给指定 Agent：通用白名单 + 前缀 + 该 Agent 的专用凭证。
///
/// @author chiangyang
fn allowed(name: &str, agent_id: &str) -> bool {
    if matches_list(name, COMMON_VARS) {
        return true;
    }
    if COMMON_PREFIXES
        .iter()
        .any(|p| name.len() >= p.len() && name[..p.len()].eq_ignore_ascii_case(p))
    {
        return true;
    }
    match agent_id {
        "claude" => matches_list(name, CLAUDE_VARS),
        "codex" => matches_list(name, CODEX_VARS),
        "deepseek" => matches_list(name, DEEPSEEK_VARS),
        _ => false,
    }
}

/// GUI 启动的进程 PATH 往往只有 `/usr/bin:/bin:/usr/sbin:/sbin`，
/// 导致 npm 安装的 node 脚本（如 codex 的 `#!/usr/bin/env node`）或 homebrew 工具找不到。
/// 这里在保留原 PATH 顺序的前提下，补齐常见工具目录。
///
/// @author chiangyang
fn extra_path_dirs() -> Vec<std::path::PathBuf> {
    use std::path::PathBuf;
    let mut dirs: Vec<PathBuf> = vec![
        PathBuf::from("/opt/homebrew/bin"),
        PathBuf::from("/opt/homebrew/sbin"),
        PathBuf::from("/usr/local/bin"),
        PathBuf::from("/usr/local/sbin"),
    ];
    if let Some(home) = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")) {
        let h = PathBuf::from(home);
        dirs.push(h.join(".local/bin"));
        dirs.push(h.join(".npm-global/bin"));
        dirs.push(h.join("Library/pnpm"));
        dirs.push(h.join(".cargo/bin"));
        dirs.push(h.join(".bun/bin"));
        dirs.push(h.join(".volta/bin"));
    }
    // Windows：npm / pnpm 的全局 bin 默认目录
    #[cfg(windows)]
    {
        if let Some(appdata) = std::env::var_os("APPDATA") {
            dirs.push(PathBuf::from(appdata).join("npm"));
        }
        if let Some(local) = std::env::var_os("LOCALAPPDATA") {
            dirs.push(PathBuf::from(local).join("pnpm"));
        }
    }
    dirs
}

/// 在 PATH 末尾补齐缺失的常见工具目录（已存在的目录不重复添加）。
///
/// @author chiangyang
pub fn augmented_path(current: &str) -> String {
    let mut parts: Vec<String> = std::env::split_paths(current)
        .map(|p| p.to_string_lossy().to_string())
        .filter(|p| !p.is_empty())
        .collect();
    for d in extra_path_dirs() {
        if d.is_dir() {
            let s = d.to_string_lossy().to_string();
            if !parts.iter().any(|p| p == &s) {
                parts.push(s);
            }
        }
    }
    match std::env::join_paths(parts.iter().map(|s| s.as_str())) {
        Ok(joined) => joined.to_string_lossy().to_string(),
        Err(_) => current.to_string(),
    }
}

/// 把结果里的 PATH 替换为补齐后的 PATH；若原本没有 PATH 则补一条。
///
/// @author chiangyang
fn apply_path_policy(mut env: Vec<(String, String)>) -> Vec<(String, String)> {
    let mut found = false;
    for (k, v) in env.iter_mut() {
        if k.eq_ignore_ascii_case("PATH") {
            *v = augmented_path(v);
            found = true;
        }
    }
    if !found {
        let base = if cfg!(windows) {
            ""
        } else {
            "/usr/bin:/bin:/usr/sbin:/sbin"
        };
        env.push(("PATH".to_string(), augmented_path(base)));
    }
    env
}

/// 为指定 Agent 构造子进程环境：保留白名单 + 该 Agent 的凭证变量，其余丢弃。
///
/// @author chiangyang
pub fn build_agent_env(agent_id: &str, source: &[(String, String)]) -> Vec<(String, String)> {
    let filtered: Vec<(String, String)> = source
        .iter()
        .filter(|(k, _)| allowed(k, agent_id))
        .cloned()
        .collect();
    apply_path_policy(filtered)
}

/// 普通命令/终端/ git 子进程的环境：仅通用白名单，不带任何 Agent 凭证。
///
/// @author chiangyang
pub fn build_base_env(source: &[(String, String)]) -> Vec<(String, String)> {
    let filtered: Vec<(String, String)> = source
        .iter()
        .filter(|(k, _)| allowed(k, ""))
        .cloned()
        .collect();
    apply_path_policy(filtered)
}

/// 从当前进程环境收集为 `(name, value)` 列表（便于测试替换）。
///
/// @author chiangyang
pub fn current_env() -> Vec<(String, String)> {
    std::env::vars().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn src(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
        pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    }

    #[test]
    fn keeps_proxy_tmpdir_and_locale() {
        let env = src(&[
            ("PATH", "/usr/bin"),
            ("HTTP_PROXY", "http://proxy:8080"),
            ("NO_PROXY", "localhost"),
            ("TMPDIR", "/tmp/x"),
            ("LANG", "zh_CN.UTF-8"),
            ("LC_ALL", "zh_CN.UTF-8"),
        ]);
        let out = build_agent_env("claude", &env);
        let names: Vec<&str> = out.iter().map(|(k, _)| k.as_str()).collect();
        assert!(names.contains(&"PATH"));
        assert!(names.contains(&"HTTP_PROXY"));
        assert!(names.contains(&"NO_PROXY"));
        assert!(names.contains(&"TMPDIR"));
        assert!(names.contains(&"LANG"));
        assert!(names.contains(&"LC_ALL"));
    }

    #[test]
    fn is_case_insensitive_like_windows_env() {
        let env = src(&[("path", "C:\\Windows"), ("http_proxy", "http://p:1")]);
        let out = build_agent_env("codex", &env);
        assert_eq!(out.len(), 2);
    }

    #[test]
    fn strips_unrelated_credentials_and_gates_agent_credentials() {
        let env = src(&[
            ("AWS_SECRET_ACCESS_KEY", "aws"),
            ("GITHUB_TOKEN", "ghp_x"),
            ("ANTHROPIC_API_KEY", "sk-ant-x"),
            ("OPENAI_API_KEY", "sk-openai"),
        ]);
        let claude_out = build_agent_env("claude", &env);
        let claude: Vec<String> = claude_out.iter().map(|(k, _)| k.clone()).collect();
        assert!(claude.contains(&"ANTHROPIC_API_KEY".to_string()));
        assert!(!claude.contains(&"OPENAI_API_KEY".to_string()));
        assert!(!claude.contains(&"AWS_SECRET_ACCESS_KEY".to_string()));
        assert!(!claude.contains(&"GITHUB_TOKEN".to_string()));

        let codex = build_agent_env("codex", &env);
        let names: Vec<String> = codex.iter().map(|(k, _)| k.clone()).collect();
        assert!(names.contains(&"OPENAI_API_KEY".to_string()));
        assert!(!names.contains(&"ANTHROPIC_API_KEY".to_string()));
    }

    #[test]
    fn base_env_never_includes_agent_credentials() {
        let env = src(&[
            ("ANTHROPIC_API_KEY", "x"),
            ("OPENAI_API_KEY", "y"),
            ("PATH", "p"),
        ]);
        let out = build_base_env(&env);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].0, "PATH");
    }

    #[test]
    fn augments_path_with_common_tool_dirs() {
        let out = augmented_path("/usr/bin:/bin");
        assert!(out.starts_with("/usr/bin:/bin"));
        // 本机（macOS homebrew）应能找到 node 所在目录
        if std::path::Path::new("/opt/homebrew/bin").is_dir() {
            assert!(out.contains("/opt/homebrew/bin"));
        }
        // 已包含时不重复
        let out2 = augmented_path(&out);
        let count = out2.matches("/opt/homebrew/bin").count();
        assert!(count <= 1, "duplicate path: {out2}");
    }

    #[test]
    fn agent_env_has_augmented_path_even_when_source_path_is_minimal() {
        let src = vec![
            ("PATH".to_string(), "/usr/bin:/bin".to_string()),
            ("HOME".to_string(), "/Users/x".to_string()),
        ];
        let env = build_agent_env("codex", &src);
        let path = env.iter().find(|(k, _)| k == "PATH").unwrap().1.clone();
        if std::path::Path::new("/opt/homebrew/bin").is_dir() {
            assert!(
                path.contains("/opt/homebrew/bin"),
                "PATH not augmented: {path}"
            );
        }
    }
}
