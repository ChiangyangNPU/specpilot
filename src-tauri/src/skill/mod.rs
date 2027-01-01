//! Skill 源管理：镜像顺序拉取（Gitee → GitHub 等）、本地目录源、检查更新与版本信息。
//!
//! @author chiangyang

use std::path::{Path, PathBuf};
use std::process::Command;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::platform::env::{build_base_env, current_env};
use crate::platform::proc::without_console;

/// 单个镜像源拉取/检查失败的错误记录。
///
/// @author chiangyang
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct MirrorError {
    pub url: String,
    pub branch: String,
    /// 错误码（对应前端 i18n 文案）。
    pub code: String,
    /// 错误参数（供前端 i18n 插值，如 `message`）。
    pub params: Value,
}

/// Skill 当前状态与版本信息（供前端展示）。
///
/// @author chiangyang
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SkillStatus {
    /// 就绪状态（如 `not_ready`）。
    pub state: String,
    pub source: Option<Value>,
    pub commit: Option<String>,
    /// 当前提交日期（`YYYY-MM-DD`）。
    pub commit_date: Option<String>,
    /// 更新状态：`up_to_date` / `update_available` / `unknown`。
    pub update: String,
    /// 各镜像源的失败错误列表。
    pub errors: Vec<MirrorError>,
    pub dir: Option<String>,
}

impl SkillStatus {
    /// 构造尚未就绪的默认状态。
    ///
    /// @author chiangyang
    pub fn not_ready() -> Self {
        Self {
            state: "not_ready".into(),
            source: None,
            commit: None,
            commit_date: None,
            update: "unknown".into(),
            errors: vec![],
            dir: None,
        }
    }
}

/// Skill 源配置：本地目录源或远程镜像源。
///
/// @author chiangyang
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SkillSource {
    /// 源类型：`local` 为本地目录源，其余按远程镜像处理。
    pub kind: String,
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub branch: Option<String>,
    #[serde(default)]
    pub dir: Option<String>,
}

/// 镜像拉取成功的结果：命中的镜像与提交信息。
///
/// @author chiangyang
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PullResult {
    pub url: String,
    pub branch: String,
    pub commit: String,
    pub commit_date: String,
}

/// 构造并执行 git 命令（清洗环境变量、禁用交互式提示）；仅启动失败返回错误。
///
/// @author chiangyang
fn git(args: &[&str], cwd: Option<&Path>) -> Result<std::process::Output, String> {
    let mut cmd = without_console(Command::new("git"));
    cmd.args(args);
    if let Some(c) = cwd {
        cmd.current_dir(c);
    }
    cmd.env_clear();
    for (k, v) in build_base_env(&current_env()) {
        cmd.env(k, v);
    }
    cmd.env("GIT_TERMINAL_PROMPT", "0");
    cmd.output().map_err(|e| format!("git spawn failed: {e}"))
}

/// 读取命令 stdout 并去除首尾空白。
///
/// @author chiangyang
fn out_text(o: &std::process::Output) -> String {
    String::from_utf8_lossy(&o.stdout).trim().to_string()
}

/// 读取命令错误输出（stderr 为空时回退到 stdout）并去除首尾空白。
///
/// @author chiangyang
fn err_text(o: &std::process::Output) -> String {
    let s = String::from_utf8_lossy(&o.stderr).trim().to_string();
    if s.is_empty() {
        String::from_utf8_lossy(&o.stdout).trim().to_string()
    } else {
        s
    }
}

/// 本地目录源是否有效（只要求 SKILL.md 存在）。
///
/// @author chiangyang
pub fn validate_local(dir: &Path) -> bool {
    dir.join("SKILL.md").is_file()
}

/// 读取仓库当前 HEAD 的完整 commit 与提交日期（`%cs`）；任一失败为 `None`。
///
/// @author chiangyang
fn repo_commit_and_date(repo: &Path) -> (Option<String>, Option<String>) {
    let commit = git(&["rev-parse", "HEAD"], Some(repo))
        .ok()
        .filter(|o| o.status.success())
        .map(|o| out_text(&o))
        .filter(|s| !s.is_empty());
    let date = git(&["log", "-1", "--format=%cs"], Some(repo))
        .ok()
        .filter(|o| o.status.success())
        .map(|o| out_text(&o))
        .filter(|s| !s.is_empty());
    (commit, date)
}

/// 截取字符串末尾最多 `max` 个字符（用于压缩错误信息长度）。
///
/// @author chiangyang
fn tail(s: &str, max: usize) -> String {
    let chars: Vec<char> = s.chars().collect();
    if chars.len() <= max {
        s.to_string()
    } else {
        chars[chars.len() - max..].iter().collect()
    }
}

/// 依次尝试镜像，成功后原子替换 `dest`；全部失败返回每个镜像的错误。
///
/// @author chiangyang
pub fn pull_with_mirrors(
    mirrors: &[(String, String)],
    dest: &Path,
) -> Result<PullResult, Vec<MirrorError>> {
    let parent = dest.parent().unwrap_or_else(|| Path::new("."));
    let _ = std::fs::create_dir_all(parent);
    let mut errors: Vec<MirrorError> = Vec::new();
    for (url, branch) in mirrors {
        let tmp = parent.join(format!(".tmp-{}", uuid::Uuid::new_v4()));
        let _ = std::fs::remove_dir_all(&tmp);
        // 浅克隆目标分支到临时目录，并设置低速超时避免不可达镜像长时间卡住
        let clone = git(
            &[
                "-c",
                "http.lowSpeedLimit=1000",
                "-c",
                "http.lowSpeedTime=15",
                "clone",
                "--depth",
                "1",
                "--branch",
                branch,
                url,
                &tmp.to_string_lossy(),
            ],
            None,
        );
        let ok = matches!(&clone, Ok(o) if o.status.success());
        if !ok {
            let msg = match &clone {
                Ok(o) => tail(&err_text(o), 400),
                Err(e) => e.clone(),
            };
            errors.push(MirrorError {
                url: url.clone(),
                branch: branch.clone(),
                code: "SKILL_MIRROR_UNREACHABLE".into(),
                params: serde_json::json!({"message": msg}),
            });
            let _ = std::fs::remove_dir_all(&tmp);
            continue;
        }
        let (commit, commit_date) = repo_commit_and_date(&tmp);
        let Some(commit) = commit else {
            errors.push(MirrorError {
                url: url.clone(),
                branch: branch.clone(),
                code: "SKILL_MIRROR_UNREACHABLE".into(),
                params: serde_json::json!({"message": "clone succeeded but no commit"}),
            });
            let _ = std::fs::remove_dir_all(&tmp);
            continue;
        };
        // 原子替换 dest
        let _ = std::fs::remove_dir_all(dest);
        if let Err(e) = std::fs::rename(&tmp, dest) {
            errors.push(MirrorError {
                url: url.clone(),
                branch: branch.clone(),
                code: "SKILL_MIRROR_UNREACHABLE".into(),
                params: serde_json::json!({"message": format!("install failed: {e}")}),
            });
            let _ = std::fs::remove_dir_all(&tmp);
            continue;
        }
        if !dest.join("SKILL.md").is_file() {
            let _ = std::fs::remove_dir_all(dest);
            errors.push(MirrorError {
                url: url.clone(),
                branch: branch.clone(),
                code: "SKILL_INVALID_DIR".into(),
                params: serde_json::json!({"message": "SKILL.md missing in pulled repo"}),
            });
            continue;
        }
        return Ok(PullResult {
            url: url.clone(),
            branch: branch.clone(),
            commit,
            commit_date: commit_date.unwrap_or_default(),
        });
    }
    Err(errors)
}

/// 检查远端是否有新提交：返回 `("up_to_date" | "update_available", remote_commit)`。
///
/// @author chiangyang
pub fn check_update_with_mirrors(
    mirrors: &[(String, String)],
    dest: &Path,
) -> Result<(String, Option<String>), Vec<MirrorError>> {
    let (local_commit, _) = repo_commit_and_date(dest);
    let mut errors = Vec::new();
    for (url, branch) in mirrors {
        let refspec = format!("refs/heads/{branch}");
        let ls = git(&["ls-remote", url, &refspec], None);
        match ls {
            Ok(o) if o.status.success() => {
                let text = out_text(&o);
                let remote = text.split_whitespace().next().map(|s| s.to_string());
                // 本地 HEAD 与远端分支 ref 不同则提示可更新
                let state = match (&local_commit, &remote) {
                    (Some(l), Some(r)) if l != r => "update_available",
                    _ => "up_to_date",
                };
                return Ok((state.to_string(), remote));
            }
            Ok(o) => errors.push(MirrorError {
                url: url.clone(),
                branch: branch.clone(),
                code: "SKILL_MIRROR_UNREACHABLE".into(),
                params: serde_json::json!({"message": tail(&err_text(&o), 400)}),
            }),
            Err(e) => errors.push(MirrorError {
                url: url.clone(),
                branch: branch.clone(),
                code: "SKILL_MIRROR_UNREACHABLE".into(),
                params: serde_json::json!({"message": e}),
            }),
        }
    }
    Err(errors)
}

/// 把 skill 目录快照到一个独立目录（排除 `.git`），用于运行期版本锁定。
///
/// @author chiangyang
pub fn snapshot_skill(src: &Path, dest: &Path) -> Result<(), String> {
    // 递归复制目录条目（跳过 `.git`，深度上限 16 防止异常深层结构或环）
    fn copy_dir(src: &Path, dest: &Path, depth: usize) -> Result<(), String> {
        if depth > 16 {
            return Ok(());
        }
        std::fs::create_dir_all(dest).map_err(|e| e.to_string())?;
        for entry in std::fs::read_dir(src).map_err(|e| e.to_string())? {
            let entry = entry.map_err(|e| e.to_string())?;
            let name = entry.file_name();
            if name == ".git" {
                continue;
            }
            let from = entry.path();
            let to = dest.join(&name);
            let ft = entry.file_type().map_err(|e| e.to_string())?;
            if ft.is_dir() {
                copy_dir(&from, &to, depth + 1)?;
            } else if ft.is_file() {
                std::fs::copy(&from, &to).map_err(|e| e.to_string())?;
            }
        }
        Ok(())
    }
    copy_dir(src, dest, 0)
}

/// 默认镜像（对应 settings.mirror_order 的温度默认值）。
///
/// @author chiangyang
pub fn default_mirrors() -> Vec<(String, String)> {
    vec![
        (
            "https://gitee.com/ChiangyangNPU/spec-pilot".to_string(),
            "master".to_string(),
        ),
        (
            "https://github.com/ChiangyangNPU/spec-pilot".to_string(),
            "main".to_string(),
        ),
    ]
}

/// 解析 skill 目录：本地源优先；否则 app 数据目录下 `skills/current`。
///
/// @author chiangyang
pub fn resolve_skill_dir(data_dir: &Path, source: Option<&SkillSource>) -> Option<PathBuf> {
    if let Some(SkillSource { kind, dir, .. }) = source {
        if kind == "local" {
            if let Some(d) = dir {
                let p = PathBuf::from(d);
                if validate_local(&p) {
                    return Some(p);
                }
            }
            return None;
        }
    }
    let current = data_dir.join("skills/current");
    if validate_local(&current) {
        return Some(current);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run_git(dir: &Path, args: &[&str]) -> bool {
        Command::new("git")
            .current_dir(dir)
            .args(args)
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false)
    }

    fn make_mirror() -> (tempfile::TempDir, PathBuf, String) {
        let work = tempfile::tempdir().unwrap();
        let root = work.path();
        run_git(root, &["init"]);
        run_git(root, &["config", "user.email", "t@example.com"]);
        run_git(root, &["config", "user.name", "t"]);
        std::fs::write(root.join("SKILL.md"), "skill v1").unwrap();
        std::fs::write(root.join("README.md"), "readme").unwrap();
        run_git(root, &["add", "-A"]);
        run_git(root, &["commit", "-m", "init"]);
        let branch = out_text(&git(&["rev-parse", "--abbrev-ref", "HEAD"], Some(root)).unwrap());
        let bare = tempfile::tempdir().unwrap();
        let bare_path = bare.keep();
        run_git(
            &bare_path,
            &["clone", "--bare", &root.to_string_lossy(), "mirror.git"],
        );
        (work, bare_path.join("mirror.git"), branch)
    }

    #[test]
    fn pull_falls_back_to_second_mirror() {
        let (_work, mirror, branch) = make_mirror();
        let dest_parent = tempfile::tempdir().unwrap();
        let dest = dest_parent.path().join("skills/current");
        let mirrors: Vec<(String, String)> = vec![
            (
                "file:///definitely/not/exist/spec-pilot".to_string(),
                "master".to_string(),
            ),
            (mirror.to_string_lossy().to_string(), branch),
        ];
        let res = pull_with_mirrors(&mirrors, &dest).unwrap();
        assert_eq!(res.url, mirrors[1].0);
        assert!(!res.commit.is_empty());
        assert!(dest.join("SKILL.md").is_file());
        assert_eq!(
            std::fs::read_to_string(dest.join("SKILL.md")).unwrap(),
            "skill v1"
        );
    }

    #[test]
    fn pull_all_fail_returns_each_mirror_error() {
        let dest_parent = tempfile::tempdir().unwrap();
        let dest = dest_parent.path().join("current");
        let mirrors = vec![
            ("file:///no/such/repo1".to_string(), "main".to_string()),
            ("file:///no/such/repo2".to_string(), "main".to_string()),
        ];
        let errs = pull_with_mirrors(&mirrors, &dest).unwrap_err();
        assert_eq!(errs.len(), 2);
        assert!(errs.iter().all(|e| e.code == "SKILL_MIRROR_UNREACHABLE"));
    }

    #[test]
    fn check_update_detects_new_commit() {
        let (work, mirror, branch) = make_mirror();
        let dest_parent = tempfile::tempdir().unwrap();
        let dest = dest_parent.path().join("current");
        let mirrors = vec![(mirror.to_string_lossy().to_string(), branch.clone())];
        pull_with_mirrors(&mirrors, &dest).unwrap();
        let (state, _) = check_update_with_mirrors(&mirrors, &dest).unwrap();
        assert_eq!(state, "up_to_date");

        // 向源仓库追加提交并推回 bare 镜像
        let root = work.path();
        std::fs::write(root.join("SKILL.md"), "skill v2").unwrap();
        run_git(root, &["add", "-A"]);
        run_git(root, &["commit", "-m", "v2"]);
        let ok = run_git(
            root,
            &[
                "push",
                &mirror.to_string_lossy(),
                &format!("HEAD:refs/heads/{branch}"),
            ],
        );
        assert!(ok, "push to bare mirror failed");
        let (state, remote) = check_update_with_mirrors(&mirrors, &dest).unwrap();
        assert_eq!(state, "update_available");
        assert!(remote.is_some());
    }

    #[test]
    fn local_dir_validation_and_resolution() {
        let dir = tempfile::tempdir().unwrap();
        assert!(!validate_local(dir.path()));
        std::fs::write(dir.path().join("SKILL.md"), "x").unwrap();
        assert!(validate_local(dir.path()));
        let src = SkillSource {
            kind: "local".into(),
            url: None,
            branch: None,
            dir: Some(dir.path().to_string_lossy().to_string()),
        };
        let resolved = resolve_skill_dir(Path::new("/nonexistent-app-data"), Some(&src));
        assert_eq!(resolved, Some(dir.path().to_path_buf()));

        let missing = SkillSource {
            kind: "local".into(),
            url: None,
            branch: None,
            dir: Some("/no/such/dir".into()),
        };
        assert_eq!(
            resolve_skill_dir(Path::new("/nonexistent-app-data"), Some(&missing)),
            None
        );
    }

    #[test]
    fn snapshot_skill_copies_tree_and_excludes_git() {
        let src = tempfile::tempdir().unwrap();
        std::fs::write(src.path().join("SKILL.md"), "skill").unwrap();
        std::fs::create_dir_all(src.path().join("references")).unwrap();
        std::fs::write(src.path().join("references/01-srs-template.md"), "tpl").unwrap();
        std::fs::create_dir_all(src.path().join(".git")).unwrap();
        std::fs::write(src.path().join(".git/config"), "x").unwrap();
        let dest_parent = tempfile::tempdir().unwrap();
        let dest = dest_parent.path().join("snap");
        snapshot_skill(src.path(), &dest).unwrap();
        assert_eq!(
            std::fs::read_to_string(dest.join("SKILL.md")).unwrap(),
            "skill"
        );
        assert_eq!(
            std::fs::read_to_string(dest.join("references/01-srs-template.md")).unwrap(),
            "tpl"
        );
        assert!(!dest.join(".git").exists());
    }
}
