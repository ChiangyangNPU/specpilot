//! Agent 探测 commands：list_agents / refresh_agents / set_agent_settings。
//! 跨平台发现 CLI、版本、登录态（claude JSON / codex 文本 / dsh 本地凭据，VA-6）与沙箱能力。

use std::path::PathBuf;
use std::process::Command;

use serde::{Deserialize, Serialize};
use tauri::State;

use crate::agent::login::{
    parse_claude_login, parse_codex_login, resolve_codex_login, resolve_dsh_login, LoginState,
};
use crate::app_state::AppState;
use crate::error::{AppError, AppResult, ErrorCode};
use crate::platform::cli_find::{cli_name, find_cli};
use crate::platform::env::{build_agent_env, current_env};
use crate::platform::proc::without_console;
use crate::platform::sandbox::{capability_current, SandboxCapability};
use crate::store::now_ms;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AgentSettingsDto {
    pub model: Option<String>,
    pub permission: String,
    pub path: Option<String>,
}

impl Default for AgentSettingsDto {
    fn default() -> Self {
        Self {
            model: None,
            permission: "workspace_auto".to_string(),
            path: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AgentStatusDto {
    pub id: String,
    pub installed: bool,
    pub path: Option<String>,
    pub version: Option<String>,
    pub login: String,
    pub sandbox: Option<String>,
    pub settings: AgentSettingsDto,
    pub checked_at: Option<i64>,
}

fn run_captured(exe: &PathBuf, args: &[&str], agent_id: &str) -> Option<(bool, String)> {
    let mut cmd = without_console(Command::new(exe));
    cmd.args(args);
    cmd.env_clear();
    for (k, v) in build_agent_env(agent_id, &current_env()) {
        cmd.env(k, v);
    }
    cmd.output().ok().map(|o| {
        let out = String::from_utf8_lossy(&o.stdout).to_string();
        let err = String::from_utf8_lossy(&o.stderr).to_string();
        (
            o.status.success(),
            if out.trim().is_empty() { err } else { out },
        )
    })
}

/// 读取 codex 的 config.toml（优先 CODEX_HOME，其次 ~/.codex）。
fn codex_config_text() -> Option<String> {
    let home = std::env::var_os("CODEX_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var_os("HOME")
                .or_else(|| std::env::var_os("USERPROFILE"))
                .map(|h| PathBuf::from(h).join(".codex"))
        })?;
    std::fs::read_to_string(home.join("config.toml")).ok()
}

fn login_state(agent_id: &str, exe: &PathBuf, codex_config: Option<&str>) -> LoginState {
    match agent_id {
        "claude" => run_captured(exe, &["auth", "status", "--json"], agent_id)
            .map(|(_, out)| parse_claude_login(&out))
            .unwrap_or(LoginState::Unknown),
        "codex" => {
            let cli = run_captured(exe, &["login", "status"], agent_id)
                .map(|(_, out)| parse_codex_login(&out))
                .unwrap_or(LoginState::Unknown);
            resolve_codex_login(cli, codex_config, |k| std::env::var(k).ok())
        }
        _ => LoginState::Unknown,
    }
}

fn version_of(exe: &PathBuf, agent_id: &str) -> Option<String> {
    let (ok, out) = run_captured(exe, &["--version"], agent_id)?;
    let line = out.lines().next()?.trim().to_string();
    if line.is_empty() {
        None
    } else if ok || !line.is_empty() {
        Some(line)
    } else {
        None
    }
}

fn sandbox_str(c: SandboxCapability) -> String {
    match c {
        SandboxCapability::Available => "available".to_string(),
        SandboxCapability::Unavailable => "unavailable".to_string(),
    }
}

fn login_str(l: LoginState) -> String {
    match l {
        LoginState::Yes => "yes".to_string(),
        LoginState::No => "no".to_string(),
        LoginState::Unknown => "unknown".to_string(),
    }
}

fn not_installed(agent_id: &str) -> AgentStatusDto {
    AgentStatusDto {
        id: agent_id.to_string(),
        installed: false,
        path: None,
        version: None,
        login: "unknown".to_string(),
        sandbox: Some(sandbox_str(capability_current(agent_id))),
        settings: AgentSettingsDto::default(),
        checked_at: Some(now_ms()),
    }
}

/// 探测单个 Agent（可注入可执行文件路径与 codex 配置文本，便于单测）。
pub fn detect_agent_with_config(
    agent_id: &str,
    exe: Option<PathBuf>,
    codex_config: Option<&str>,
) -> AgentStatusDto {
    let Some(exe) = exe else {
        return not_installed(agent_id);
    };
    let version = version_of(&exe, agent_id);
    let login = login_state(agent_id, &exe, codex_config);
    AgentStatusDto {
        id: agent_id.to_string(),
        installed: true,
        path: Some(exe.to_string_lossy().to_string()),
        version,
        login: login_str(login),
        sandbox: Some(sandbox_str(capability_current(agent_id))),
        settings: AgentSettingsDto::default(),
        checked_at: Some(now_ms()),
    }
}

/// 探测单个 Agent（可注入可执行文件路径，便于单测）。
pub fn detect_agent_with(agent_id: &str, exe: Option<PathBuf>) -> AgentStatusDto {
    match agent_id {
        "codex" => detect_agent_with_config(agent_id, exe, codex_config_text().as_deref()),
        "deepseek" => {
            let home = dsh_home();
            let read = |name: &str| {
                home.as_ref()
                    .and_then(|h| std::fs::read_to_string(h.join(name)).ok())
            };
            detect_dsh_with(
                exe,
                read(".credentials.yaml").as_deref(),
                read(".env").as_deref(),
            )
        }
        _ => detect_agent_with_config(agent_id, exe, None),
    }
}

/// dsh home：优先 `DSH_HOME`，默认 `~/.dsh`。
fn dsh_home() -> Option<PathBuf> {
    std::env::var_os("DSH_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var_os("HOME")
                .or_else(|| std::env::var_os("USERPROFILE"))
                .map(|h| PathBuf::from(h).join(".dsh"))
        })
}

/// 探测 dsh（DeepSeek Harness）：没有 `login status` 可查，登录态由本地凭据来源判定
/// （启动环境 / `.env` / 已保存凭据，见 `resolve_dsh_login`）；凭据文本可注入便于单测。
pub fn detect_dsh_with(
    exe: Option<PathBuf>,
    credentials: Option<&str>,
    dotenv: Option<&str>,
) -> AgentStatusDto {
    let Some(exe) = exe else {
        return not_installed("deepseek");
    };
    let login = resolve_dsh_login(credentials, dotenv, |k| std::env::var(k).ok());
    AgentStatusDto {
        id: "deepseek".to_string(),
        installed: true,
        path: Some(exe.to_string_lossy().to_string()),
        version: version_of(&exe, "deepseek"),
        login: login_str(login),
        sandbox: Some(sandbox_str(capability_current("deepseek"))),
        settings: AgentSettingsDto::default(),
        checked_at: Some(now_ms()),
    }
}

pub fn detect_agent(agent_id: &str) -> AgentStatusDto {
    detect_agent_with(agent_id, find_cli(cli_name(agent_id), None))
}

pub fn detect_all() -> Vec<AgentStatusDto> {
    ["claude", "codex", "deepseek"]
        .iter()
        .map(|id| detect_agent(id))
        .collect()
}

fn apply_stored_settings(state: &State<'_, AppState>, agents: &mut [AgentStatusDto]) {
    if let Ok(store) = state.store.lock() {
        if let Ok(Some(raw)) = store.get_setting("agent_settings") {
            if let Ok(v) = serde_json::from_str::<serde_json::Value>(&raw) {
                if let Some(obj) = v.as_object() {
                    for a in agents.iter_mut() {
                        if let Some(val) = obj.get(&a.id) {
                            if let Ok(s) = serde_json::from_value::<AgentSettingsDto>(val.clone()) {
                                a.settings = s;
                            }
                        }
                    }
                }
            }
        }
    }
}

/// 探测 CLI 需要启动子进程（Windows 上是 cmd → node），放在工作线程执行，避免阻塞主线程卡住界面。
#[tauri::command(async)]
pub fn list_agents(state: State<'_, AppState>) -> Vec<AgentStatusDto> {
    let mut agents = detect_all();
    apply_stored_settings(&state, &mut agents);
    agents
}

#[tauri::command(async)]
pub fn refresh_agents(state: State<'_, AppState>) -> Vec<AgentStatusDto> {
    let mut agents = detect_all();
    apply_stored_settings(&state, &mut agents);
    agents
}

#[tauri::command]
pub fn set_agent_settings(
    agent_id: String,
    settings: AgentSettingsDto,
    state: State<'_, AppState>,
) -> AppResult<()> {
    if !matches!(agent_id.as_str(), "claude" | "codex" | "deepseek") {
        return Err(AppError::new(
            ErrorCode::AgentNotFound,
            format!("unknown agent: {agent_id}"),
        ));
    }
    if !matches!(settings.permission.as_str(), "workspace_auto" | "full_auto") {
        return Err(AppError::new(
            ErrorCode::ValidationFailed,
            "invalid permission mode",
        ));
    }
    let store = state
        .store
        .lock()
        .map_err(|_| AppError::new(ErrorCode::InternalError, "store lock"))?;
    let mut current: serde_json::Value = store
        .get_setting("agent_settings")?
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_else(|| serde_json::json!({}));
    current[agent_id.clone()] = serde_json::to_value(&settings).unwrap_or(serde_json::json!({}));
    store.set_setting("agent_settings", &current.to_string())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    fn write_script(dir: &std::path::Path, name: &str, body: &str) -> PathBuf {
        let p = dir.join(name);
        std::fs::write(&p, body).unwrap();
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
        p
    }

    #[cfg(unix)]
    #[test]
    fn detect_fake_claude_reports_version_and_login() {
        let dir = tempfile::tempdir().unwrap();
        let exe = write_script(
            dir.path(),
            "claude",
            "#!/bin/sh\nif [ \"$1\" = \"--version\" ]; then echo '2.1.358 (Claude Code)'; exit 0; fi\nif [ \"$1\" = \"auth\" ]; then echo '{\"loggedIn\": true}'; exit 0; fi\nexit 1\n",
        );
        let st = detect_agent_with("claude", Some(exe));
        assert!(st.installed);
        assert_eq!(st.version.as_deref(), Some("2.1.358 (Claude Code)"));
        assert_eq!(st.login, "yes");
        assert_eq!(st.id, "claude");
    }

    #[cfg(unix)]
    #[test]
    fn detect_fake_codex_parses_text_login_not_exit_code() {
        let dir = tempfile::tempdir().unwrap();
        let exe = write_script(
            dir.path(),
            "codex",
            "#!/bin/sh\nif [ \"$1\" = \"--version\" ]; then echo 'codex-cli 0.180.0'; exit 0; fi\nif [ \"$1\" = \"login\" ]; then echo 'Not logged in'; exit 0; fi\nexit 1\n",
        );
        let st = detect_agent_with_config("codex", Some(exe), None);
        assert!(st.installed);
        assert_eq!(st.version.as_deref(), Some("codex-cli 0.180.0"));
        assert_eq!(st.login, "no");
    }

    #[cfg(unix)]
    #[test]
    fn detect_fake_codex_with_custom_provider_config_is_logged_in() {
        let dir = tempfile::tempdir().unwrap();
        let exe = write_script(
            dir.path(),
            "codex",
            "#!/bin/sh\nif [ \"$1\" = \"--version\" ]; then echo 'codex-cli 0.180.0'; exit 0; fi\nif [ \"$1\" = \"login\" ]; then echo 'Not logged in'; exit 1; fi\nexit 1\n",
        );
        let cfg = "model_provider = \"custom\"\n[model_providers.custom]\nbase_url = \"https://api.deepseek.com\"\nrequires_openai_auth = false\nexperimental_bearer_token = \"sk-test\"\n";
        let st = detect_agent_with_config("codex", Some(exe), Some(cfg));
        assert!(st.installed);
        assert_eq!(st.login, "yes");
    }

    #[test]
    fn missing_cli_is_not_installed() {
        let st = detect_agent_with("claude", None);
        assert!(!st.installed);
        assert_eq!(st.login, "unknown");
        let st = detect_dsh_with(None, Some("refs:\n  DEEPSEEK_API_KEY: sk-x\n"), None);
        assert!(!st.installed);
        assert_eq!(st.id, "deepseek");
        assert_eq!(st.login, "unknown");
    }

    #[cfg(unix)]
    #[test]
    fn detect_fake_dsh_reports_version_and_login_from_stored_credentials() {
        let dir = tempfile::tempdir().unwrap();
        let exe = write_script(dir.path(), "dsh", "#!/bin/sh\necho '0.4.0-rc.2'\n");
        let st = detect_dsh_with(
            Some(exe.clone()),
            Some("refs:\n  DEEPSEEK_API_KEY: sk-x\n"),
            None,
        );
        assert!(st.installed);
        assert_eq!(st.id, "deepseek");
        assert_eq!(st.version.as_deref(), Some("0.4.0-rc.2"));
        assert_eq!(st.login, "yes");
        assert_eq!(st.sandbox.as_deref(), Some("available"));
        // 没有任何凭据来源 → 未登录（CI 环境不导出 DEEPSEEK_API_KEY）
        let st = detect_dsh_with(Some(exe), None, None);
        assert_eq!(st.login, "no");
    }
}
