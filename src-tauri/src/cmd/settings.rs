//! 设置 commands：get_settings / update_settings（修改即保存）。

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager, State};

use crate::app_state::AppState;
use crate::cmd::agents::AgentSettingsDto;
use crate::error::{AppError, AppResult, ErrorCode};

fn default_preset() -> String {
    "default".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppearanceDto {
    pub theme: String,
    #[serde(default = "default_preset")]
    pub theme_preset: String,
    pub editor_font_size: u32,
}

const THEME_PRESETS: &[&str] = &["default", "sepia", "green", "glass", "liquid"];

fn default_auto_check() -> bool {
    false
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GeneralDto {
    pub max_parallel: u32,
    #[serde(default = "default_auto_check")]
    pub auto_check_update: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MirrorDto {
    pub url: String,
    pub branch: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingsDto {
    pub agents: std::collections::BTreeMap<String, AgentSettingsDto>,
    pub skill_source: Option<serde_json::Value>,
    pub mirror_order: Vec<MirrorDto>,
    pub appearance: AppearanceDto,
    pub general: GeneralDto,
    pub language: String,
}

impl Default for SettingsDto {
    fn default() -> Self {
        let mut agents = std::collections::BTreeMap::new();
        agents.insert("claude".into(), AgentSettingsDto::default());
        agents.insert("codex".into(), AgentSettingsDto::default());
        agents.insert("deepseek".into(), AgentSettingsDto::default());
        Self {
            agents,
            skill_source: None,
            mirror_order: vec![
                MirrorDto {
                    url: "https://gitee.com/ChiangyangNPU/spec-pilot".into(),
                    branch: "master".into(),
                },
                MirrorDto {
                    url: "https://github.com/ChiangyangNPU/spec-pilot".into(),
                    branch: "main".into(),
                },
            ],
            appearance: AppearanceDto {
                theme: "system".into(),
                theme_preset: "default".into(),
                editor_font_size: 13,
            },
            general: GeneralDto {
                max_parallel: 3,
                auto_check_update: false,
            },
            language: "zh-CN".into(),
        }
    }
}

fn load(state: &State<'_, AppState>) -> AppResult<SettingsDto> {
    let store = state
        .store
        .lock()
        .map_err(|_| AppError::new(ErrorCode::InternalError, "store lock"))?;
    let raw = store.get_setting("app_settings")?;
    let mut settings: SettingsDto = raw
        .and_then(|s| serde_json::from_str::<SettingsDto>(&s).ok())
        .unwrap_or_default();
    // 合并已存的 agent 设置
    if let Some(agents_raw) = store.get_setting("agent_settings")? {
        if let Ok(map) = serde_json::from_str::<serde_json::Value>(&agents_raw) {
            if let Some(obj) = map.as_object() {
                for (k, v) in obj {
                    if let Ok(a) = serde_json::from_value::<AgentSettingsDto>(v.clone()) {
                        settings.agents.insert(k.clone(), a);
                    }
                }
            }
        }
    }
    Ok(settings)
}

#[tauri::command]
pub fn get_settings(state: State<'_, AppState>) -> AppResult<SettingsDto> {
    load(&state)
}

/// 局部更新：只接受 `appearance` / `general` / `mirrorOrder` / `language` / `skillSource` 键。
#[tauri::command]
pub fn update_settings(
    patch: serde_json::Value,
    app: AppHandle,
    state: State<'_, AppState>,
) -> AppResult<SettingsDto> {
    let mut current = load(&state)?;
    if let Some(v) = patch
        .get("general")
        .and_then(|g| g.get("maxParallel"))
        .and_then(|n| n.as_u64())
    {
        if v == 0 || v > 32 {
            return Err(
                AppError::new(ErrorCode::ValidationFailed, "maxParallel must be 1..=32")
                    .with_details(serde_json::json!({"field": "general.maxParallel"})),
            );
        }
        current.general.max_parallel = v as u32;
    }
    if let Some(enabled) = patch
        .get("general")
        .and_then(|g| g.get("autoCheckUpdate"))
        .and_then(|b| b.as_bool())
    {
        current.general.auto_check_update = enabled;
        if let Some(updater) = app.try_state::<crate::updater::UpdaterState>() {
            updater.set_auto(enabled);
        }
    }
    if let Some(app) = patch.get("appearance") {
        if let Some(theme) = app.get("theme").and_then(|t| t.as_str()) {
            if !matches!(theme, "system" | "light" | "dark") {
                return Err(AppError::new(ErrorCode::ValidationFailed, "invalid theme")
                    .with_details(serde_json::json!({"field": "appearance.theme"})));
            }
            current.appearance.theme = theme.to_string();
        }
        if let Some(preset) = app.get("themePreset").and_then(|p| p.as_str()) {
            if !THEME_PRESETS.contains(&preset) {
                return Err(
                    AppError::new(ErrorCode::ValidationFailed, "invalid theme preset")
                        .with_details(serde_json::json!({"field": "appearance.themePreset"})),
                );
            }
            current.appearance.theme_preset = preset.to_string();
        }
        if let Some(size) = app.get("editorFontSize").and_then(|n| n.as_u64()) {
            if !(10..=20).contains(&size) {
                return Err(AppError::new(
                    ErrorCode::ValidationFailed,
                    "editorFontSize must be 10..=20",
                )
                .with_details(serde_json::json!({"field": "appearance.editorFontSize"})));
            }
            current.appearance.editor_font_size = size as u32;
        }
    }
    if let Some(mirrors) = patch.get("mirrorOrder").and_then(|m| m.as_array()) {
        let mut parsed = Vec::new();
        for m in mirrors {
            let url = m.get("url").and_then(|u| u.as_str()).unwrap_or("");
            let branch = m.get("branch").and_then(|b| b.as_str()).unwrap_or("");
            if !url.is_empty() && !branch.is_empty() {
                parsed.push(MirrorDto {
                    url: url.to_string(),
                    branch: branch.to_string(),
                });
            }
        }
        if !parsed.is_empty() {
            current.mirror_order = parsed;
        }
    }
    if let Some(src) = patch.get("skillSource") {
        current.skill_source = Some(src.clone());
    }
    if let Some(lang) = patch.get("language").and_then(|l| l.as_str()) {
        if !matches!(lang, "zh-CN" | "en-US") {
            return Err(
                AppError::new(ErrorCode::ValidationFailed, "invalid language")
                    .with_details(serde_json::json!({"field": "language"})),
            );
        }
        current.language = lang.to_string();
    }
    let store = state
        .store
        .lock()
        .map_err(|_| AppError::new(ErrorCode::InternalError, "store lock"))?;
    store.set_setting(
        "app_settings",
        &serde_json::to_string(&current)
            .map_err(|e| AppError::new(ErrorCode::InternalError, e.to_string()))?,
    )?;
    Ok(current)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_settings_shape() {
        let s = SettingsDto::default();
        assert_eq!(s.general.max_parallel, 3);
        assert!(!s.general.auto_check_update);
        assert_eq!(s.mirror_order.len(), 2);
        assert_eq!(s.mirror_order[0].branch, "master");
        assert_eq!(s.mirror_order[1].branch, "main");
        assert_eq!(s.appearance.editor_font_size, 13);
        assert!(
            s.agents.contains_key("claude")
                && s.agents.contains_key("codex")
                && s.agents.contains_key("deepseek")
        );
    }
}
