//! Agent CLI 参数构造（02-design 4.3.6）与 prompt 走 stdin 的约定。
//! 只做参数装配（可单测），进程生命周期在 `cmd/chat.rs` 的异步任务里。
//!
//! @author chiangyang

use std::path::{Path, PathBuf};

/// 构造 `claude` 的 argv（不含可执行文件路径）。
///
/// @author chiangyang
pub fn claude_args(
    model: Option<&str>,
    permission: &str,
    resume_session_id: Option<&str>,
    new_session_id: &str,
) -> Vec<String> {
    let mut args: Vec<String> = vec![
        "--print".into(),
        // 新版 Claude Code 要求 --print 与 --output-format stream-json 必须同时带 --verbose
        "--verbose".into(),
        "--output-format".into(),
        "stream-json".into(),
        "--include-partial-messages".into(),
    ];
    match resume_session_id {
        Some(sid) => {
            args.push("--resume".into());
            args.push(sid.to_string());
        }
        None => {
            args.push("--session-id".into());
            args.push(new_session_id.to_string());
        }
    }
    if let Some(m) = model.filter(|m| !m.trim().is_empty()) {
        args.push("--model".into());
        args.push(m.to_string());
    }
    if permission == "full_auto" {
        args.push("--dangerously-skip-permissions".into());
    } else {
        args.push("--permission-mode".into());
        args.push("acceptEdits".into());
        args.push("--allowedTools".into());
        args.push(
            "Read,Glob,Grep,Edit,Write,MultiEdit,NotebookEdit,Bash,WebFetch,WebSearch".into(),
        );
    }
    args
}

/// 构造 `codex` 的 argv（不含可执行文件路径）；prompt 由末尾 `-` 从 stdin 读取。
///
/// @author chiangyang
pub fn codex_args(
    model: Option<&str>,
    permission: &str,
    resume_session_id: Option<&str>,
    cwd: Option<&str>,
) -> Vec<String> {
    let mut args: Vec<String> = Vec::new();
    let resuming = resume_session_id.is_some();
    match resume_session_id {
        Some(sid) => {
            args.push("exec".into());
            args.push("resume".into());
            args.push(sid.to_string());
            args.push("--json".into());
            args.push("--skip-git-repo-check".into());
        }
        None => {
            args.push("exec".into());
            args.push("--json".into());
            args.push("--skip-git-repo-check".into());
        }
    }
    // codex 0.180 的 `exec resume` 不接受 -C/--cd 与 --sandbox，只能在新会话路径使用
    if !resuming {
        if let Some(c) = cwd {
            args.push("-C".into());
            args.push(c.to_string());
        }
    }
    if let Some(m) = model.filter(|m| !m.trim().is_empty()) {
        args.push("--model".into());
        args.push(m.to_string());
    }
    if permission == "full_auto" {
        args.push("--dangerously-bypass-approvals-and-sandbox".into());
    } else {
        if resuming {
            args.push("-c".into());
            args.push("sandbox_mode=\"workspace-write\"".into());
        } else {
            args.push("--sandbox".into());
            args.push("workspace-write".into());
        }
        args.push("-c".into());
        args.push("approval_policy=\"never\"".into());
    }
    args.push("-".into());
    args
}

/// 运行前的 agent 侧准备：dsh 需要在 `data_dir` 写出叠加到 headless profile 的 patch
/// （恢复凭据存储 + 模型覆盖），返回应传给 `build_args` 的路径；其他 agent 返回 `None`。
///
/// @author chiangyang
pub fn prepare(
    agent_id: &str,
    data_dir: &Path,
    model: Option<&str>,
) -> Result<Option<PathBuf>, String> {
    if agent_id != "deepseek" {
        return Ok(None);
    }
    super::dsh::ensure_patch_file(data_dir, model)
        .map(Some)
        .map_err(|e| format!("dsh patch 写入失败: {e}"))
}

/// 构造 `dsh`（DeepSeek Harness）的 argv：headless profile + `--json` 事件流，prompt 由末尾 `-` 从 stdin 读取。
/// `patch_path` 为叠加到 headless profile 的 patch 文件（恢复凭据存储 + 模型覆盖）；新会话不传
/// `--session-id`（id 由 `session` 事件回报），恢复会话用 `--session-id`；工作目录取进程 cwd。
/// 注意 `--patch` 是 dsh 启动器层的 flag，必须排在 `--json` 等 app 参数之前，否则会被当作 app 的未知选项。
///
/// @author chiangyang
pub fn dsh_args(
    permission: &str,
    resume_session_id: Option<&str>,
    patch_path: Option<&Path>,
) -> Vec<String> {
    let mut args: Vec<String> = vec!["headless".into()];
    if let Some(p) = patch_path {
        args.push("--patch".into());
        args.push(p.to_string_lossy().to_string());
    }
    args.push("--json".into());
    if let Some(sid) = resume_session_id {
        args.push("--session-id".into());
        args.push(sid.to_string());
    }
    args.push("--permission-mode".into());
    args.push(
        if permission == "full_auto" {
            "danger-full-access"
        } else {
            "workspace-write"
        }
        .into(),
    );
    args.push("-".into());
    args
}

/// 按 agent 分派参数构造；`dsh_patch` 仅 deepseek 使用（见 `prepare`）。
///
/// @author chiangyang
pub fn build_args(
    agent_id: &str,
    model: Option<&str>,
    permission: &str,
    resume_session_id: Option<&str>,
    new_session_id: &str,
    cwd: Option<&str>,
    dsh_patch: Option<&Path>,
) -> Vec<String> {
    match agent_id {
        "codex" => codex_args(model, permission, resume_session_id, cwd),
        // dsh 没有 --model 参数，模型经 patch 文件覆盖
        "deepseek" => dsh_args(permission, resume_session_id, dsh_patch),
        _ => claude_args(model, permission, resume_session_id, new_session_id),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn claude_new_session_args() {
        let args = claude_args(Some("claude-x"), "workspace_auto", None, "sid-1");
        assert!(args.contains(&"--print".to_string()));
        assert!(args.contains(&"--verbose".to_string()));
        assert!(args.contains(&"--session-id".to_string()));
        assert!(args.contains(&"sid-1".to_string()));
        assert!(args.contains(&"--model".to_string()));
        assert!(args.contains(&"--permission-mode".to_string()));
        assert!(!args.contains(&"--resume".to_string()));
        assert!(!args.contains(&"--dangerously-skip-permissions".to_string()));
    }

    #[test]
    fn claude_resume_and_full_auto_and_empty_model() {
        let args = claude_args(None, "full_auto", Some("sid-old"), "sid-new");
        assert!(args.contains(&"--resume".to_string()));
        assert!(args.contains(&"sid-old".to_string()));
        assert!(!args.contains(&"--session-id".to_string()));
        assert!(!args.contains(&"--model".to_string()));
        assert!(args.contains(&"--dangerously-skip-permissions".to_string()));
    }

    #[test]
    fn codex_new_and_resume_args() {
        let args = codex_args(Some("gpt-x"), "workspace_auto", None, Some("/work"));
        assert_eq!(args[0], "exec");
        assert!(args.contains(&"--json".to_string()));
        assert!(args.contains(&"--skip-git-repo-check".to_string()));
        assert!(args.contains(&"-C".to_string()));
        assert!(args.contains(&"/work".to_string()));
        assert!(args.contains(&"--sandbox".to_string()));
        assert!(args.contains(&"workspace-write".to_string()));
        assert!(args.contains(&"--model".to_string()));
        assert_eq!(args.last().map(|s| s.as_str()), Some("-"));

        let resume = codex_args(None, "full_auto", Some("sid-1"), Some("/work"));
        assert_eq!(resume[0], "exec");
        assert_eq!(resume[1], "resume");
        assert_eq!(resume[2], "sid-1");
        assert!(resume.contains(&"--dangerously-bypass-approvals-and-sandbox".to_string()));
        assert!(!resume.contains(&"--sandbox".to_string()));
        // codex 0.180 的 resume 不接受 -C，cwd 参数在 resume 路径忽略
        assert!(!resume.contains(&"-C".to_string()));

        let resume_auto = codex_args(None, "workspace_auto", Some("sid-2"), Some("/work"));
        assert!(!resume_auto.contains(&"--sandbox".to_string()));
        assert!(!resume_auto.contains(&"-C".to_string()));
        assert!(resume_auto.contains(&"sandbox_mode=\"workspace-write\"".to_string()));
        assert!(resume_auto.contains(&"approval_policy=\"never\"".to_string()));
    }

    #[test]
    fn dispatch_by_agent() {
        let c = build_args("claude", None, "workspace_auto", None, "n", None, None);
        assert!(c.contains(&"--print".to_string()));
        let x = build_args("codex", None, "workspace_auto", None, "n", None, None);
        assert_eq!(x[0], "exec");
    }

    #[test]
    fn dsh_new_and_resume_args() {
        let patch = Path::new("/data/dsh/headless.patch.yml");
        let args = dsh_args("workspace_auto", None, Some(patch));
        assert_eq!(args[0], "headless");
        // 启动器层的 --patch 必须在 app 参数 --json 之前
        let patch_idx = args.iter().position(|a| a == "--patch").unwrap();
        let json_idx = args.iter().position(|a| a == "--json").unwrap();
        assert!(patch_idx < json_idx, "order: {args:?}");
        assert!(args.contains(&"--json".to_string()));
        assert_eq!(
            args.windows(2).find(|w| w[0] == "--patch"),
            Some(&["--patch".to_string(), patch.to_string_lossy().to_string()][..])
        );
        assert!(!args.contains(&"--session-id".to_string()));
        assert!(args.contains(&"--permission-mode".to_string()));
        assert!(args.contains(&"workspace-write".to_string()));
        assert!(!args.contains(&"danger-full-access".to_string()));
        // prompt 由末尾 `-` 从 stdin 读取
        assert_eq!(args.last().map(|s| s.as_str()), Some("-"));

        let resume = dsh_args("full_auto", Some("session-old"), None);
        assert_eq!(
            resume.windows(2).find(|w| w[0] == "--session-id"),
            Some(&["--session-id".to_string(), "session-old".to_string()][..])
        );
        assert!(resume.contains(&"danger-full-access".to_string()));
        assert!(!resume.contains(&"--patch".to_string()));
        assert_eq!(resume.last().map(|s| s.as_str()), Some("-"));

        // build_args 分派：deepseek 忽略 model / cwd / new_session_id（模型走 patch）
        let d = build_args(
            "deepseek",
            Some("ignored"),
            "workspace_auto",
            None,
            "n",
            Some("/work"),
            Some(patch),
        );
        assert_eq!(d[0], "headless");
        assert!(!d.contains(&"--model".to_string()));
        assert!(!d.contains(&"/work".to_string()));
        assert!(!d.contains(&"n".to_string()));
    }

    #[test]
    fn prepare_only_writes_patch_for_dsh() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(prepare("claude", dir.path(), Some("m")).unwrap(), None);
        assert_eq!(prepare("codex", dir.path(), None).unwrap(), None);
        let p = prepare("deepseek", dir.path(), Some("deepseek-v4-pro"))
            .unwrap()
            .unwrap();
        assert!(p.is_file());
        assert!(std::fs::read_to_string(&p)
            .unwrap()
            .contains("deepseek-v4-pro"));
    }
}
