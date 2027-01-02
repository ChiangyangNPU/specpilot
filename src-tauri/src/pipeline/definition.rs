//! 流水线定义（TOML → PipelineDefinition）。
//! 门禁配置 `[stages.gates]` 支持 `preset`（gate1/gate2/gate3/gate_final/constitution/tasks/tasks_check/test_report）
//! 与声明式规则字段（required_headings / non_empty_columns / coverage / report 等，见 `gate::spec::GateSpec`）；
//! 自定义阶段与修复回边、检查点、逐任务验证按设计建模。
//!
//! @author chiangyang

use serde::{Deserialize, Serialize};

use crate::gate::spec::{
    ColumnRule, CoverageSpec, HeadingRule, MentionRule, ReportSpec, SectionRule,
};

/// 定义解析 / 校验产生的单条错误（序列化为 camelCase 供前端展示）。
///
/// @author chiangyang
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ValidationError {
    /// 错误码，如 `PIPELINE_INVALID` / `MISSING_FIELD` / `DANGLING_STAGE_REF`。
    pub code: String,
    /// TOML 源码行号（1 基），仅语法错误时有值。
    pub line: Option<usize>,
    /// TOML 源码列号（1 基），仅语法错误时有值。
    pub col: Option<usize>,
    /// 出错字段路径，如 `stages[0].prompt`。
    pub field_path: Option<String>,
    /// 附加参数（如 `var` / `target` / `message`），供前端渲染错误详情。
    pub params: serde_json::Value,
}

impl ValidationError {
    /// 以错误码构造，其余字段为空。
    ///
    /// @author chiangyang
    pub fn new(code: &str) -> Self {
        Self {
            code: code.to_string(),
            line: None,
            col: None,
            field_path: None,
            params: serde_json::json!({}),
        }
    }
    /// 链式设置出错字段路径。
    ///
    /// @author chiangyang
    pub fn field(mut self, path: &str) -> Self {
        self.field_path = Some(path.to_string());
        self
    }
    /// 链式追加一个字符串参数；`params` 非对象时先重置为空对象。
    ///
    /// @author chiangyang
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

/// 流水线元信息（TOML `[meta]`）。
///
/// @author chiangyang
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct Meta {
    /// 流水线 id（仅小写字母 / 数字 / `-` / `_`）。
    pub id: String,
    pub name: String,
    /// 版本号，缺省 `0.1.0`。
    #[serde(default = "default_version")]
    pub version: String,
    /// 修复轮次的默认上限：`on_fail` 未指定 `max_rounds` 时回退到此值，缺省 2。
    #[serde(default = "default_max_fix")]
    pub max_fix_rounds: u32,
    /// 是否启用，缺省 `true`。
    #[serde(default = "default_true")]
    pub enabled: bool,
}

/// `meta.version` 的缺省值。
///
/// @author chiangyang
fn default_version() -> String {
    "0.1.0".to_string()
}
/// 修复轮次类字段的缺省值 2。
///
/// @author chiangyang
fn default_max_fix() -> u32 {
    2
}
/// 布尔字段的缺省值 `true`。
///
/// @author chiangyang
fn default_true() -> bool {
    true
}

/// 失败回边：阶段失败后跳到 `target` 修复，轮次耗尽按 `on_exhausted` 处置。
///
/// @author chiangyang
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OnFail {
    /// 修复目标阶段 id。
    pub target: String,
    /// 修复轮次上限；`None` 表示取 `meta.max_fix_rounds`。
    #[serde(default)]
    pub max_rounds: Option<u32>,
    /// `pause`（默认）或 `trip`
    #[serde(default = "default_exhaust")]
    pub on_exhausted: String,
}

/// `on_exhausted` 的缺省值 `pause`。
///
/// @author chiangyang
fn default_exhaust() -> String {
    "pause".to_string()
}

/// TOML 允许 `on_fail = "target"` 简写或完整表。
///
/// @author chiangyang
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum OnFailSpec {
    /// 仅给目标阶段 id，轮次与耗尽策略取默认。
    Target(String),
    /// 完整表 `{ target, max_rounds, on_exhausted }`。
    Full(OnFail),
}

impl OnFailSpec {
    /// 归一化为 `OnFail`：简写取默认轮次与 `pause`，完整表缺省的 `max_rounds` 回退到 `default_max_rounds`。
    ///
    /// @author chiangyang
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

/// 阶段门禁配置（TOML `[stages.gates]`）：`kind = "gate"` 阶段用它覆盖 `gate` preset 的规则；
/// agent / command 阶段通过后按它评估后置门禁。预设 `preset` 之上可叠加声明式规则字段
/// （与 `gate::spec::GateSpec` 对应，路径统一带 `docs/` 前缀书写，actor 评估时去掉前缀）。
///
/// @author chiangyang
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct GateConfig {
    /// 声明的门禁 preset 名（agent / command 阶段的后置门禁；`kind = "gate"` 阶段以 `gate` 字段为准）。
    /// 可选值见 `gate::evaluate::spec_for_preset`。
    #[serde(default)]
    pub preset: Option<String>,
    /// 覆盖门禁的必需文件列表（带 `docs/` 前缀书写，actor 评估时去掉前缀）。
    #[serde(default)]
    pub required_files: Option<Vec<String>>,
    /// 必需章节规则组（G1-2 等）。
    #[serde(default)]
    pub required_headings: Option<Vec<HeadingRule>>,
    /// 表格列非空规则组（G1-3 / G1-4）。
    #[serde(default)]
    pub non_empty_columns: Option<Vec<ColumnRule>>,
    /// 必需子节非空规则组（G1-5）。
    #[serde(default)]
    pub non_empty_sections: Option<Vec<SectionRule>>,
    /// 章节存在 + 需求落点规则组（G2-2 / G2-3）。
    #[serde(default)]
    pub mentions: Option<Vec<MentionRule>>,
    /// 覆盖矩阵规则（G3-4～G3-9）。
    #[serde(default)]
    pub coverage: Option<CoverageSpec>,
    /// 测试报告规则（GF-4～GF-9）。
    #[serde(default)]
    pub report: Option<ReportSpec>,
    /// 检查未勾选任务（`☐`）的文档。
    #[serde(default)]
    pub unchecked_tasks_file: Option<String>,
    /// 检查未勾选自检项（`- [ ]`）的文档列表。
    #[serde(default)]
    pub self_check_files: Option<Vec<String>>,
}

/// 逐任务机械验证配置（仅 agent 阶段允许）：Agent 报 `TASK_DONE` 后运行项目命令验证该任务。
///
/// @author chiangyang
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PerTask {
    /// 任务清单文件路径（如 `docs/03-tasks.md`）。
    pub task_file: String,
    /// 每个任务完成后运行的项目命令键（`build` / `lint` / `test`）；为空时默认三者都跑。
    #[serde(default)]
    pub commands: Vec<String>,
    /// 单任务验证失败后的修复轮次上限，缺省 2。
    #[serde(default = "default_max_fix")]
    pub max_fix_rounds: u32,
}

/// 检查点摘要来源：从文档某节抽取 Markdown 作为摘要展示。
///
/// @author chiangyang
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SummarySource {
    pub title: String,
    /// 来源表达式：`doc:<path>#<关键字>` 或 `doc:<path>@<标题级别>:<关键字>`。
    pub from: String,
}

/// 检查点的打回动作：跳回 `target` 阶段重做。
///
/// @author chiangyang
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RejectTarget {
    /// 动作 id，作为 `RunCommand::Checkpoint` 的 `action_id`。
    pub id: String,
    pub label: String,
    /// 打回到的目标阶段 id。
    pub target: String,
    /// 打回时是否清空全部修复轮次计数。
    #[serde(default)]
    pub reset_rounds: bool,
    /// 是否必须填写说明文字才能打回。
    #[serde(default)]
    pub requires_text: bool,
}

/// 流水线中的一个阶段（TOML `[[stages]]`）；字段按 `kind` 取用，顺序即线性执行顺序。
///
/// @author chiangyang
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Stage {
    pub id: String,
    pub name: String,
    /// agent | command | gate | checkpoint | review
    pub kind: String,
    /// 前端分组键；缺省用阶段 id。
    #[serde(default)]
    pub ui_group: Option<String>,
    /// normal（默认）| on_fail
    #[serde(default)]
    pub entry: Option<String>,
    /// 输入文件（相对项目根）；`?` 结尾表示可选，缺失不报错。
    #[serde(default)]
    pub inputs: Vec<String>,
    /// 声明产出（相对项目根）：`context_dir` 隔离结束后拷回项目，也用于无状态块时的兜底判定。
    #[serde(default)]
    pub outputs: Vec<String>,
    /// 失败回边配置（简写字串或完整表）。
    #[serde(default)]
    pub on_fail: Option<OnFailSpec>,
    /// 未配置 `on_fail` 时，失败是否继续推进下一阶段。
    #[serde(default)]
    pub continue_on_fail: bool,
    /// 进入条件；v1 仅支持 `git_repo`，不满足则跳过。
    #[serde(default)]
    pub when: Vec<String>,
    /// 命令阶段超时秒数，缺省 600。
    #[serde(default)]
    pub timeout_secs: Option<u64>,
    /// 门禁阶段附加配置（必需文件覆盖等）。
    #[serde(default)]
    pub gates: Option<GateConfig>,
    /// 逐任务验证配置；仅 agent 阶段允许。
    #[serde(default)]
    pub per_task: Option<PerTask>,

    // agent / review
    /// 提示词模板（支持 `{{...}}` 变量替换）。
    #[serde(default)]
    pub prompt: Option<String>,
    /// 会话策略：`new`（缺省）或 `reuse:<阶段 id>` 复用更早 agent 阶段的会话。
    #[serde(default)]
    pub session: Option<String>,
    /// 隔离方式：`project`（缺省）或 `context_dir`（输入拷入隔离目录后执行）。
    #[serde(default)]
    pub isolation: Option<String>,
    /// 允许的澄清轮次上限；缺省 0，此时 NEED_INPUT 按失败处理。
    #[serde(default)]
    pub max_clarifications: Option<u32>,

    // command
    /// 命令模板；渲染后为空则按 `COMMAND_NOT_CONFIGURED` 跳过。
    #[serde(default)]
    pub command: Option<String>,
    /// 命令执行目录：`project`（原始项目根）或 `worktree`（运行根，worktree 运行的 worktree 目录）；
    /// 缺省为运行根（worktree 运行即 worktree，否则项目根）。
    #[serde(default)]
    pub cwd: Option<String>,

    // checkpoint
    /// 检查点展示的文档路径（相对项目根）。
    #[serde(default)]
    pub document: Option<String>,
    /// 检查点摘要来源列表。
    #[serde(default)]
    pub summary: Vec<SummarySource>,
    /// 检查点打回动作列表。
    #[serde(default)]
    pub reject_targets: Vec<RejectTarget>,
    /// 是否提供接受 BLOCKED 的动作（读取测试报告的 BLOCKED 表）。
    #[serde(default)]
    pub accept_blocked: bool,

    // gate stage
    /// 门禁 preset 名（如 `gate1` / `gate2` / `gate3` / `gate_final` / `constitution` / `tasks` / `tasks_check` / `test_report`，
    /// 见 `gate::evaluate::spec_for_preset`）。缺省 `gate1`。
    #[serde(default)]
    pub gate: Option<String>,

    // review
    /// review 阶段：仍有未处理发现时回传的目标阶段 id。
    #[serde(default)]
    pub target: Option<String>,
    /// review 阶段回传轮次上限，缺省 2。
    #[serde(default)]
    pub max_rounds: Option<u32>,
}

impl Stage {
    /// 是否为只能经 `on_fail` 进入的修复阶段（`entry = "on_fail"`）。
    ///
    /// @author chiangyang
    pub fn entry_on_fail(&self) -> bool {
        self.entry.as_deref() == Some("on_fail")
    }
    /// 隔离方式，缺省 `project`。
    ///
    /// @author chiangyang
    pub fn isolation(&self) -> &str {
        self.isolation.as_deref().unwrap_or("project")
    }
    /// 澄清轮次上限，缺省 0。
    ///
    /// @author chiangyang
    pub fn max_clarifications(&self) -> u32 {
        self.max_clarifications.unwrap_or(0)
    }
}

/// 一条流水线的完整定义：`meta` + 有序 `stages`。
///
/// @author chiangyang
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PipelineDefinition {
    pub meta: Meta,
    #[serde(default)]
    pub stages: Vec<Stage>,
}

/// 解析 TOML 定义；语法错误转为 `PIPELINE_INVALID`（带行列）。
///
/// @author chiangyang
pub fn parse_definition(toml_str: &str) -> Result<PipelineDefinition, Vec<ValidationError>> {
    match toml::from_str::<PipelineDefinition>(toml_str) {
        Ok(def) => Ok(def),
        Err(e) => {
            let mut ve = ValidationError::new("PIPELINE_INVALID");
            if let Some(span) = e.span() {
                // 字节偏移换算为 1 基行列：行号 = 偏移前的行数，列号 = 当前行内字符数 + 1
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
