//! 内置 SpecPilot 流水线定义（include_str! 嵌入，只读）。
//!
//! @author chiangyang

use crate::pipeline::definition::{parse_definition, PipelineDefinition, ValidationError};

/// 编译期嵌入的内置 SpecPilot 流水线 TOML 原文（`src-tauri/pipelines/specpilot.toml`）。
///
/// @author chiangyang
pub const SPECPILOT_TOML: &str = include_str!("../../pipelines/specpilot.toml");

/// 解析内置定义（应恒成功；失败意味着仓库内 TOML 损坏）。
///
/// @author chiangyang
pub fn builtin_specpilot() -> Result<PipelineDefinition, Vec<ValidationError>> {
    parse_definition(SPECPILOT_TOML)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pipeline::validate::validate;

    #[test]
    fn builtin_definition_parses_and_validates() {
        let def = builtin_specpilot().expect("builtin toml must parse");
        assert_eq!(def.meta.id, "specpilot");
        assert_eq!(def.stages.len(), 19, "内置定义应为 19 个阶段");
        let errs = validate(&def, None);
        assert!(errs.is_empty(), "builtin validation errors: {errs:?}");
        // 关键结构断言
        let fix = def.stages.iter().find(|s| s.id == "fix").unwrap();
        assert!(fix.entry_on_fail());
        let test = def.stages.iter().find(|s| s.id == "test").unwrap();
        let of = test
            .on_fail
            .as_ref()
            .unwrap()
            .resolve(def.meta.max_fix_rounds);
        assert_eq!(of.target, "fix");
        assert_eq!(of.max_rounds, Some(5));
        assert_eq!(of.on_exhausted, "trip");
        let code = def.stages.iter().find(|s| s.id == "code").unwrap();
        assert!(code.per_task.is_some());
    }
}
