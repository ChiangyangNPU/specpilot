//! Git 封装：统一 shell out 到 `git` CLI（不引入 libgit2）。
//! 注意：`git diff` 与 `git restore` 一律相对 HEAD（`git diff HEAD --` / `--source=HEAD`，评审 P1-12）。
//!
//! @author chiangyang

use std::path::Path;
use std::process::Command;

use serde::{Deserialize, Serialize};

use crate::error::{AppError, AppResult, ErrorCode};
use crate::platform::env::{build_base_env, current_env};
use crate::platform::proc::without_console;

/// 单条文件变更记录。
///
/// @author chiangyang
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GitChange {
    pub path: String,
    pub status: GitChangeStatus,
    pub staged: bool,
    /// 重命名/复制条目的原路径（仅 `Renamed` 时可能为 `Some`）。
    pub old_path: Option<String>,
}

/// 文件变更类型。
///
/// @author chiangyang
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum GitChangeStatus {
    Added,
    Modified,
    Deleted,
    Untracked,
    Renamed,
}

/// 仓库整体状态。
///
/// @author chiangyang
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GitStatus {
    pub is_repo: bool,
    pub branch: Option<String>,
    pub changes: Vec<GitChange>,
    /// 处于合并冲突状态的路径列表。
    pub conflicted: Vec<String>,
}

/// fast-forward 合并结果：合并成功或存在冲突。
///
/// @author chiangyang
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GitMergeResult {
    pub result: GitMergeResultKind,
    /// 合并成功后的 HEAD 短哈希（冲突时为空）。
    pub short_hash: Option<String>,
    pub conflicted_files: Vec<String>,
}

/// fast-forward 合并的结果类型。
///
/// @author chiangyang
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum GitMergeResultKind {
    Merged,
    Conflict,
}

/// 构造统一受控的 git 命令：固定工作目录、清洗环境变量、禁用交互式终端提示。
///
/// @author chiangyang
fn git_cmd(root: &Path, args: &[&str]) -> Command {
    let mut cmd = without_console(Command::new("git"));
    cmd.current_dir(root).args(args);
    cmd.env_clear();
    for (k, v) in build_base_env(&current_env()) {
        cmd.env(k, v);
    }
    cmd.env("GIT_TERMINAL_PROMPT", "0");
    cmd
}

/// 执行 git 子命令并捕获输出；仅启动失败返回错误，非零退出码由调用方检查。
///
/// @author chiangyang
fn run_git(root: &Path, args: &[&str]) -> AppResult<std::process::Output> {
    git_cmd(root, args)
        .output()
        .map_err(|e| AppError::new(ErrorCode::GitFailed, format!("git spawn failed: {e}")))
}

/// 将命令 stdout 按 UTF-8 有损解码为字符串。
///
/// @author chiangyang
fn stdout_text(out: &std::process::Output) -> String {
    String::from_utf8_lossy(&out.stdout).to_string()
}

/// 将命令 stderr 按 UTF-8 有损解码为字符串。
///
/// @author chiangyang
fn stderr_text(out: &std::process::Output) -> String {
    String::from_utf8_lossy(&out.stderr).to_string()
}

/// 判断目录是否位于 Git 工作树内。
///
/// @author chiangyang
pub fn is_repo(root: &Path) -> bool {
    match run_git(root, &["rev-parse", "--is-inside-work-tree"]) {
        Ok(out) => out.status.success() && stdout_text(&out).trim() == "true",
        Err(_) => false,
    }
}

/// 校验目录为 Git 仓库，否则返回 `GIT_NOT_REPO`。
///
/// @author chiangyang
fn require_repo(root: &Path) -> AppResult<()> {
    if is_repo(root) {
        Ok(())
    } else {
        Err(AppError::new(
            ErrorCode::GitNotRepo,
            format!("not a git repo: {}", root.display()),
        ))
    }
}

/// 获取当前分支名；detached HEAD 时返回 `HEAD`，失败返回 `None`。
///
/// @author chiangyang
pub fn current_branch(root: &Path) -> Option<String> {
    let out = run_git(root, &["rev-parse", "--abbrev-ref", "HEAD"]).ok()?;
    if out.status.success() {
        Some(stdout_text(&out).trim().to_string())
    } else {
        None
    }
}

/// 将 porcelain 状态的两列字符（X=暂存区、Y=工作区）映射为变更类型与是否已暂存。
///
/// @author chiangyang
fn map_xy(x: char, y: char) -> (GitChangeStatus, bool) {
    let status = match (x, y) {
        ('?', '?') => GitChangeStatus::Untracked,
        ('A', _) | (_, 'A') => GitChangeStatus::Added,
        ('D', _) | (_, 'D') => GitChangeStatus::Deleted,
        ('R', _) | (_, 'R') => GitChangeStatus::Renamed,
        _ => GitChangeStatus::Modified,
    };
    // X 列非空格且非未跟踪 `?` 表示变更已进入暂存区
    let staged = x != ' ' && x != '?';
    (status, staged)
}

/// 解析 `git status --porcelain=v1 -z` 输出。
///
/// @author chiangyang
pub fn parse_status_z(raw: &str) -> (Vec<GitChange>, Vec<String>) {
    let mut changes = Vec::new();
    let mut conflicted = Vec::new();
    let mut parts = raw.split('\0').peekable();
    while let Some(entry) = parts.next() {
        if entry.len() < 3 {
            continue;
        }
        let mut chars = entry.chars();
        let x = chars.next().unwrap_or(' ');
        let y = chars.next().unwrap_or(' ');
        let path = entry[3.min(entry.len())..].to_string();
        let mut old_path = None;
        // 重命名/复制条目后紧跟以 NUL 分隔的原路径
        if x == 'R' || y == 'R' {
            old_path = parts.next().map(|s| s.to_string());
        }
        if is_conflict(x, y) {
            conflicted.push(path.clone());
        }
        let (status, staged) = map_xy(x, y);
        changes.push(GitChange {
            path,
            status,
            staged,
            old_path,
        });
    }
    (changes, conflicted)
}

/// 判断 porcelain 状态是否表示合并冲突（UD/DU/UU/AA/DD）。
///
/// @author chiangyang
fn is_conflict(x: char, y: char) -> bool {
    matches!((x, y), ('U', _) | (_, 'U') | ('A', 'A') | ('D', 'D'))
}

/// 获取仓库状态；非仓库返回 `is_repo = false` 的空结果。
///
/// @author chiangyang
pub fn status(root: &Path) -> AppResult<GitStatus> {
    if !is_repo(root) {
        return Ok(GitStatus {
            is_repo: false,
            branch: None,
            changes: vec![],
            conflicted: vec![],
        });
    }
    let out = run_git(root, &["status", "--porcelain=v1", "-z"])?;
    if !out.status.success() {
        return Err(AppError::new(ErrorCode::GitFailed, stderr_text(&out)));
    }
    let (changes, conflicted) = parse_status_z(&stdout_text(&out));
    Ok(GitStatus {
        is_repo: true,
        branch: current_branch(root),
        changes,
        conflicted,
    })
}

/// 判断路径是否已被 Git 跟踪。
///
/// @author chiangyang
fn is_tracked(root: &Path, path: &str) -> bool {
    run_git(root, &["ls-files", "--error-unmatch", "--", path])
        .map(|o| o.status.success())
        .unwrap_or(false)
}

/// 与 HEAD 比较的统一 diff；未跟踪文件返回全文作为新增。
///
/// @author chiangyang
pub fn diff(root: &Path, path: &str) -> AppResult<(String, bool)> {
    require_repo(root)?;
    let untracked = !is_tracked(root, path);
    if untracked {
        let file = root.join(path);
        let content = std::fs::read_to_string(&file).unwrap_or_default();
        let body: String = content.lines().map(|l| format!("+{l}\n")).collect();
        return Ok((body, true));
    }
    let out = run_git(root, &["diff", "HEAD", "--", path])?;
    if !out.status.success() {
        return Err(AppError::new(ErrorCode::GitFailed, stderr_text(&out)));
    }
    Ok((stdout_text(&out), false))
}

/// 暂存全部并提交；无改动返回 `GIT_NOTHING_TO_COMMIT`。
///
/// @author chiangyang
pub fn commit(root: &Path, message: &str) -> AppResult<String> {
    require_repo(root)?;
    let add = run_git(root, &["add", "-A"])?;
    if !add.status.success() {
        return Err(AppError::new(ErrorCode::GitFailed, stderr_text(&add)));
    }
    let st = run_git(root, &["status", "--porcelain"])?;
    if stdout_text(&st).trim().is_empty() {
        return Err(AppError::new(
            ErrorCode::GitNothingToCommit,
            "nothing to commit",
        ));
    }
    let out = run_git(root, &["commit", "-m", message])?;
    if !out.status.success() {
        return Err(AppError::new(ErrorCode::GitFailed, stderr_text(&out)));
    }
    let hash = run_git(root, &["rev-parse", "--short", "HEAD"])?;
    Ok(stdout_text(&hash).trim().to_string())
}

/// 放弃更改：已跟踪文件用 `git restore --source=HEAD --staged --worktree`；未跟踪文件删除。
///
/// @author chiangyang
pub fn discard(root: &Path, path: &str) -> AppResult<()> {
    require_repo(root)?;
    if is_tracked(root, path) {
        let out = run_git(
            root,
            &[
                "restore",
                "--source=HEAD",
                "--staged",
                "--worktree",
                "--",
                path,
            ],
        )?;
        if !out.status.success() {
            return Err(AppError::new(ErrorCode::GitFailed, stderr_text(&out)));
        }
    } else {
        let full = root.join(path);
        if full.exists() {
            std::fs::remove_file(&full)?;
        }
    }
    Ok(())
}

/// 在 `root` 初始化 Git 仓库。
///
/// @author chiangyang
pub fn init(root: &Path) -> AppResult<()> {
    let out = run_git(root, &["init"])?;
    if !out.status.success() {
        return Err(AppError::new(ErrorCode::GitFailed, stderr_text(&out)));
    }
    Ok(())
}

/// 删除分支（-D 强制；用于清理 worktree 运行的分支）。
///
/// @author chiangyang
pub fn branch_delete(root: &Path, branch: &str) -> AppResult<()> {
    require_repo(root)?;
    let out = run_git(root, &["branch", "-D", branch])?;
    if !out.status.success() {
        return Err(AppError::new(ErrorCode::GitFailed, stderr_text(&out)));
    }
    Ok(())
}

/// 列出 `workbench/*` 分支。
///
/// @author chiangyang
pub fn workbench_branches(root: &Path) -> AppResult<Vec<String>> {
    require_repo(root)?;
    let out = run_git(
        root,
        &[
            "branch",
            "--list",
            "workbench/*",
            "--format=%(refname:short)",
        ],
    )?;
    if !out.status.success() {
        return Err(AppError::new(ErrorCode::GitFailed, stderr_text(&out)));
    }
    Ok(stdout_text(&out)
        .lines()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect())
}

/// 创建 worktree 与分支 `workbench/<run_id>`，检出到 `worktree_path`。
///
/// @author chiangyang
pub fn worktree_add(root: &Path, run_id: &str, worktree_path: &Path) -> AppResult<()> {
    require_repo(root)?;
    if let Some(parent) = worktree_path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    // 以当前 HEAD 为基线创建 workbench/<run_id> 分支并检出到独立 worktree
    let branch = format!("workbench/{run_id}");
    let path_str = worktree_path.to_string_lossy().to_string();
    let out = run_git(root, &["worktree", "add", "-b", &branch, &path_str, "HEAD"])?;
    if !out.status.success() {
        return Err(AppError::new(ErrorCode::WorktreeFailed, stderr_text(&out)));
    }
    Ok(())
}

/// 强制移除指定的 worktree。
///
/// @author chiangyang
pub fn worktree_remove(root: &Path, worktree_path: &Path) -> AppResult<()> {
    require_repo(root)?;
    let path_str = worktree_path.to_string_lossy().to_string();
    let out = run_git(root, &["worktree", "remove", "--force", &path_str])?;
    if !out.status.success() {
        return Err(AppError::new(ErrorCode::WorktreeFailed, stderr_text(&out)));
    }
    Ok(())
}

/// fast-forward 合并：先判断分支是否有新提交（无 → GIT_NOTHING_TO_MERGE）。
///
/// @author chiangyang
pub fn merge_ff(root: &Path, branch: &str) -> AppResult<GitMergeResult> {
    require_repo(root)?;
    let count = run_git(root, &["rev-list", "--count", &format!("HEAD..{branch}")])?;
    if !count.status.success() {
        return Err(AppError::new(ErrorCode::GitFailed, stderr_text(&count)));
    }
    let ahead: u64 = stdout_text(&count).trim().parse().unwrap_or(0);
    if ahead == 0 {
        return Err(AppError::new(
            ErrorCode::GitNothingToMerge,
            format!("branch has no new commits: {branch}"),
        ));
    }
    let out = run_git(root, &["merge", "--ff-only", branch])?;
    if out.status.success() {
        let hash = run_git(root, &["rev-parse", "--short", "HEAD"])?;
        return Ok(GitMergeResult {
            result: GitMergeResultKind::Merged,
            short_hash: Some(stdout_text(&hash).trim().to_string()),
            conflicted_files: vec![],
        });
    }
    // 合并失败时先收集冲突文件再中止合并：有冲突返回冲突列表，否则按不可快进报错
    let conflicted: Vec<String> = match run_git(root, &["diff", "--name-only", "--diff-filter=U"]) {
        Ok(o) => stdout_text(&o)
            .lines()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect(),
        Err(_) => Vec::new(),
    };
    let _ = run_git(root, &["merge", "--abort"]);
    if conflicted.is_empty() {
        Err(AppError::new(
            ErrorCode::GitNotFf,
            format!("not fast-forwardable: {branch}"),
        ))
    } else {
        Ok(GitMergeResult {
            result: GitMergeResultKind::Conflict,
            short_hash: None,
            conflicted_files: conflicted,
        })
    }
}

/// 打 tag（禁止强制覆盖已有 tag）。
///
/// @author chiangyang
pub fn tag(root: &Path, name: &str) -> AppResult<()> {
    require_repo(root)?;
    let out = run_git(root, &["tag", name])?;
    if !out.status.success() {
        return Err(AppError::new(ErrorCode::GitFailed, stderr_text(&out)));
    }
    Ok(())
}

/// 在 worktree 内做快照提交（`git add -A` 遵守 .gitignore）。
///
/// @author chiangyang
pub fn commit_snapshot(dir: &Path, stage_id: &str, stage_name: &str) -> AppResult<Option<String>> {
    if !is_repo(dir) {
        return Ok(None);
    }
    let _ = run_git(dir, &["add", "-A"])?;
    let st = run_git(dir, &["status", "--porcelain"])?;
    if stdout_text(&st).trim().is_empty() {
        return Ok(None);
    }
    let msg = format!("specpilot({stage_id}): {stage_name}");
    let out = run_git(dir, &["commit", "-m", &msg])?;
    if !out.status.success() {
        return Err(AppError::new(ErrorCode::GitFailed, stderr_text(&out)));
    }
    let hash = run_git(dir, &["rev-parse", "--short", "HEAD"])?;
    Ok(Some(stdout_text(&hash).trim().to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn init_repo() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        for args in [
            vec!["init"],
            vec!["config", "user.email", "t@example.com"],
            vec!["config", "user.name", "tester"],
            // Windows runner 默认 core.autocrlf=true 会把检出文本转 CRLF；测试仓库固定 LF
            vec!["config", "core.autocrlf", "false"],
        ] {
            let out = Command::new("git")
                .current_dir(root)
                .args(&args)
                .output()
                .unwrap();
            assert!(out.status.success());
        }
        std::fs::write(root.join("a.txt"), "hello\n").unwrap();
        let out = Command::new("git")
            .current_dir(root)
            .args(["add", "-A"])
            .output()
            .unwrap();
        assert!(out.status.success());
        let out = Command::new("git")
            .current_dir(root)
            .args(["commit", "-m", "init"])
            .output()
            .unwrap();
        assert!(out.status.success());
        dir
    }

    #[test]
    fn non_repo_status_and_errors() {
        let dir = tempfile::tempdir().unwrap();
        let st = status(dir.path()).unwrap();
        assert!(!st.is_repo);
        assert_eq!(
            diff(dir.path(), "a").unwrap_err().code,
            ErrorCode::GitNotRepo
        );
        assert_eq!(
            commit(dir.path(), "m").unwrap_err().code,
            ErrorCode::GitNotRepo
        );
    }

    #[test]
    fn status_reports_all_kinds_and_init() {
        let dir = init_repo();
        let root = dir.path();
        std::fs::write(root.join("a.txt"), "changed\n").unwrap();
        std::fs::write(root.join("new.txt"), "new\n").unwrap();
        std::fs::remove_file(root.join("a.txt")).ok();
        std::fs::write(root.join("a.txt"), "changed\n").unwrap();
        let st = status(root).unwrap();
        assert!(st.is_repo);
        assert!(st
            .changes
            .iter()
            .any(|c| c.path == "new.txt" && c.status == GitChangeStatus::Untracked));
        assert!(st
            .changes
            .iter()
            .any(|c| c.path == "a.txt" && c.status == GitChangeStatus::Modified));

        let dir2 = tempfile::tempdir().unwrap();
        init(dir2.path()).unwrap();
        assert!(is_repo(dir2.path()));
    }

    #[test]
    fn diff_is_against_head_even_when_staged() {
        let dir = init_repo();
        let root = dir.path();
        std::fs::write(root.join("a.txt"), "changed\n").unwrap();
        Command::new("git")
            .current_dir(root)
            .args(["add", "a.txt"])
            .output()
            .unwrap();
        let (d, untracked) = diff(root, "a.txt").unwrap();
        assert!(!untracked);
        assert!(
            d.contains("+changed"),
            "staged diff should show vs HEAD: {d}"
        );
        std::fs::write(root.join("new.txt"), "line1\nline2\n").unwrap();
        let (d, untracked) = diff(root, "new.txt").unwrap();
        assert!(untracked);
        assert!(d.contains("+line1"));
    }

    #[test]
    fn commit_and_discard_and_nothing_to_commit() {
        let dir = init_repo();
        let root = dir.path();
        assert_eq!(
            commit(root, "empty").unwrap_err().code,
            ErrorCode::GitNothingToCommit
        );
        std::fs::write(root.join("a.txt"), "v2\n").unwrap();
        let hash = commit(root, "change").unwrap();
        assert!(!hash.is_empty());

        std::fs::write(root.join("a.txt"), "v3\n").unwrap();
        Command::new("git")
            .current_dir(root)
            .args(["add", "a.txt"])
            .output()
            .unwrap();
        discard(root, "a.txt").unwrap();
        assert_eq!(std::fs::read_to_string(root.join("a.txt")).unwrap(), "v2\n");
        let st = status(root).unwrap();
        assert!(
            st.changes.is_empty(),
            "discard should clear index+worktree: {:?}",
            st.changes
        );

        std::fs::write(root.join("tmp.txt"), "x").unwrap();
        discard(root, "tmp.txt").unwrap();
        assert!(!root.join("tmp.txt").exists());
    }

    #[test]
    fn worktree_branch_merge_and_tag() {
        let dir = init_repo();
        let root = dir.path();
        let wt_parent = tempfile::tempdir().unwrap();
        let wt = wt_parent.path().join("wt-1");
        worktree_add(root, "r-1", &wt).unwrap();
        assert!(workbench_branches(root)
            .unwrap()
            .contains(&"workbench/r-1".to_string()));

        // 主工作区干净
        let st = status(root).unwrap();
        assert!(
            st.changes.is_empty(),
            "worktree add must not dirty main worktree: {:?}",
            st.changes
        );

        // 无新提交 → GIT_NOTHING_TO_MERGE（缺陷 P0-1 回归）
        assert_eq!(
            merge_ff(root, "workbench/r-1").unwrap_err().code,
            ErrorCode::GitNothingToMerge
        );

        // 在 worktree 内提交快照
        std::fs::write(wt.join("a.txt"), "wt change\n").unwrap();
        let snap = commit_snapshot(&wt, "code", "编码").unwrap();
        assert!(snap.is_some());

        let merged = merge_ff(root, "workbench/r-1").unwrap();
        assert_eq!(merged.result, GitMergeResultKind::Merged);
        assert!(merged.short_hash.is_some());
        assert_eq!(
            std::fs::read_to_string(root.join("a.txt")).unwrap(),
            "wt change\n"
        );

        tag(root, "delivered-2027-01-01-r-1").unwrap();
        assert_eq!(
            tag(root, "delivered-2027-01-01-r-1").unwrap_err().code,
            ErrorCode::GitFailed
        );

        worktree_remove(root, &wt).unwrap();
    }

    #[test]
    fn branch_delete_removes_workbench_branch() {
        let dir = init_repo();
        let root = dir.path();
        let wt_parent = tempfile::tempdir().unwrap();
        let wt = wt_parent.path().join("wt-del");
        worktree_add(root, "r-del", &wt).unwrap();
        assert!(workbench_branches(root)
            .unwrap()
            .contains(&"workbench/r-del".to_string()));
        worktree_remove(root, &wt).unwrap();
        branch_delete(root, "workbench/r-del").unwrap();
        assert!(!workbench_branches(root)
            .unwrap()
            .contains(&"workbench/r-del".to_string()));
    }
}
