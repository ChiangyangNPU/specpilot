//! 登录态判定与鉴权错误识别（VA-6 已实机核实）。
//!
//! @author chiangyang

use serde::{Deserialize, Serialize};

/// 登录态判定结果：已登录 / 未登录 / 无法判定（CLI 输出不符合已知格式时为 `Unknown`）；序列化为小写。
///
/// @author chiangyang
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LoginState {
    Yes,
    No,
    Unknown,
}

/// 鉴权错误模式（大小写不敏感匹配）。
///
/// @author chiangyang
pub const AUTH_ERROR_PATTERNS: &[&str] = &[
    "not logged in",
    "not authenticated",
    "invalid api key",
    "unauthorized",
    "authentication_error",
    "HTTP 401",
    "login required",
];

/// 文本是否命中 `AUTH_ERROR_PATTERNS` 之一（两边都转小写后做子串匹配）。
///
/// @author chiangyang
pub fn is_auth_error(text: &str) -> bool {
    let lower = text.to_lowercase();
    AUTH_ERROR_PATTERNS
        .iter()
        .any(|p| lower.contains(&p.to_lowercase()))
}

/// claude：`claude auth status --json` 输出 JSON，读取 `loggedIn` 布尔。
///
/// @author chiangyang
pub fn parse_claude_login(stdout: &str) -> LoginState {
    match serde_json::from_str::<serde_json::Value>(stdout) {
        Ok(v) => match v.get("loggedIn").and_then(|x| x.as_bool()) {
            Some(true) => LoginState::Yes,
            Some(false) => LoginState::No,
            None => LoginState::Unknown,
        },
        Err(_) => LoginState::Unknown,
    }
}

/// codex：`codex login status` 输出纯文本（VA-6），必须解析文本。
///
/// @author chiangyang
pub fn parse_codex_login(stdout: &str) -> LoginState {
    let text = stdout.trim();
    if text.contains("Not logged in") {
        LoginState::No
    } else if text.starts_with("Logged in") || text.contains("Logged in using") {
        LoginState::Yes
    } else {
        LoginState::Unknown
    }
}

/// codex 自定义供应商（如 CC Switch 写入的配置）登录态判定。
///
/// `codex login status` 只检查 OpenAI 官方登录态（`~/.codex/auth.json`），
/// 对 `model_provider = "custom"` + `[model_providers.custom]` 这类自带凭证的配置
/// 仍会报 `Not logged in`，因此额外解析 config.toml：
/// - `experimental_bearer_token` 非空 → 可用（Yes）
/// - `env_key` 指定的环境变量非空 → Yes；环境变量缺失 → No
/// - `requires_openai_auth = false`（本地/免鉴权供应商）→ Yes
/// - 默认 `openai` 或无法判断 → None（回退到 `codex login status`）
///
/// @author chiangyang
pub fn codex_custom_provider_login(
    config_toml: &str,
    env_lookup: impl Fn(&str) -> Option<String>,
) -> Option<LoginState> {
    let doc: toml::Value = toml::from_str(config_toml).ok()?;
    let provider_id = doc
        .get("model_provider")
        .and_then(|v| v.as_str())
        .unwrap_or("openai");
    if provider_id == "openai" {
        return None;
    }
    let provider = doc.get("model_providers")?.get(provider_id)?;
    if let Some(token) = provider
        .get("experimental_bearer_token")
        .and_then(|v| v.as_str())
    {
        if !token.trim().is_empty() {
            return Some(LoginState::Yes);
        }
    }
    if let Some(var) = provider.get("env_key").and_then(|v| v.as_str()) {
        if !var.trim().is_empty() {
            let set = env_lookup(var)
                .map(|v| !v.trim().is_empty())
                .unwrap_or(false);
            return Some(if set { LoginState::Yes } else { LoginState::No });
        }
    }
    if provider
        .get("requires_openai_auth")
        .and_then(|v| v.as_bool())
        == Some(false)
    {
        return Some(LoginState::Yes);
    }
    None
}

/// 综合 CLI 状态与本地配置得到 codex 最终登录态：
/// CLI 说已登录则已登录；否则看自定义供应商配置；再否则看 `OPENAI_API_KEY` 环境变量；
/// 都没有时保留 CLI 结论。
///
/// @author chiangyang
pub fn resolve_codex_login(
    cli: LoginState,
    config_toml: Option<&str>,
    env_lookup: impl Fn(&str) -> Option<String>,
) -> LoginState {
    if cli == LoginState::Yes {
        return LoginState::Yes;
    }
    if let Some(cfg) = config_toml {
        if let Some(state) = codex_custom_provider_login(cfg, &env_lookup) {
            return state;
        }
    }
    let has_api_key = env_lookup("OPENAI_API_KEY")
        .map(|v| !v.trim().is_empty())
        .unwrap_or(false);
    if has_api_key {
        return LoginState::Yes;
    }
    cli
}

/// dsh 没有 `login status` 可查，按 headless 的凭据解析顺序看本地来源：
/// 启动环境 `DEEPSEEK_API_KEY` → `$DSH_HOME/.env` → 已保存凭据 `.credentials.yaml`
/// （`refs` 下任一非空密钥，含 CC Switch 写入的自定义供应商密钥；或 DeepSeek 账号登录记录）。
/// SpecPilot 运行时叠加恢复 patch，已保存凭据对 headless 任务同样生效，所以任一来源存在即视为已登录。
///
/// @author chiangyang
pub fn resolve_dsh_login(
    credentials_yaml: Option<&str>,
    dotenv: Option<&str>,
    env_lookup: impl Fn(&str) -> Option<String>,
) -> LoginState {
    let has_key = env_lookup("DEEPSEEK_API_KEY")
        .map(|v| !v.trim().is_empty())
        .unwrap_or(false);
    if has_key || dotenv.is_some_and(|t| dotenv_has_key(t, "DEEPSEEK_API_KEY")) {
        return LoginState::Yes;
    }
    match credentials_yaml {
        Some(doc) if dsh_credentials_have_login(doc) => LoginState::Yes,
        // 已安装但找不到任何凭据来源
        _ => LoginState::No,
    }
}

/// `.env` 文本里 `KEY=` 的值非空（忽略注释行）。
///
/// @author chiangyang
fn dotenv_has_key(text: &str, key: &str) -> bool {
    text.lines().any(|line| {
        let line = line.trim();
        if line.starts_with('#') {
            return false;
        }
        // 去掉包裹引号后判空：`KEY=""` / `KEY=''` 视为未设置
        line.split_once('=')
            .map(|(k, v)| {
                k.trim() == key && !v.trim().trim_matches('"').trim_matches('\'').is_empty()
            })
            .unwrap_or(false)
    })
}

/// 文本级检查 `.credentials.yaml`：`refs` 段有非空值，或 `records` 段有 DeepSeek 账号记录。
/// 不引入 YAML 解析器，也不读取具体的值。
///
/// @author chiangyang
fn dsh_credentials_have_login(yaml: &str) -> bool {
    let mut section = String::new();
    for raw in yaml.lines() {
        let line = raw.trim_end();
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        // 靠缩进区分层级：顶格行是顶层键（取作当前段名），带缩进的行按当前段判定
        if !line.starts_with([' ', '\t']) {
            section = trimmed.split(':').next().unwrap_or("").trim().to_string();
            continue;
        }
        match section.as_str() {
            "refs" => {
                if let Some((_, v)) = trimmed.split_once(':') {
                    if !v.trim().is_empty() {
                        return true;
                    }
                }
            }
            "records" if trimmed.starts_with("deepseek-account-platform/") => return true,
            _ => {}
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn claude_login_parses_json_logged_in() {
        assert_eq!(
            parse_claude_login(r#"{"loggedIn": true, "authMethod": "oauth_token"}"#),
            LoginState::Yes
        );
        assert_eq!(parse_claude_login(r#"{"loggedIn": false}"#), LoginState::No);
        assert_eq!(parse_claude_login("not json"), LoginState::Unknown);
        assert_eq!(parse_claude_login(r#"{"other": 1}"#), LoginState::Unknown);
    }

    #[test]
    fn codex_login_parses_text_not_exit_code() {
        assert_eq!(parse_codex_login("Not logged in"), LoginState::No);
        assert_eq!(
            parse_codex_login("Logged in using ChatGPT"),
            LoginState::Yes
        );
        assert_eq!(parse_codex_login("weird output"), LoginState::Unknown);
    }

    #[test]
    fn codex_custom_provider_with_bearer_token_is_logged_in() {
        let cfg = r#"
model_provider = "custom"

[model_providers.custom]
name = "deepseek"
base_url = "https://api.deepseek.com"
wire_api = "responses"
requires_openai_auth = false
experimental_bearer_token = "sk-test"
"#;
        assert_eq!(
            codex_custom_provider_login(cfg, |_| None),
            Some(LoginState::Yes)
        );
    }

    #[test]
    fn codex_custom_provider_env_key_depends_on_env() {
        let cfg = r#"
model_provider = "relay"

[model_providers.relay]
base_url = "https://relay.example.com"
env_key = "RELAY_API_KEY"
"#;
        assert_eq!(
            codex_custom_provider_login(cfg, |k| (k == "RELAY_API_KEY")
                .then(|| "secret".to_string())),
            Some(LoginState::Yes)
        );
        assert_eq!(
            codex_custom_provider_login(cfg, |_| None),
            Some(LoginState::No)
        );
    }

    #[test]
    fn codex_custom_provider_without_openai_auth_is_logged_in() {
        let cfg = r#"
model_provider = "local"

[model_providers.local]
base_url = "http://127.0.0.1:11434/v1"
requires_openai_auth = false
"#;
        assert_eq!(
            codex_custom_provider_login(cfg, |_| None),
            Some(LoginState::Yes)
        );
    }

    #[test]
    fn codex_default_provider_falls_back_to_cli_status() {
        let cfg = "model_provider = \"openai\"\n";
        assert_eq!(codex_custom_provider_login(cfg, |_| None), None);
        assert_eq!(
            resolve_codex_login(LoginState::No, Some(cfg), |_| None),
            LoginState::No
        );
    }

    #[test]
    fn resolve_codex_login_overrides_cli_not_logged_in_with_custom_provider() {
        let cfg = r#"
model_provider = "custom"

[model_providers.custom]
base_url = "https://api.deepseek.com"
experimental_bearer_token = "sk-test"
"#;
        assert_eq!(
            resolve_codex_login(LoginState::No, Some(cfg), |_| None),
            LoginState::Yes
        );
        // CLI 已登录直接信任
        assert_eq!(
            resolve_codex_login(LoginState::Yes, None, |_| None),
            LoginState::Yes
        );
        // OPENAI_API_KEY 环境变量也可用
        assert_eq!(
            resolve_codex_login(LoginState::No, None, |k| (k == "OPENAI_API_KEY")
                .then(|| "sk-env".to_string())),
            LoginState::Yes
        );
    }

    #[test]
    fn auth_error_patterns_case_insensitive() {
        assert!(is_auth_error("Error: Not logged in. Run claude login"));
        assert!(is_auth_error("HTTP 401 Unauthorized"));
        assert!(is_auth_error("authentication_error: invalid api key"));
        assert!(!is_auth_error("file not found"));
        assert_eq!(AUTH_ERROR_PATTERNS.len(), 7);
    }

    #[test]
    fn dsh_login_from_env_dotenv_or_stored_credentials() {
        // 启动环境里的 DEEPSEEK_API_KEY
        assert_eq!(
            resolve_dsh_login(None, None, |k| (k == "DEEPSEEK_API_KEY")
                .then(|| "sk-x".to_string())),
            LoginState::Yes
        );
        // $DSH_HOME/.env
        assert_eq!(
            resolve_dsh_login(None, Some("# comment\nDEEPSEEK_API_KEY=sk-env\n"), |_| None),
            LoginState::Yes
        );
        assert_eq!(
            resolve_dsh_login(None, Some("DEEPSEEK_API_KEY=\"\"\nOTHER=1\n"), |_| None),
            LoginState::No
        );
        // 已保存凭据：refs 下的密钥（CC Switch 写入）或账号登录记录
        let cc_switch = "version: 1\nrefs:\n  CC_SWITCH_DSH_CC_SWITCH_DEEP_SEEK: sk-cc\n";
        assert_eq!(
            resolve_dsh_login(Some(cc_switch), None, |_| None),
            LoginState::Yes
        );
        let account =
            "version: 1\nrecords:\n  deepseek-account-platform/default:\n    kind: oauth\n";
        assert_eq!(
            resolve_dsh_login(Some(account), None, |_| None),
            LoginState::Yes
        );
        // 文件存在但没有可用凭据 / 文件不存在
        assert_eq!(
            resolve_dsh_login(Some("version: 1\nrefs:\nrecords:\n"), None, |_| None),
            LoginState::No
        );
        assert_eq!(resolve_dsh_login(None, None, |_| None), LoginState::No);
        // 空值不算
        assert_eq!(
            resolve_dsh_login(None, None, |k| (k == "DEEPSEEK_API_KEY")
                .then(|| "  ".to_string())),
            LoginState::No
        );
    }
}
