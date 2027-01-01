//! 流水线定义 commands：list_pipelines / get_pipeline / save_pipeline /
//! set_pipeline_enabled / duplicate_pipeline / validate_pipeline / preview_template。
//! 自定义定义以 TOML 存放在 app 数据目录 `pipelines/<id>.toml`；内置 specpilot 只读。

use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tauri::State;

use crate::app_state::AppState;
use crate::error::{AppError, AppResult, ErrorCode};
use crate::pipeline::builtin::SPECPILOT_TOML;
use crate::pipeline::definition::{parse_definition, PipelineDefinition, ValidationError};
use crate::pipeline::template::{extract_vars, render, ProjectCommands, TemplateContext};
use crate::pipeline::validate::validate;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PipelineSummary {
    pub id: String,
    pub name: String,
    pub version: String,
    pub enabled: bool,
    pub builtin: bool,
    pub valid: bool,
    pub errors: Vec<ValidationError>,
}

fn pipelines_dir(state: &State<'_, AppState>) -> PathBuf {
    state.data_dir.join("pipelines")
}

fn disabled_ids(state: &State<'_, AppState>) -> Vec<String> {
    state
        .store
        .lock()
        .ok()
        .and_then(|s| s.get_setting("pipeline_disabled").ok().flatten())
        .and_then(|raw| serde_json::from_str::<Vec<String>>(&raw).ok())
        .unwrap_or_default()
}

fn summary_of(
    content: &str,
    fallback_id: &str,
    builtin: bool,
    enabled_override: bool,
) -> PipelineSummary {
    match parse_definition(content) {
        Ok(def) => {
            let errs = validate(&def, None);
            PipelineSummary {
                id: if def.meta.id.is_empty() {
                    fallback_id.to_string()
                } else {
                    def.meta.id.clone()
                },
                name: if def.meta.name.is_empty() {
                    fallback_id.to_string()
                } else {
                    def.meta.name.clone()
                },
                version: def.meta.version.clone(),
                enabled: enabled_override && def.meta.enabled,
                builtin,
                valid: errs.is_empty(),
                errors: errs,
            }
        }
        Err(errs) => PipelineSummary {
            id: fallback_id.to_string(),
            name: fallback_id.to_string(),
            version: String::new(),
            enabled: enabled_override,
            builtin,
            valid: false,
            errors: errs,
        },
    }
}

fn list_custom(state: &State<'_, AppState>) -> Vec<PipelineSummary> {
    let dir = pipelines_dir(state);
    let disabled = disabled_ids(state);
    let mut out = Vec::new();
    if let Ok(entries) = std::fs::read_dir(&dir) {
        for e in entries.flatten() {
            let p = e.path();
            if p.extension().and_then(|x| x.to_str()) != Some("toml") {
                continue;
            }
            let stem = p
                .file_stem()
                .and_then(|x| x.to_str())
                .unwrap_or("")
                .to_string();
            let Ok(content) = std::fs::read_to_string(&p) else {
                continue;
            };
            let enabled = !disabled.contains(&stem);
            out.push(summary_of(&content, &stem, false, enabled));
        }
    }
    out.sort_by(|a, b| a.id.cmp(&b.id));
    out
}

#[tauri::command]
pub fn list_pipelines(
    _project_id: Option<i64>,
    state: State<'_, AppState>,
) -> Vec<PipelineSummary> {
    let mut all = vec![summary_of(SPECPILOT_TOML, "specpilot", true, true)];
    all.extend(list_custom(&state));
    all
}

#[tauri::command]
pub fn get_pipeline(id: String, state: State<'_, AppState>) -> AppResult<Value> {
    if id == "specpilot" {
        return Ok(json!({
            "id": "specpilot", "name": "SpecPilot", "builtin": true, "toml": SPECPILOT_TOML
        }));
    }
    let path = pipelines_dir(&state).join(format!("{id}.toml"));
    let content = std::fs::read_to_string(&path).map_err(|_| {
        AppError::new(
            ErrorCode::PipelineNotFound,
            format!("pipeline not found: {id}"),
        )
    })?;
    let name = parse_definition(&content)
        .map(|d| d.meta.name)
        .unwrap_or_else(|_| id.clone());
    Ok(json!({"id": id, "name": name, "builtin": false, "toml": content}))
}

#[tauri::command]
pub fn save_pipeline(toml_text: String, state: State<'_, AppState>) -> AppResult<PipelineSummary> {
    let def = match parse_definition(&toml_text) {
        Ok(d) => d,
        Err(errs) => {
            return Err(AppError::new(ErrorCode::PipelineInvalid, "TOML 解析失败")
                .with_details(json!({"errors": errs})))
        }
    };
    if def.meta.id == "specpilot" {
        return Err(AppError::new(ErrorCode::PipelineReadOnly, "内置定义只读"));
    }
    let errs = validate(&def, None);
    if !errs.is_empty() {
        return Err(
            AppError::new(ErrorCode::PipelineInvalid, "流水线定义校验失败")
                .with_details(json!({"errors": errs})),
        );
    }
    let dir = pipelines_dir(&state);
    std::fs::create_dir_all(&dir)?;
    std::fs::write(
        dir.join(format!("{}.toml", def.meta.id)),
        toml_text.as_bytes(),
    )?;
    let enabled = !disabled_ids(&state).contains(&def.meta.id);
    Ok(summary_of(&toml_text, &def.meta.id, false, enabled))
}

#[tauri::command]
pub fn set_pipeline_enabled(
    id: String,
    enabled: bool,
    state: State<'_, AppState>,
) -> AppResult<()> {
    if id == "specpilot" {
        return Err(AppError::new(
            ErrorCode::PipelineReadOnly,
            "内置定义不可禁用",
        ));
    }
    if !pipelines_dir(&state).join(format!("{id}.toml")).is_file() {
        return Err(AppError::new(
            ErrorCode::PipelineNotFound,
            format!("pipeline not found: {id}"),
        ));
    }
    let store = state
        .store
        .lock()
        .map_err(|_| AppError::new(ErrorCode::InternalError, "store lock"))?;
    let mut disabled = disabled_ids(&state);
    if enabled {
        disabled.retain(|x| x != &id);
    } else if !disabled.contains(&id) {
        disabled.push(id);
    }
    store.set_setting(
        "pipeline_disabled",
        &serde_json::to_string(&disabled).unwrap_or_else(|_| "[]".into()),
    )?;
    Ok(())
}

fn replace_meta_field(toml_text: &str, field: &str, value: &str) -> Option<String> {
    let mut lines: Vec<String> = toml_text.lines().map(|s| s.to_string()).collect();
    let mut in_meta = false;
    for line in lines.iter_mut() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') {
            in_meta = trimmed == "[meta]";
            continue;
        }
        if in_meta {
            if let Some(rest) = trimmed.strip_prefix(field) {
                if rest.trim_start().starts_with('=') {
                    *line = format!("{field} = \"{value}\"");
                    return Some(lines.join("\n") + "\n");
                }
            }
        }
    }
    None
}

#[tauri::command]
pub fn duplicate_pipeline(
    source_id: String,
    new_id: String,
    new_name: String,
    state: State<'_, AppState>,
) -> AppResult<PipelineSummary> {
    if new_id.is_empty()
        || !new_id
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_')
        || new_id == "specpilot"
    {
        return Err(AppError::new(ErrorCode::InvalidId, "无效的流水线 id"));
    }
    let source = if source_id == "specpilot" {
        SPECPILOT_TOML.to_string()
    } else {
        std::fs::read_to_string(pipelines_dir(&state).join(format!("{source_id}.toml"))).map_err(
            |_| {
                AppError::new(
                    ErrorCode::PipelineNotFound,
                    format!("pipeline not found: {source_id}"),
                )
            },
        )?
    };
    let Some(mut copy) = replace_meta_field(&source, "id", &new_id) else {
        return Err(AppError::new(
            ErrorCode::PipelineInvalid,
            "缺少 [meta] id 字段",
        ));
    };
    if let Some(c2) = replace_meta_field(&copy, "name", &new_name) {
        copy = c2;
    }
    // 校验新定义
    let def = parse_definition(&copy).map_err(|errs| {
        AppError::new(ErrorCode::PipelineInvalid, "复制后的定义无法解析")
            .with_details(json!({"errors": errs}))
    })?;
    let errs = validate(&def, None);
    if !errs.is_empty() {
        return Err(
            AppError::new(ErrorCode::PipelineInvalid, "复制后的定义校验失败")
                .with_details(json!({"errors": errs})),
        );
    }
    save_pipeline(copy, state)
}

#[tauri::command]
pub fn validate_pipeline(toml_text: String, _project_id: Option<i64>) -> Value {
    match parse_definition(&toml_text) {
        Ok(def) => {
            let errs = validate(&def, None);
            json!({"ok": errs.is_empty(), "errors": errs})
        }
        Err(errs) => json!({"ok": false, "errors": errs}),
    }
}

/// 模板预览：渲染指定阶段的 prompt（不含 skill_dir 检查；越界路径仍被拒绝）。
#[tauri::command]
pub fn preview_template(
    pipeline_id: String,
    stage_id: String,
    project_id: i64,
    requirement: String,
    state: State<'_, AppState>,
) -> AppResult<Value> {
    let content = if pipeline_id == "specpilot" {
        SPECPILOT_TOML.to_string()
    } else {
        std::fs::read_to_string(pipelines_dir(&state).join(format!("{pipeline_id}.toml"))).map_err(
            |_| {
                AppError::new(
                    ErrorCode::PipelineNotFound,
                    format!("pipeline not found: {pipeline_id}"),
                )
            },
        )?
    };
    let def = parse_definition(&content).map_err(|errs| {
        AppError::new(ErrorCode::PipelineInvalid, "定义解析失败")
            .with_details(json!({"errors": errs}))
    })?;
    let stage = def
        .stages
        .iter()
        .find(|s| s.id == stage_id)
        .ok_or_else(|| {
            AppError::new(
                ErrorCode::ValidationFailed,
                format!("unknown stage: {stage_id}"),
            )
        })?;
    let row = {
        let store = state
            .store
            .lock()
            .map_err(|_| AppError::new(ErrorCode::InternalError, "store lock"))?;
        store.get_project(project_id)?.ok_or_else(|| {
            AppError::new(
                ErrorCode::ProjectNotFound,
                format!("project not found: {project_id}"),
            )
        })?
    };
    let root = PathBuf::from(&row.path);
    let skill_dir = crate::cmd::skill::resolve_active_skill_dir(&state).unwrap_or_default();
    let commands = ProjectCommands {
        build: row.commands_build.clone(),
        lint: row.commands_lint.clone(),
        test: row.commands_test.clone(),
    };
    let date = chrono::Local::now().format("%Y-%m-%d").to_string();
    let tctx = TemplateContext {
        skill_dir: &skill_dir,
        project_root: &root,
        project_name: &row.name,
        commands: &commands,
        requirement: &requirement,
        run_id: "preview",
        run_date: &date,
        run_summary: "",
        case_ids: "",
    };
    let rendered = render(stage.prompt.as_deref().unwrap_or(""), &tctx)
        .map_err(|e| AppError::new(e.code, e.message))?;
    let inputs = extract_vars(stage.prompt.as_deref().unwrap_or(""))
        .into_iter()
        .filter(|v| v.kind == "input" || v.kind == "skill")
        .map(|v| json!({"origin": if v.kind == "skill" { "skill" } else { "project" }, "path": v.name}))
        .collect::<Vec<_>>();
    Ok(json!({"rendered": rendered, "inputs": inputs}))
}

/// 计算 skill 模板 preflight 缺失文件（供 start_run 用）。
pub fn missing_skill_files(
    def: &crate::pipeline::definition::PipelineDefinition,
    skill_dir: &std::path::Path,
) -> Vec<String> {
    let mut missing = Vec::new();
    for stage in &def.stages {
        for text in [stage.prompt.as_deref(), stage.command.as_deref()]
            .into_iter()
            .flatten()
        {
            for v in extract_vars(text) {
                if v.kind == "skill" {
                    let p = skill_dir.join(&v.name);
                    if !p.is_file() && !missing.contains(&v.name) {
                        missing.push(v.name);
                    }
                }
            }
        }
    }
    missing
}

#[tauri::command]
pub fn parse_pipeline(toml_text: String) -> Value {
    match parse_definition(&toml_text) {
        Ok(def) => json!({
            "model": serde_json::to_value(&def).unwrap_or(Value::Null),
            "errors": []
        }),
        Err(errs) => json!({"model": null, "errors": errs}),
    }
}

#[tauri::command]
pub fn format_pipeline(model: Value) -> AppResult<Value> {
    let def: PipelineDefinition = serde_json::from_value(model).map_err(|e| {
        AppError::new(
            ErrorCode::ValidationFailed,
            format!("form model invalid: {e}"),
        )
    })?;
    let toml_text = toml::to_string(&def).map_err(|e| {
        AppError::new(
            ErrorCode::ValidationFailed,
            format!("toml serialize failed: {e}"),
        )
    })?;
    Ok(json!({"toml": toml_text}))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_and_format_builtin_roundtrip() {
        let def = crate::pipeline::builtin::builtin_specpilot().unwrap();
        let toml_text = toml::to_string(&def).expect("toml serialize");
        let def2 = parse_definition(&toml_text).expect("reparse formatted toml");
        assert_eq!(def2.meta.id, def.meta.id);
        assert_eq!(def2.meta.name, def.meta.name);
        assert_eq!(def2.stages.len(), def.stages.len());
        let errs = validate(&def2, None);
        assert!(errs.is_empty(), "roundtrip validate errors: {errs:?}");

        let parsed = parse_pipeline(toml_text.clone());
        assert!(parsed["errors"].as_array().unwrap().is_empty());
        assert!(parsed["model"].is_object());
        let formatted = format_pipeline(parsed["model"].clone()).unwrap();
        assert!(formatted["toml"].as_str().unwrap().contains("specpilot"));
    }

    #[test]
    fn parse_pipeline_reports_errors_for_bad_toml() {
        let v = parse_pipeline("[meta]\nid = \n".into());
        assert!(v["model"].is_null());
        assert!(!v["errors"].as_array().unwrap().is_empty());
    }
}
