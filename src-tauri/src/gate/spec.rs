//! 声明式门禁规格与问题模型：Problem 只带「码 + 结构化参数」，UI 文案在前端 i18n。

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Problem {
    pub code: String,
    pub params: serde_json::Value,
    pub file: String,
    pub line: Option<u32>,
}

impl Problem {
    pub fn new(code: &str, params: serde_json::Value, file: impl Into<String>) -> Self {
        Self {
            code: code.to_string(),
            params,
            file: file.into(),
            line: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkipReason {
    pub code: String,
    pub params: serde_json::Value,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GateReport {
    pub passed: bool,
    pub problems: Vec<Problem>,
    pub skipped: Option<SkipReason>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeadingRule {
    pub file: String,
    pub keywords: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ColumnRule {
    pub file: String,
    pub id_pattern: String,
    pub min_cols: usize,
    pub label: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SectionRule {
    pub file: String,
    pub level: u8,
    pub keyword: String,
}

/// 章节存在 + 可选「SRS 每个需求编号出现在该节表格首列」（G2-2 / G2-3）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MentionRule {
    pub file: String,
    pub keyword: String,
    pub srs_ids_from_first_column: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CoverageSpec {
    pub matrix_file: String,
    pub check_missing_rows: bool,
    pub check_ac: bool,
    pub check_interfaces: Option<InterfaceRule>,
    pub check_assertion_column: bool,
    pub task_map_file: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InterfaceRule {
    pub design_file: String,
    pub design_heading: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReportSpec {
    pub file: String,
    pub require_conclusion: bool,
    pub require_no_failures: bool,
    pub require_blocked_handled: bool,
    pub readme_if_from_scratch: bool,
    pub require_not_tripped: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GateSpec {
    pub id: String,
    pub required_files: Vec<String>,
    pub required_headings: Vec<HeadingRule>,
    pub non_empty_columns: Vec<ColumnRule>,
    pub non_empty_sections: Vec<SectionRule>,
    pub mentions: Vec<MentionRule>,
    pub coverage: Option<CoverageSpec>,
    pub report: Option<ReportSpec>,
    pub unchecked_tasks_file: Option<String>,
    pub self_check_files: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct GateContext {
    pub root: PathBuf,
    pub docs: PathBuf,
    pub tripped: bool,
    pub require_assumptions: bool,
}

impl GateContext {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        let root = root.into();
        let docs = root.join("docs");
        Self {
            root,
            docs,
            tripped: false,
            require_assumptions: false,
        }
    }
}
