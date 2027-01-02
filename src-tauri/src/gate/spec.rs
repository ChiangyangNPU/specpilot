//! 声明式门禁规格与问题模型：Problem 只带「码 + 结构化参数」，UI 文案在前端 i18n。
//!
//! @author chiangyang

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

/// 门禁问题：只带问题码与结构化参数，文案由前端 i18n 按 `code` 查表渲染。
///
/// @author chiangyang
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Problem {
    /// 问题码（如 `MISSING_FILE` / `COVERAGE_ROW_MISSING`），对应 02-design 4.5.3 的规则编号。
    pub code: String,
    /// 结构化参数（如 `{"id": "FR-1"}`），供前端填充文案占位。
    pub params: serde_json::Value,
    /// 问题所在文档，相对 `docs` 目录的文件名。
    pub file: String,
    /// 行号；评估器不做行级定位，恒为 `None`。
    pub line: Option<u32>,
}

impl Problem {
    /// 以问题码、结构化参数与所在文档构造问题；行号置 `None`。
    ///
    /// @author chiangyang
    pub fn new(code: &str, params: serde_json::Value, file: impl Into<String>) -> Self {
        Self {
            code: code.to_string(),
            params,
            file: file.into(),
            line: None,
        }
    }
}

/// 门禁跳过原因：跳过原因码加结构化参数。
///
/// @author chiangyang
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkipReason {
    /// 跳过原因码。
    pub code: String,
    /// 结构化参数。
    pub params: serde_json::Value,
}

/// 门禁评估报告：无问题即通过。
///
/// @author chiangyang
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GateReport {
    /// 问题列表为空时为 `true`。
    pub passed: bool,
    /// 全部问题，按评估顺序排列。
    pub problems: Vec<Problem>,
    /// 门禁被跳过时的原因；实际执行评估则为 `None`。
    pub skipped: Option<SkipReason>,
}

/// 必需章节规则（G1-2）：`file` 中每个关键词都须出现在某个 `##` 及以上的标题行里。
///
/// @author chiangyang
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct HeadingRule {
    /// 相对 `docs` 目录的文件名。
    pub file: String,
    /// 标题关键词列表，逐一检查。
    pub keywords: Vec<String>,
}

/// 表格列非空规则（G1-3 / G1-4）：首列匹配 `id_pattern` 的行须至少 `min_cols` 列且末列非空。
///
/// @author chiangyang
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct ColumnRule {
    /// 相对 `docs` 目录的文件名。
    pub file: String,
    /// 首列 ID 的正则（如 `^FR-\d+$`）。
    pub id_pattern: String,
    /// 该行至少应有的列数，不足视为末列缺失。
    pub min_cols: usize,
    /// 末列语义标签（如「验收标准」），写入问题参数供前端展示。
    pub label: String,
}

/// 必需子节非空规则（G1-5）：`file` 中 `level` 级、含 `keyword` 的子节须有数据行。
///
/// @author chiangyang
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct SectionRule {
    /// 相对 `docs` 目录的文件名。
    pub file: String,
    /// 锚定的标题级别，如三级子节 `###`。
    pub level: u8,
    /// 子节标题关键词。
    pub keyword: String,
}

/// 章节存在 + 可选「SRS 每个需求编号出现在该节表格首列」（G2-2 / G2-3）。
///
/// @author chiangyang
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct MentionRule {
    /// 相对 `docs` 目录的文件名。
    pub file: String,
    /// 章节标题关键词。
    pub keyword: String,
    /// 为 `true` 时把 SRS 全部需求编号与该节表格首列逐一比对。
    pub srs_ids_from_first_column: bool,
}

/// 覆盖矩阵规则（G3-*）：各检查项由开关独立启用。
///
/// @author chiangyang
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct CoverageSpec {
    /// 用例清单与覆盖矩阵所在文档。
    pub matrix_file: String,
    /// G3-5：SRS 每个需求在矩阵中须有整行，且对应用例列非空。
    pub check_missing_rows: bool,
    /// G3-6：SRS 中每个验收标准编号（`AC-x.y`）在矩阵中须有行。
    pub check_ac: bool,
    /// G3-7：接口覆盖检查参数；为 `None` 时不检查。
    pub check_interfaces: Option<InterfaceRule>,
    /// G3-8：用例清单每行末列（失效检测点）须非空。
    pub check_assertion_column: bool,
    /// G3-9：「任务与需求对照」表所在文档；为 `None` 时不检查。
    pub task_map_file: Option<String>,
}

/// 接口覆盖检查参数（G3-7）：设计文档接口表中的每个接口名都须在用例清单中出现。
///
/// @author chiangyang
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct InterfaceRule {
    /// 接口定义所在的设计文档。
    pub design_file: String,
    /// 接口定义章节的标题关键词。
    pub design_heading: String,
}

/// 06 测试报告规则（GF-*）。
///
/// @author chiangyang
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct ReportSpec {
    /// 测试报告文档，相对 `docs` 目录。
    pub file: String,
    /// GF-4 / GF-5：须有结论行，且不得含否定标记、须含肯定短语。
    pub require_conclusion: bool,
    /// GF-6：肯定结论不得与结果表的失败行或概要数字矛盾。
    pub require_no_failures: bool,
    /// GF-7：BLOCKED 用例须全部有处置。
    pub require_blocked_handled: bool,
    /// GF-9：开发文档标明「从零新建」时，项目根须存在 `README.md`。
    pub readme_if_from_scratch: bool,
    /// GF-8：流水线未熔断。
    pub require_not_tripped: bool,
}

/// 一道门禁的声明式规格：启用哪些规则组，空字段表示不检查。
///
/// @author chiangyang
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GateSpec {
    /// 门禁 id，与流水线定义中的 gate preset 名一致。
    pub id: String,
    /// 必须存在的文档，相对 `docs` 目录。
    pub required_files: Vec<String>,
    /// 必需章节规则组。
    pub required_headings: Vec<HeadingRule>,
    /// 表格列非空规则组。
    pub non_empty_columns: Vec<ColumnRule>,
    /// 必需子节非空规则组；仅当上下文 `require_assumptions` 为真时生效。
    pub non_empty_sections: Vec<SectionRule>,
    /// 章节存在 + 需求落点规则组。
    pub mentions: Vec<MentionRule>,
    /// 覆盖矩阵规则；为 `None` 时不检查。
    pub coverage: Option<CoverageSpec>,
    /// 测试报告规则；为 `None` 时不检查。
    pub report: Option<ReportSpec>,
    /// 检查未勾选任务（`☐`）的文档；为 `None` 时不检查。
    pub unchecked_tasks_file: Option<String>,
    /// 检查未勾选自检项（`- [ ]`）的文档列表。
    pub self_check_files: Vec<String>,
}

/// 评估上下文：被评估项目的位置与运行时开关。
///
/// @author chiangyang
#[derive(Debug, Clone)]
pub struct GateContext {
    /// 项目根目录（GF-9 在此检查 `README.md`）。
    pub root: PathBuf,
    /// 文档目录 `<root>/docs`，规格中的文件名均相对此目录。
    pub docs: PathBuf,
    /// 流水线已熔断（GF-8）。
    pub tripped: bool,
    /// 澄清轮次耗尽、按默认假设继续：启用 G1-5 的子节非空检查。
    pub require_assumptions: bool,
}

impl GateContext {
    /// 以项目根目录构造上下文：`docs` 固定为 `<root>/docs`，两个开关默认关闭。
    ///
    /// @author chiangyang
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
