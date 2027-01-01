//! 流水线定义校验（AC-9.2 / 02-design 4.6.2）。
//!
//! @author chiangyang

use std::collections::{HashMap, HashSet};

use crate::pipeline::definition::{PipelineDefinition, Stage, ValidationError};
use crate::pipeline::template::{extract_vars, is_known_var};

/// 合法的阶段 `kind` 取值。
///
/// @author chiangyang
const KINDS: &[&str] = &["agent", "command", "gate", "checkpoint", "review"];

/// 词法判断相对路径是否未越出根目录：拒绝绝对路径、根与前缀，以及任何使深度为负的 `..`；不访问文件系统。
///
/// @author chiangyang
fn lexically_within(rel: &str) -> bool {
    use std::path::{Component, Path};
    let p = Path::new(rel);
    if p.is_absolute() {
        return false;
    }
    // 深度计数：`..` 减一、普通分量加一；深度一旦为负说明已越过根
    let mut depth = 0i32;
    for c in p.components() {
        match c {
            Component::ParentDir => {
                depth -= 1;
                if depth < 0 {
                    return false;
                }
            }
            Component::Normal(_) => depth += 1,
            Component::Prefix(_) | Component::RootDir => return false,
            Component::CurDir => {}
        }
    }
    true
}

/// id 规则（流水线 id 与阶段 id）：非空，仅小写字母、数字、`-`、`_`。
///
/// @author chiangyang
fn is_valid_id(id: &str) -> bool {
    !id.is_empty()
        && id
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_')
}

/// 校验定义并返回全部错误（不短路）：id 合法性与唯一性、各 kind 的必需字段、回边与引用的可达性、
/// `session` 引用、模板变量与路径边界、修复阶段可达性、至少一个 agent 阶段。
/// `skill_dir` 目前仅保留参数，skill 路径只做词法检查。
///
/// @author chiangyang
pub fn validate(
    def: &PipelineDefinition,
    skill_dir: Option<&std::path::Path>,
) -> Vec<ValidationError> {
    let mut errors: Vec<ValidationError> = Vec::new();

    // meta.id
    if !is_valid_id(&def.meta.id) {
        errors.push(ValidationError::new("INVALID_ID").field("meta.id"));
    }

    let mut index_of: HashMap<&str, usize> = HashMap::new();
    for (i, s) in def.stages.iter().enumerate() {
        if !is_valid_id(&s.id) {
            errors.push(ValidationError::new("INVALID_ID").field(&format!("stages[{i}].id")));
        } else if index_of.insert(s.id.as_str(), i).is_some() {
            errors.push(
                ValidationError::new("DUPLICATE_STAGE_ID")
                    .field(&format!("stages[{i}].id"))
                    .with_param("id", &s.id),
            );
        }
    }

    let mut has_agent = false;
    let mut referenced_as_on_fail: HashSet<String> = HashSet::new();

    for (i, s) in def.stages.iter().enumerate() {
        let path = format!("stages[{i}]");
        if !KINDS.contains(&s.kind.as_str()) {
            errors.push(ValidationError::new("MISSING_FIELD").field(&format!("{path}.kind")));
            continue;
        }

        // 种类必需字段
        match s.kind.as_str() {
            "agent" => {
                has_agent = true;
                if s.prompt.as_deref().unwrap_or("").trim().is_empty() {
                    errors.push(
                        ValidationError::new("MISSING_FIELD").field(&format!("{path}.prompt")),
                    );
                }
            }
            "command" => {
                if s.command.as_deref().unwrap_or("").trim().is_empty() {
                    errors.push(
                        ValidationError::new("MISSING_FIELD").field(&format!("{path}.command")),
                    );
                }
            }
            "gate" => {
                if s.gate.as_deref().unwrap_or("").trim().is_empty() {
                    errors
                        .push(ValidationError::new("MISSING_FIELD").field(&format!("{path}.gate")));
                }
            }
            "checkpoint" => {
                if s.document.as_deref().unwrap_or("").trim().is_empty() {
                    errors.push(
                        ValidationError::new("MISSING_FIELD").field(&format!("{path}.document")),
                    );
                }
            }
            "review" => {
                if s.prompt.as_deref().unwrap_or("").trim().is_empty() {
                    errors.push(
                        ValidationError::new("MISSING_FIELD").field(&format!("{path}.prompt")),
                    );
                }
                if s.target.as_deref().unwrap_or("").trim().is_empty() {
                    errors.push(
                        ValidationError::new("MISSING_FIELD").field(&format!("{path}.target")),
                    );
                }
            }
            _ => {}
        }

        if s.per_task.is_some() && s.kind != "agent" {
            errors.push(ValidationError::new("MISSING_FIELD").field(&format!("{path}.per_task")));
        }

        // on_fail 目标
        if let Some(of) = &s.on_fail {
            let resolved = of.resolve(def.meta.max_fix_rounds);
            match index_of.get(resolved.target.as_str()) {
                None => errors.push(
                    ValidationError::new("DANGLING_STAGE_REF")
                        .field(&format!("{path}.on_fail.target"))
                        .with_param("target", &resolved.target),
                ),
                Some(&target_idx) => {
                    let target = &def.stages[target_idx];
                    // 回边指向更晚的阶段时，目标必须是 entry = on_fail 的修复阶段
                    if target_idx > i && !target.entry_on_fail() {
                        errors.push(
                            ValidationError::new("INVALID_ON_FAIL_TARGET")
                                .field(&format!("{path}.on_fail.target"))
                                .with_param("target", &resolved.target),
                        );
                    }
                    referenced_as_on_fail.insert(resolved.target.clone());
                }
            }
        }

        // reject_targets / review.target
        for rt in &s.reject_targets {
            if !index_of.contains_key(rt.target.as_str()) {
                errors.push(
                    ValidationError::new("DANGLING_STAGE_REF")
                        .field(&format!("{path}.reject_targets"))
                        .with_param("target", &rt.target),
                );
            }
        }
        if let Some(t) = &s.target {
            if s.kind == "review" && !index_of.contains_key(t.as_str()) {
                errors.push(
                    ValidationError::new("DANGLING_STAGE_REF")
                        .field(&format!("{path}.target"))
                        .with_param("target", t),
                );
            }
        }

        // reuse:<id> 只允许同一 isolation 的更早 agent 阶段
        if let Some(sess) = &s.session {
            if let Some(prev) = sess.strip_prefix("reuse:") {
                match index_of.get(prev) {
                    Some(&prev_idx) if prev_idx < i => {
                        let prev = &def.stages[prev_idx];
                        if prev.kind != "agent" || prev.isolation() != s.isolation() {
                            errors.push(
                                ValidationError::new("INVALID_SESSION_REF")
                                    .field(&format!("{path}.session"))
                                    .with_param("ref", &prev.id),
                            );
                        }
                    }
                    _ => errors.push(
                        ValidationError::new("INVALID_SESSION_REF")
                            .field(&format!("{path}.session"))
                            .with_param("ref", prev),
                    ),
                }
            } else if sess != "new" {
                errors.push(
                    ValidationError::new("INVALID_SESSION_REF")
                        .field(&format!("{path}.session"))
                        .with_param("ref", sess),
                );
            }
        }

        // 模板变量与路径边界
        for (field_name, text) in [
            ("prompt", s.prompt.as_deref()),
            ("command", s.command.as_deref()),
        ] {
            if let Some(text) = text {
                for v in extract_vars(text) {
                    match v.kind.as_str() {
                        "input" => {
                            if !s.inputs.iter().any(|i| i.trim_end_matches('?') == v.name) {
                                errors.push(
                                    ValidationError::new("VARS_MISSING")
                                        .field(&format!("{path}.{field_name}"))
                                        .with_param("var", &v.name),
                                );
                            }
                            // 词法越界（不访问文件系统）
                            if !lexically_within(&v.name) {
                                errors.push(
                                    ValidationError::new("PATH_OUTSIDE_PROJECT")
                                        .field(&format!("{path}.{field_name}"))
                                        .with_param("var", &v.name),
                                );
                            }
                        }
                        "skill" => {
                            // skill_dir 暂未参与：skill 路径同样只做词法越界判断
                            let _ = skill_dir;
                            if !lexically_within(&v.name) {
                                errors.push(
                                    ValidationError::new("PATH_OUTSIDE_SKILL")
                                        .field(&format!("{path}.{field_name}"))
                                        .with_param("var", &v.name),
                                );
                            }
                        }
                        _ => {
                            if !is_known_var(&v.name) {
                                errors.push(
                                    ValidationError::new("UNKNOWN_VAR")
                                        .field(&format!("{path}.{field_name}"))
                                        .with_param("var", &v.name),
                                );
                            }
                        }
                    }
                }
            }
        }
    }

    // 修复阶段可达性
    for (i, s) in def.stages.iter().enumerate() {
        if s.entry_on_fail() && !referenced_as_on_fail.contains(&s.id) {
            errors.push(
                ValidationError::new("UNREACHABLE_STAGE")
                    .field(&format!("stages[{i}].entry"))
                    .with_param("id", &s.id),
            );
        }
    }

    if !has_agent {
        errors.push(ValidationError::new("NO_AGENT_STAGE"));
    }

    errors
}

/// 从 stage 列表取 id 索引。
///
/// @author chiangyang
pub fn index_map(def: &PipelineDefinition) -> HashMap<&str, usize> {
    def.stages
        .iter()
        .enumerate()
        .map(|(i, s)| (s.id.as_str(), i))
        .collect()
}

/// 未使用的辅助：判断阶段是否为 agent 且声明了 outputs（供引擎快照提交使用）。
///
/// @author chiangyang
pub fn has_outputs(stage: &Stage) -> bool {
    !stage.outputs.is_empty()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pipeline::definition::parse_definition;

    fn def(stages: &str) -> PipelineDefinition {
        parse_definition(&format!(
            "[meta]\nid = \"demo\"\nname = \"Demo\"\n\n{stages}"
        ))
        .unwrap()
    }

    #[test]
    fn valid_minimal_definition_passes() {
        let d = def(r#"
[[stages]]
id = "req"
name = "需求"
kind = "agent"
prompt = "写 {{skill:references/01-srs-template.md}} 参考 {{input:docs/x.md}}"
inputs = ["docs/x.md"]
outputs = ["docs/01-srs.md"]
"#);
        assert_eq!(validate(&d, None), Vec::new());
    }

    #[test]
    fn duplicate_id_and_no_agent() {
        let d = def(r#"
[[stages]]
id = "a"
name = "A"
kind = "command"
command = "true"
[[stages]]
id = "a"
name = "B"
kind = "command"
command = "true"
"#);
        let errs = validate(&d, None);
        let codes: Vec<&str> = errs.iter().map(|e| e.code.as_str()).collect();
        assert!(codes.contains(&"DUPLICATE_STAGE_ID"));
        assert!(codes.contains(&"NO_AGENT_STAGE"));
    }

    #[test]
    fn on_fail_target_rules() {
        let d = def(r#"
[[stages]]
id = "req"
name = "需求"
kind = "agent"
prompt = "p"
[[stages]]
id = "test"
name = "测试"
kind = "command"
command = "true"
on_fail = "later"
[[stages]]
id = "later"
name = "后置"
kind = "agent"
prompt = "p"
"#);
        let errs = validate(&d, None);
        assert!(
            errs.iter().any(|e| e.code == "INVALID_ON_FAIL_TARGET"),
            "{errs:?}"
        );

        let dangling = def(r#"
[[stages]]
id = "req"
name = "需求"
kind = "agent"
prompt = "p"
on_fail = "nope"
"#);
        assert!(validate(&dangling, None)
            .iter()
            .any(|e| e.code == "DANGLING_STAGE_REF"));
    }

    #[test]
    fn entry_on_fail_must_be_referenced_and_forward_target_ok_when_entry_on_fail() {
        // test（前）失败 → 指向更晚的 entry=on_fail 阶段 fix
        let d2 = def(r#"
[[stages]]
id = "code"
name = "编码"
kind = "agent"
prompt = "p"
[[stages]]
id = "test"
name = "测试"
kind = "command"
command = "true"
on_fail = "fix"
[[stages]]
id = "fix"
name = "修复"
kind = "agent"
entry = "on_fail"
prompt = "fix"
"#);
        assert_eq!(validate(&d2, None), Vec::new());

        // fix 没被引用 → UNREACHABLE_STAGE
        let d3 = def(r#"
[[stages]]
id = "code"
name = "编码"
kind = "agent"
prompt = "p"
[[stages]]
id = "fix"
name = "修复"
kind = "agent"
entry = "on_fail"
prompt = "fix"
"#);
        assert!(validate(&d3, None)
            .iter()
            .any(|e| e.code == "UNREACHABLE_STAGE"));
    }

    #[test]
    fn template_vars_and_boundaries_and_session_ref() {
        let d = def(r#"
[[stages]]
id = "a"
name = "A"
kind = "agent"
prompt = "{{unknown_var}} {{input:missing.md}}"
[[stages]]
id = "b"
name = "B"
kind = "agent"
prompt = "p"
session = "reuse:nope"
"#);
        let errs = validate(&d, None);
        let codes: Vec<&str> = errs.iter().map(|e| e.code.as_str()).collect();
        assert!(codes.contains(&"UNKNOWN_VAR"), "{codes:?}");
        assert!(codes.contains(&"VARS_MISSING"));
        assert!(codes.contains(&"INVALID_SESSION_REF"));

        let escape = def(r#"
[[stages]]
id = "a"
name = "A"
kind = "agent"
prompt = "{{skill:../secret}}"
"#);
        assert!(validate(&escape, None)
            .iter()
            .any(|e| e.code == "PATH_OUTSIDE_SKILL"));
    }

    #[test]
    fn missing_required_fields_by_kind() {
        let d = def(r#"
[[stages]]
id = "a"
name = "A"
kind = "command"
[[stages]]
id = "b"
name = "B"
kind = "checkpoint"
[[stages]]
id = "c"
name = "C"
kind = "agent"
prompt = "p"
per_task = { task_file = "docs/03-tasks.md" }
"#);
        let errs = validate(&d, None);
        let missing: Vec<&str> = errs
            .iter()
            .filter(|e| e.code == "MISSING_FIELD")
            .filter_map(|e| e.field_path.as_deref())
            .collect();
        assert!(missing.iter().any(|p| p.ends_with(".command")));
        assert!(missing.iter().any(|p| p.ends_with(".document")));
    }
}
