//! 流水线定义（TOML → PipelineDefinition）。
//! 简化约定（记录在 05-dev-doc 差异表）：门的声明式规格以 `preset`（gate1/gate2/gate3/gate_final/constitution/tasks_check）
//! 为主；自定义阶段与修复回边、检查点、逐任务验证按设计建模。

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ValidationError {
    pub code: String,
    pub line: Option<usize>,
    pub col: Option<usize>,
    pub field_path: Option<String>,
    pub params: serde_json::Value,
}

impl ValidationError {
    pub fn new(code: &str) -> Self {
        Self {
            code: code.to_string(),
            line: None,
            col: None,
            field_path: None,
            params: serde_json::json!({}),
        }
    }
    pub fn field(mut self, path: &str) -> Self {
        self.field_path = Some(path.to_string());
        self
    }
    pub fn with_param(mut self, key: &str, val: &str) -> Self {
        if !self.params.is_object() {
            self.params = serde_json::json!({});
        }
        if let Some(obj) = self.params.as_object_mut() {
            obj.insert(key.to_string(), serde_json::Value::String(val.to_string()));
        }
        self
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct Meta {
    pub id: String,
    pub name: String,
    #[serde(default = "default_version")]
    pub version: String,
    #[serde(default = "default_max_fix")]
    pub max_fix_rounds: u32,
    #[serde(default = "default_true")]
    pub enabled: bool,
}

fn default_version() -> String {
    "0.1.0".to_string()
}
fn default_max_fix() -> u32 {
    2
}
fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OnFail {
    pub target: String,
    #[serde(default)]
    pub max_rounds: Option<u32>,
    /// `pause`（默认）或 `trip`
    #[serde(default = "default_exhaust")]
    pub on_exhausted: String,
}

fn default_exhaust() -> String {
    "pause".to_string()
}

/// TOML 允许 `on_fail = "target"` 简写或完整表。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum OnFailSpec {
    Target(String),
    Full(OnFail),
}

impl OnFailSpec {
    pub fn resolve(&self, default_max_rounds: u32) -> OnFail {
        match self {
            OnFailSpec::Target(t) => OnFail {
                target: t.clone(),
                max_rounds: Some(default_max_rounds),
                on_exhausted: default_exhaust(),
            },
            OnFailSpec::Full(f) => OnFail {
                target: f.target.clone(),
                max_rounds: Some(f.max_rounds.unwrap_or(default_max_rounds)),
                on_exhausted: f.on_exhausted.clone(),
            },
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct GateConfig {
    #[serde(default)]
    pub preset: Option<String>,
    #[serde(default)]
    pub required_files: Option<Vec<String>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PerTask {
    pub task_file: String,
    #[serde(default)]
    pub commands: Vec<String>,
    #[serde(default = "default_max_fix")]
    pub max_fix_rounds: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SummarySource {
    pub title: String,
    pub from: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RejectTarget {
    pub id: String,
    pub label: String,
    pub target: String,
    #[serde(default)]
    pub reset_rounds: bool,
    #[serde(default)]
    pub requires_text: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Stage {
    pub id: String,
    pub name: String,
    /// agent | command | gate | checkpoint | review
    pub kind: String,
    #[serde(default)]
    pub ui_group: Option<String>,
    /// normal（默认）| on_fail
    #[serde(default)]
    pub entry: Option<String>,
    #[serde(default)]
    pub inputs: Vec<String>,
    #[serde(default)]
    pub outputs: Vec<String>,
    #[serde(default)]
    pub on_fail: Option<OnFailSpec>,
    #[serde(default)]
    pub continue_on_fail: bool,
    #[serde(default)]
    pub when: Vec<String>,
    #[serde(default)]
    pub timeout_secs: Option<u64>,
    #[serde(default)]
    pub gates: Option<GateConfig>,
    #[serde(default)]
    pub per_task: Option<PerTask>,

    // agent / review
    #[serde(default)]
    pub prompt: Option<String>,
    #[serde(default)]
    pub session: Option<String>,
    #[serde(default)]
    pub isolation: Option<String>,
    #[serde(default)]
    pub max_clarifications: Option<u32>,

    // command
    #[serde(default)]
    pub command: Option<String>,
    #[serde(default)]
    pub cwd: Option<String>,

    // checkpoint
    #[serde(default)]
    pub document: Option<String>,
    #[serde(default)]
    pub summary: Vec<SummarySource>,
    #[serde(default)]
    pub reject_targets: Vec<RejectTarget>,
    #[serde(default)]
    pub accept_blocked: bool,

    // gate stage
    #[serde(default)]
    pub gate: Option<String>,

    // review
    #[serde(default)]
    pub target: Option<String>,
    #[serde(default)]
    pub max_rounds: Option<u32>,
}

impl Stage {
    pub fn entry_on_fail(&self) -> bool {
        self.entry.as_deref() == Some("on_fail")
    }
    pub fn isolation(&self) -> &str {
        self.isolation.as_deref().unwrap_or("project")
    }
    pub fn max_clarifications(&self) -> u32 {
        self.max_clarifications.unwrap_or(0)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PipelineDefinition {
    pub meta: Meta,
    #[serde(default)]
    pub stages: Vec<Stage>,
}

/// 解析 TOML 定义；语法错误转为 `PIPELINE_INVALID`（带行列）。
pub fn parse_definition(toml_str: &str) -> Result<PipelineDefinition, Vec<ValidationError>> {
    match toml::from_str::<PipelineDefinition>(toml_str) {
        Ok(def) => Ok(def),
        Err(e) => {
            let mut ve = ValidationError::new("PIPELINE_INVALID");
            if let Some(span) = e.span() {
                let prefix = &toml_str[..span.start.min(toml_str.len())];
                let line = prefix.lines().count().max(1);
                let col = prefix
                    .rsplit('\n')
                    .next()
                    .map(|l| l.chars().count() + 1)
                    .unwrap_or(1);
                ve.line = Some(line);
                ve.col = Some(col);
            }
            ve.params = serde_json::json!({"message": e.message()});
            Err(vec![ve])
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_minimal_definition_with_on_fail_shorthand_and_table() {
        let toml = r#"
[meta]
id = "demo"
name = "Demo"
version = "0.1.0"
max_fix_rounds = 2

[[stages]]
id = "req"
name = "需求"
kind = "agent"
prompt = "do it"
outputs = ["docs/01-srs.md"]
on_fail = "req"

[[stages]]
id = "test"
name = "测试"
kind = "command"
command = "cargo test"
on_fail = { target = "req", max_rounds = 3, on_exhausted = "trip" }
"#;
        let def = parse_definition(toml).unwrap();
        assert_eq!(def.meta.id, "demo");
        assert_eq!(def.stages.len(), 2);
        let f1 = def.stages[0]
            .on_fail
            .as_ref()
            .unwrap()
            .resolve(def.meta.max_fix_rounds);
        assert_eq!(f1.target, "req");
        assert_eq!(f1.max_rounds, Some(2));
        assert_eq!(f1.on_exhausted, "pause");
        let f2 = def.stages[1]
            .on_fail
            .as_ref()
            .unwrap()
            .resolve(def.meta.max_fix_rounds);
        assert_eq!(f2.max_rounds, Some(3));
        assert_eq!(f2.on_exhausted, "trip");
    }

    #[test]
    fn invalid_toml_reports_line_and_col() {
        let errs = parse_definition("[meta]\nid = \n").unwrap_err();
        assert_eq!(errs[0].code, "PIPELINE_INVALID");
        assert!(errs[0].line.is_some());
    }

    #[test]
    fn parses_checkpoint_and_review_fields() {
        let toml = r#"
[meta]
id = "d"
name = "D"
[[stages]]
id = "cp1"
name = "确认"
kind = "checkpoint"
document = "docs/01-srs.md"
[[stages.summary]]
title = "假设"
from = "doc:docs/01-srs.md@3:已按默认值处理的假设"
[[stages.reject_targets]]
id = "revise"
label = "要求修改"
target = "req"
requires_text = true
[[stages]]
id = "rev"
name = "评审"
kind = "review"
prompt = "review"
target = "design"
max_rounds = 2
"#;
        let def = parse_definition(toml).unwrap();
        assert_eq!(def.stages[0].summary[0].title, "假设");
        assert_eq!(def.stages[0].reject_targets[0].target, "req");
        assert_eq!(def.stages[1].target.as_deref(), Some("design"));
    }
}
