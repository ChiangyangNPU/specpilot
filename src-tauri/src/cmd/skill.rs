//! Skill 源 commands：get_skill_status / pull_skill / check_skill_update / set_skill_source。
//! 另提供 `resolve_active_skill_dir`：运行与模板预览时解析实际使用的 skill 目录。
//!
//! @author chiangyang

use std::path::PathBuf;

use serde_json::{json, Value};
use tauri::State;

use crate::app_state::AppState;
use crate::error::{AppError, AppResult, ErrorCode};
use crate::platform::proc::without_console;
use crate::skill::{self, SkillSource, SkillStatus};

/// 读取已保存的 Skill 源配置（settings 表 `skill_source` 键）；未设置或解析失败返回 `None`
/// （此时按远程源处理）。
///
/// @author chiangyang
fn load_source(state: &State<'_, AppState>) -> Option<SkillSource> {
    state
        .store
        .lock()
        .ok()
        .and_then(|s| s.get_setting("skill_source").ok().flatten())
        .and_then(|raw| serde_json::from_str::<SkillSource>(&raw).ok())
}

/// 读取镜像列表 `(url, branch)`：优先 `app_settings.mirrorOrder`（丢弃缺 url 或 branch 的条目），
/// 结果为空则退回内置默认镜像（`skill::default_mirrors`）。
///
/// @author chiangyang
fn load_mirrors(state: &State<'_, AppState>) -> Vec<(String, String)> {
    let from_settings: Option<Vec<(String, String)>> = state
        .store
        .lock()
        .ok()
        .and_then(|s| s.get_setting("app_settings").ok().flatten())
        .and_then(|raw| serde_json::from_str::<Value>(&raw).ok())
        .and_then(|v| {
            v.get("mirrorOrder").and_then(|m| m.as_array()).map(|arr| {
                arr.iter()
                    .filter_map(|m| {
                        let url = m.get("url").and_then(|u| u.as_str())?;
                        let branch = m.get("branch").and_then(|b| b.as_str())?;
                        Some((url.to_string(), branch.to_string()))
                    })
                    .collect::<Vec<_>>()
            })
        })
        .filter(|v: &Vec<(String, String)>| !v.is_empty());
    from_settings.unwrap_or_else(skill::default_mirrors)
}

/// 汇总当前 Skill 状态（不访问网络）：目录可解析时用 `git rev-parse HEAD` 与 `git log -1` 取
/// commit 与提交日期（本地目录源不是 git 仓库时两者为 `None`），`update` 恒为 `unknown`
/// （是否落后远端需调用 `check_skill_update`）；目录不可解析时返回 `state = not_ready`。
///
/// @author chiangyang
fn current_status(state: &State<'_, AppState>) -> SkillStatus {
    let source = load_source(state);
    let source_json = source.as_ref().and_then(|s| serde_json::to_value(s).ok());
    let Some(dir) = skill::resolve_skill_dir(&state.data_dir, source.as_ref()) else {
        let mut st = SkillStatus::not_ready();
        st.source = source_json;
        return st;
    };
    let (commit, commit_date) = {
        let out = without_console(std::process::Command::new("git"))
            .current_dir(&dir)
            .args(["rev-parse", "HEAD"])
            .output();
        match out {
            Ok(o) if o.status.success() => {
                let commit = String::from_utf8_lossy(&o.stdout).trim().to_string();
                let date = without_console(std::process::Command::new("git"))
                    .current_dir(&dir)
                    .args(["log", "-1", "--format=%cs"])
                    .output()
                    .ok()
                    .filter(|o| o.status.success())
                    .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string());
                (Some(commit), date)
            }
            _ => (None, None),
        }
    };
    SkillStatus {
        state: "ready".into(),
        source: source_json,
        commit,
        commit_date,
        update: "unknown".into(),
        errors: vec![],
        dir: Some(dir.to_string_lossy().to_string()),
    }
}

/// 查询当前 Skill 状态（见 `current_status`）。
///
/// @author chiangyang
#[tauri::command]
pub fn get_skill_status(state: State<'_, AppState>) -> SkillStatus {
    current_status(&state)
}

/// 按镜像顺序拉取 Skill 到数据目录 `skills/current`（成功后原子替换目录）。不返回 Err：
/// 成功返回 `state = ready` 的新状态（`source` 记录实际命中的镜像）；全部镜像失败返回
/// `state = failed`，`errors` 带每个镜像的错误。
///
/// @author chiangyang
#[tauri::command]
pub fn pull_skill(state: State<'_, AppState>) -> SkillStatus {
    let mirrors = load_mirrors(&state);
    let dest = state.data_dir.join("skills/current");
    match skill::pull_with_mirrors(&mirrors, &dest) {
        Ok(res) => {
            let mut st = current_status(&state);
            st.state = "ready".into();
            st.source = Some(json!({
                "kind": "remote", "url": res.url, "branch": res.branch,
                "mirror": if res.url.contains("gitee") { "gitee" } else { "github" }
            }));
            st.commit = Some(res.commit);
            st.commit_date = Some(res.commit_date);
            st.update = "up_to_date".into();
            st.errors = vec![];
            st
        }
        Err(errors) => SkillStatus {
            state: "failed".into(),
            source: None,
            commit: None,
            commit_date: None,
            update: "unknown".into(),
            errors,
            dir: None,
        },
    }
}

/// 检查远端是否有新提交：本地目录源直接视为 `up_to_date`；否则对镜像逐个 `git ls-remote`，
/// 与本地 HEAD 比较后返回 `{state, remoteCommit}`（`state` 为 `up_to_date` / `update_available`）。
/// Skill 未就绪返回 `SKILL_NOT_READY`；全部镜像不可达返回 `SKILL_PULL_FAILED`，
/// `details.mirrors` 带各镜像错误。
///
/// @author chiangyang
#[tauri::command]
pub fn check_skill_update(state: State<'_, AppState>) -> AppResult<Value> {
    let source = load_source(&state);
    let is_local = matches!(&source, Some(s) if s.kind == "local");
    if is_local {
        return Ok(json!({"state": "up_to_date", "remoteCommit": null}));
    }
    let Some(dir) = skill::resolve_skill_dir(&state.data_dir, source.as_ref()) else {
        return Err(AppError::new(ErrorCode::SkillNotReady, "skill not ready"));
    };
    let mirrors = load_mirrors(&state);
    match skill::check_update_with_mirrors(&mirrors, &dir) {
        Ok((state_str, remote)) => Ok(json!({"state": state_str, "remoteCommit": remote})),
        Err(errors) => Err(
            AppError::new(ErrorCode::SkillPullFailed, "all mirrors unreachable")
                .with_details(json!({"mirrors": errors})),
        ),
    }
}

/// 切换 Skill 源并持久化（settings 表 `skill_source` 键），返回切换后的状态。
/// `kind` 只允许 `local` / `remote`（否则 `VALIDATION_FAILED`）；本地源目录必须含 `SKILL.md`，
/// 否则返回 `SKILL_INVALID_DIR` 且 `details.dir` 带该路径。
///
/// @author chiangyang
#[tauri::command]
pub fn set_skill_source(source: SkillSource, state: State<'_, AppState>) -> AppResult<SkillStatus> {
    if source.kind == "local" {
        let dir = source.dir.clone().unwrap_or_default();
        if dir.trim().is_empty() || !skill::validate_local(std::path::Path::new(&dir)) {
            return Err(AppError::new(
                ErrorCode::SkillInvalidDir,
                "SKILL.md not found in directory",
            )
            .with_details(json!({"dir": dir})));
        }
    } else if source.kind != "remote" {
        return Err(AppError::new(
            ErrorCode::ValidationFailed,
            "invalid skill source kind",
        ));
    }
    {
        let store = state
            .store
            .lock()
            .map_err(|_| AppError::new(ErrorCode::InternalError, "store lock"))?;
        store.set_setting(
            "skill_source",
            &serde_json::to_string(&source).unwrap_or_default(),
        )?;
    }
    Ok(current_status(&state))
}

/// 解析当前活跃的 skill 目录：本地源/已拉取 > 环境变量 > 同级的开发副本（便于开发调试）。
/// 解析顺序：已保存的本地源或数据目录 `skills/current` → `SPECPILOT_SKILL_DIR` → 自当前目录上溯
/// 三级查找 `spec-pilot-skill-local`。均不满足返回 `None`。
///
/// @author chiangyang
pub fn resolve_active_skill_dir(state: &AppState) -> Option<PathBuf> {
    let source = state
        .store
        .lock()
        .ok()
        .and_then(|s| s.get_setting("skill_source").ok().flatten())
        .and_then(|raw| serde_json::from_str::<SkillSource>(&raw).ok());
    if let Some(dir) = skill::resolve_skill_dir(&state.data_dir, source.as_ref()) {
        return Some(dir);
    }
    if let Ok(p) = std::env::var("SPECPILOT_SKILL_DIR") {
        let pb = PathBuf::from(p);
        if skill::validate_local(&pb) {
            return Some(pb);
        }
    }
    for cand in [
        "../spec-pilot-skill-local",
        "../../spec-pilot-skill-local",
        "../../../spec-pilot-skill-local",
    ] {
        let pb = PathBuf::from(cand);
        if skill::validate_local(&pb) {
            return Some(pb.canonicalize().unwrap_or(pb));
        }
    }
    None
}
