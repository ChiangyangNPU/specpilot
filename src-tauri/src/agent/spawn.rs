//! Agent CLI 参数构造（02-design 4.3.6）与 prompt 走 stdin 的约定。
//! 只做参数装配（可单测），进程生命周期在 `cmd/chat.rs` 的异步任务里。

/// 构造 `claude` 的 argv（不含可执行文件路径）。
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

/// 按 agent 分派参数构造。
pub fn build_args(
    agent_id: &str,
    model: Option<&str>,
    permission: &str,
    resume_session_id: Option<&str>,
    new_session_id: &str,
    cwd: Option<&str>,
) -> Vec<String> {
    match agent_id {
        "codex" => codex_args(model, permission, resume_session_id, cwd),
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
        let c = build_args("claude", None, "workspace_auto", None, "n", None);
        assert!(c.contains(&"--print".to_string()));
        let x = build_args("codex", None, "workspace_auto", None, "n", None);
        assert_eq!(x[0], "exec");
    }
}
