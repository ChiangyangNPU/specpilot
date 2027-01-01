//! 设置 commands：get_settings / update_settings（修改即保存）。
//! 设置持久化在 settings 表的 `app_settings` 键；agent 设置单独存于 `agent_settings`，读取时合并进来。
//!
//! @author chiangyang

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager, State};

use crate::app_state::AppState;
use crate::cmd::agents::AgentSettingsDto;
use crate::error::{AppError, AppResult, ErrorCode};

/// `themePreset` 字段缺省值：`default`。
///
/// @author chiangyang
fn default_preset() -> String {
    "default".to_string()
}

/// 外观设置。
///
/// @author chiangyang
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppearanceDto {
    /// 主题：`system` / `light` / `dark`。
    pub theme: String,
    /// 主题预设（配色）id，取值见 `THEME_PRESETS`；反序列化缺省为 `default`。
    #[serde(default = "default_preset")]
    pub theme_preset: String,
    /// 编辑器字号，单位 px；取值 10..=20，缺省 13。
    pub editor_font_size: u32,
}

/// `themePreset` 的取值白名单；前端据此提供对应配色方案。
///
/// @author chiangyang
const THEME_PRESETS: &[&str] = &["default", "sepia", "green", "glass", "liquid"];

/// `autoCheckUpdate` 字段缺省值：`false`（关闭）。
///
/// @author chiangyang
fn default_auto_check() -> bool {
    false
}

/// 通用设置。
///
/// @author chiangyang
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GeneralDto {
    /// 并发执行的流水线运行上限，取值 1..=32，缺省 3。
    pub max_parallel: u32,
    /// 启动时是否自动检查更新；反序列化缺省为 `false`。
    #[serde(default = "default_auto_check")]
    pub auto_check_update: bool,
}

/// Skill 远程源的镜像（仓库地址 + 分支）；列表顺序即尝试顺序。
///
/// @author chiangyang
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MirrorDto {
    /// git 仓库地址。
    pub url: String,
    /// 分支名。
    pub branch: String,
}

/// 应用设置聚合体（`get_settings` / `update_settings` 的返回体）。
///
/// @author chiangyang
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingsDto {
    /// 按 agent id（`claude` / `codex` / `deepseek`）索引的 agent 设置。
    pub agents: std::collections::BTreeMap<String, AgentSettingsDto>,
    /// Skill 源配置（`SkillSource` 的 JSON，`kind` 为 `local` / `remote`）；未设置为 `None`。
    pub skill_source: Option<serde_json::Value>,
    /// 镜像顺序；缺省 gitee 在前、github 在后。
    pub mirror_order: Vec<MirrorDto>,
    /// 外观设置。
    pub appearance: AppearanceDto,
    /// 通用设置。
    pub general: GeneralDto,
    /// 界面语言：`zh-CN` / `en-US`；缺省 `zh-CN`。
    pub language: String,
}

impl Default for SettingsDto {
    /// 出厂默认值：三个 agent 均为默认设置，gitee（master）与 github（main）两个镜像，
    /// 并发上限 3，字号 13，语言 `zh-CN`。
    ///
    /// @author chiangyang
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

/// 读取设置：`app_settings` 键反序列化为 `SettingsDto`（缺失或损坏时取默认值），
/// 再用 `agent_settings` 键逐个覆盖对应 agent 的设置。
///
/// @author chiangyang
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

/// 读取全部设置（逻辑见 `load`）。
///
/// @author chiangyang
#[tauri::command]
pub fn get_settings(state: State<'_, AppState>) -> AppResult<SettingsDto> {
    load(&state)
}

/// 局部更新：只接受 `appearance` / `general` / `mirrorOrder` / `language` / `skillSource` 键。
/// 逐项校验取值（非法返回 `VALIDATION_FAILED`，`details.field` 指出字段），通过后整体写回
/// `app_settings` 并返回更新后的完整设置。镜像列表会丢弃 `url` 或 `branch` 为空的条目，过滤后为空
/// 则保留原列表；`skillSource` 不校验、原样保存；`autoCheckUpdate` 变更会同步到更新器的运行时开关。
///
/// @author chiangyang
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
