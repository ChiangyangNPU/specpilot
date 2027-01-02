//! 流水线定义 commands：list_pipelines / get_pipeline / save_pipeline /
//! set_pipeline_enabled / duplicate_pipeline / validate_pipeline / preview_template。
//! 自定义定义以 TOML 存放在 app 数据目录 `pipelines/<id>.toml`；内置 specpilot 只读。
//! 另含 parse_pipeline / format_pipeline（表单模型与 TOML 互转）及供 `start_run` 使用的
//! `missing_skill_files`。
//!
//! @author chiangyang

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

/// 流水线列表项摘要：解析失败也能返回（错误放 `errors`，`valid` 为假），便于列表页展示坏定义。
///
/// @author chiangyang
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PipelineSummary {
    /// 流水线 id：解析成功取 `meta.id`，否则退回文件名（内置为 `specpilot`）。
    pub id: String,
    /// 展示名：`meta.name` 为空时退回 id。
    pub name: String,
    /// `meta.version`；解析失败为空串。
    pub version: String,
    /// 未被禁用且 `meta.enabled` 为真；解析失败时只看是否被禁用。
    pub enabled: bool,
    /// 是否为内置定义（`specpilot`）。
    pub builtin: bool,
    /// 静态校验是否通过（即 `errors` 为空）。
    pub valid: bool,
    /// 解析或校验错误；`valid` 为真时为空。
    pub errors: Vec<ValidationError>,
}

/// 自定义流水线定义目录：数据目录下 `pipelines/`。
///
/// @author chiangyang
fn pipelines_dir(state: &AppState) -> PathBuf {
    state.data_dir.join("pipelines")
}

/// 从已持有的 store 句柄读取被禁用的流水线 id（不自行加锁；调用方须已持有 store 锁）。
/// 读取或解析失败按「无禁用」处理。
///
/// @author chiangyang
fn disabled_ids_in(store: &crate::store::Store) -> Vec<String> {
    store
        .get_setting("pipeline_disabled")
        .ok()
        .flatten()
        .and_then(|raw| serde_json::from_str::<Vec<String>>(&raw).ok())
        .unwrap_or_default()
}

/// 被禁用的自定义流水线 id 列表（settings 表 `pipeline_disabled` 键，JSON 数组）；
/// 读取或解析失败按「无禁用」处理。
///
/// @author chiangyang
fn disabled_ids(state: &AppState) -> Vec<String> {
    state
        .store
        .lock()
        .map(|s| disabled_ids_in(&s))
        .unwrap_or_default()
}

/// 由 TOML 原文生成列表摘要：解析成功取 `meta` 字段并做静态校验；解析失败则用 `fallback_id`
/// 兜底、`valid = false`。`enabled` 需同时满足未被禁用（`enabled_override`）与 `meta.enabled`。
///
/// @author chiangyang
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

/// 扫描 `pipelines/` 下全部 `.toml` 文件生成摘要，按 id 升序；非 toml 文件与不可读文件跳过，
/// 文件名（去扩展名）作为 id 兜底。
///
/// @author chiangyang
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

/// 列出全部流水线摘要：内置 `specpilot` 固定排首位，其后为自定义定义（按 id 升序）。
/// `_project_id` 当前未使用。
///
/// @author chiangyang
#[tauri::command]
pub fn list_pipelines(
    _project_id: Option<i64>,
    state: State<'_, AppState>,
) -> Vec<PipelineSummary> {
    let mut all = vec![summary_of(SPECPILOT_TOML, "specpilot", true, true)];
    all.extend(list_custom(&state));
    all
}

/// 读取流水线定义原文：`{id, name, builtin, toml}`，`name` 取 `meta.name`（解析失败退回 id）。
/// 自定义定义不存在返回 `PIPELINE_NOT_FOUND`。
///
/// @author chiangyang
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

/// 保存自定义流水线：解析并静态校验通过后写入 `pipelines/<meta.id>.toml`（文件名取 TOML 内的
/// id，而非请求参数），返回最新摘要。内置 id 返回 `PIPELINE_READONLY`；解析 / 校验失败返回
/// `PIPELINE_INVALID`，`details.errors` 带全部错误。
///
/// @author chiangyang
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

/// 启用 / 禁用自定义流水线（实现）：在已持有的 store 锁内直接读取并写回 `pipeline_disabled`。
///
/// @author chiangyang
fn set_pipeline_enabled_impl(state: &AppState, id: &str, enabled: bool) -> AppResult<()> {
    if id == "specpilot" {
        return Err(AppError::new(
            ErrorCode::PipelineReadOnly,
            "内置定义不可禁用",
        ));
    }
    if !pipelines_dir(state).join(format!("{id}.toml")).is_file() {
        return Err(AppError::new(
            ErrorCode::PipelineNotFound,
            format!("pipeline not found: {id}"),
        ));
    }
    let store = state
        .store
        .lock()
        .map_err(|_| AppError::new(ErrorCode::InternalError, "store lock"))?;
    // 直接经已持有的 store 句柄读取，避免 disabled_ids() 再次加锁导致 std::sync::Mutex 死锁
    let mut disabled = disabled_ids_in(&store);
    if enabled {
        disabled.retain(|x| x != id);
    } else if !disabled.contains(&id.to_string()) {
        disabled.push(id.to_string());
    }
    store.set_setting(
        "pipeline_disabled",
        &serde_json::to_string(&disabled).unwrap_or_else(|_| "[]".into()),
    )?;
    Ok(())
}

/// 启用 / 禁用自定义流水线：维护 settings 表 `pipeline_disabled`（禁用 id 的 JSON 数组），不改 TOML。
/// 内置定义返回 `PIPELINE_READONLY`；定义文件不存在返回 `PIPELINE_NOT_FOUND`。
///
/// @author chiangyang
#[tauri::command]
pub fn set_pipeline_enabled(
    id: String,
    enabled: bool,
    state: State<'_, AppState>,
) -> AppResult<()> {
    set_pipeline_enabled_impl(&state, &id, enabled)
}

/// 文本级替换 TOML `meta` 表中的字符串字段为 `field = "value"`，其余行（含注释、排版）原样保留，
/// 便于复制定义时不丢用户注释。只在该表内、且字段名后紧跟 `=` 时才替换；找不到返回 `None`。
///
/// @author chiangyang
fn replace_meta_field(toml_text: &str, field: &str, value: &str) -> Option<String> {
    let mut lines: Vec<String> = toml_text.lines().map(|s| s.to_string()).collect();
    let mut in_meta = false;
    // 按行扫描而非解析再序列化（后者会丢注释与排版）；以方括号表头界定所属表，进入其他表即停止匹配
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

/// 复制流水线：以 `source_id`（可为内置 `specpilot`）为模板，把 `meta` 的 id / name 改为
/// `new_id` / `new_name` 后作为新定义保存，返回摘要。`new_id` 只允许小写字母、数字、`-`、`_`
/// 且不能是 `specpilot`（非法返回 `INVALID_ID`）；源不存在返回 `PIPELINE_NOT_FOUND`；
/// 复制后解析 / 校验失败返回 `PIPELINE_INVALID`。
///
/// @author chiangyang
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

/// 仅校验、不落盘：返回 `{ok, errors}`。解析失败与校验失败都体现在 `errors`，不返回 Err；
/// `_project_id` 当前未使用。
///
/// @author chiangyang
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
/// 返回 `{rendered, inputs}`，`inputs` 为该阶段 prompt 引用的文件来源（`origin` 为 `skill` 或
/// `project`，`path` 为引用名）；`run_id` 固定为 `preview`，`run_date` 取当天。
///
/// @author chiangyang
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
/// 扫描全部阶段的 prompt 与 command 模板，收集引用了但 `skill_dir` 下不存在的 `skill:` 文件（去重）。
///
/// @author chiangyang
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

/// TOML → 表单模型：解析成功返回 `{model, errors}`（`model` 为 `PipelineDefinition` 的 JSON，`errors`
/// 为空数组），失败返回 `model = null` 与非空 `errors`，不返回 Err。
///
/// @author chiangyang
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

/// 表单模型 → TOML：把 `PipelineDefinition` 的 JSON 反序列化后再序列化为 TOML 文本，返回 `{toml}`。
/// 模型不合法或序列化失败返回 `VALIDATION_FAILED`。
///
/// @author chiangyang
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

    #[test]
    fn set_pipeline_enabled_does_not_deadlock_on_store_lock() {
        // 回归：曾在持有 store 锁时调用 disabled_ids() 再次加锁导致死锁
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let dir = tempfile::tempdir().unwrap();
            let state = AppState::open(dir.path()).unwrap();
            let pdir = dir.path().join("pipelines");
            std::fs::create_dir_all(&pdir).unwrap();
            std::fs::write(pdir.join("demo.toml"), "").unwrap();
            set_pipeline_enabled_impl(&state, "demo", false).unwrap();
            let disabled: Vec<String> = {
                let store = state.store.lock().unwrap();
                serde_json::from_str(&store.get_setting("pipeline_disabled").unwrap().unwrap())
                    .unwrap()
            };
            let _ = tx.send(disabled);
        });
        let disabled = rx
            .recv_timeout(std::time::Duration::from_secs(10))
            .expect("set_pipeline_enabled 死锁：store 锁不可重入");
        assert_eq!(disabled, vec!["demo".to_string()]);
    }
}
