//! 模板渲染：只做字符串替换，不执行任何表达式。
//! 变量：{{skill:<rel>}}、{{input:<rel>}}、{{project.name}}、{{project.commands.build|lint|test}}、
//! {{requirement}}、{{run.id}}、{{run.id.short}}、{{run.date}}、{{run.summary}}、{{run.case_ids}}。
//!
//! @author chiangyang

use std::path::Path;
use std::sync::OnceLock;

use regex::Regex;

use crate::error::{AppError, AppResult, ErrorCode};
use crate::platform::paths::resolve_under;

/// 项目配置的 build / lint / test 命令（来自项目设置，未配置为 `None`）。
///
/// @author chiangyang
#[derive(Debug, Clone, Default)]
pub struct ProjectCommands {
    pub build: Option<String>,
    pub lint: Option<String>,
    pub test: Option<String>,
}

impl ProjectCommands {
    /// 按 `build` / `lint` / `test` 键取命令；未配置或未知键返回空串。
    ///
    /// @author chiangyang
    pub fn get(&self, key: &str) -> &str {
        match key {
            "build" => self.build.as_deref().unwrap_or(""),
            "lint" => self.lint.as_deref().unwrap_or(""),
            "test" => self.test.as_deref().unwrap_or(""),
            _ => "",
        }
    }
}

/// 渲染上下文：文件引用的根目录与各简单变量的取值（全部借用，不拥有数据）。
///
/// @author chiangyang
#[derive(Debug, Clone)]
pub struct TemplateContext<'a> {
    /// skill 目录：`{{skill:<rel>}}` 的根。
    pub skill_dir: &'a Path,
    /// 项目根：`{{input:<rel>}}` 的根。
    pub project_root: &'a Path,
    pub project_name: &'a str,
    /// 项目命令，供 `{{project.commands.build|lint|test}}` 使用。
    pub commands: &'a ProjectCommands,
    pub requirement: &'a str,
    pub run_id: &'a str,
    /// `{{run.date}}` 的值，格式 `YYYY-MM-DD`。
    pub run_date: &'a str,
    pub run_summary: &'a str,
    /// `{{run.case_ids}}` 的值，逗号分隔的用例 ID。
    pub case_ids: &'a str,
}

/// 模板中一个 `{{...}}` 变量的引用（已按前缀分类）。
///
/// @author chiangyang
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VarRef {
    pub kind: String, // "skill" | "input" | "var"
    pub name: String, // 相对路径或变量名
    /// 花括号内的原文（已 trim，含 `skill:` / `input:` 前缀）。
    pub raw: String,
}

/// 惰性编译并缓存变量匹配正则：`{{ 变量 }}`，花括号内侧允许空白；变量名以字母或 `_` 开头，
/// 后续可含数字及 `_ . : / -`，捕获组即变量名。
///
/// @author chiangyang
fn var_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"\{\{\s*([A-Za-z_][A-Za-z0-9_.:/\-]*)\s*\}\}").unwrap())
}

/// 按出现顺序提取模板中的全部变量引用（不去重）；带 `skill:` / `input:` 前缀归为文件引用，其余为普通变量。
///
/// @author chiangyang
pub fn extract_vars(template: &str) -> Vec<VarRef> {
    var_regex()
        .captures_iter(template)
        .map(|c| {
            let raw = c[1].trim().to_string();
            if let Some(rest) = raw.strip_prefix("skill:") {
                VarRef {
                    kind: "skill".into(),
                    name: rest.trim().to_string(),
                    raw,
                }
            } else if let Some(rest) = raw.strip_prefix("input:") {
                VarRef {
                    kind: "input".into(),
                    name: rest.trim().to_string(),
                    raw,
                }
            } else {
                VarRef {
                    kind: "var".into(),
                    name: raw.clone(),
                    raw,
                }
            }
        })
        .collect()
}

/// 已知的简单变量集合（可带前缀 project./run.）。
///
/// @author chiangyang
pub fn is_known_var(name: &str) -> bool {
    matches!(
        name,
        "requirement"
            | "project.name"
            | "project.commands.build"
            | "project.commands.lint"
            | "project.commands.test"
            | "run.id"
            | "run.id.short"
            | "run.date"
            | "run.summary"
            | "run.case_ids"
    )
}

/// 读取文件全文；IO 错误转为带路径的 `IoError`。路径是否越界由调用方经 `resolve_under` 保证。
///
/// @author chiangyang
fn read_bounded(path: &Path) -> AppResult<String> {
    std::fs::read_to_string(path).map_err(|e| {
        AppError::new(
            ErrorCode::IoError,
            format!("cannot read {}: {e}", path.display()),
        )
    })
}

/// 取 run id 末尾 8 个字符作为短 id（`{{run.id.short}}`）。
///
/// @author chiangyang
fn short_id(run_id: &str) -> String {
    // 反转 → 取前 8 个 → 再反转：按字符取尾部，既不切坏 UTF-8，长度不足 8 时也不会下溢
    run_id
        .chars()
        .rev()
        .take(8)
        .collect::<String>()
        .chars()
        .rev()
        .collect()
}

/// 渲染模板；越界路径被拒绝（`PATH_OUTSIDE_PROJECT` / `PATH_OUTSIDE_SKILL`）。
///
/// @author chiangyang
pub fn render(template: &str, ctx: &TemplateContext) -> AppResult<String> {
    // 逐段拼接：`last` 记录已写出的位置，匹配之间的原文原样复制，匹配处写入替换文本
    let mut out = String::with_capacity(template.len());
    let mut last = 0;
    for caps in var_regex().captures_iter(template) {
        let m = caps.get(0).unwrap();
        out.push_str(&template[last..m.start()]);
        let raw = caps[1].trim();
        let replacement = if let Some(rel) = raw.strip_prefix("skill:") {
            let path = resolve_under(ctx.skill_dir, rel.trim(), ErrorCode::PathOutsideSkill)?;
            read_bounded(&path)?
        } else if let Some(rel) = raw.strip_prefix("input:") {
            let path = resolve_under(ctx.project_root, rel.trim(), ErrorCode::PathOutsideProject)?;
            read_bounded(&path)?
        } else {
            // 普通变量：未知名字直接报错而非留空，避免把拼写错误带进提示词
            match raw {
                "requirement" => ctx.requirement.to_string(),
                "project.name" => ctx.project_name.to_string(),
                "project.commands.build" => ctx.commands.get("build").to_string(),
                "project.commands.lint" => ctx.commands.get("lint").to_string(),
                "project.commands.test" => ctx.commands.get("test").to_string(),
                "run.id" => ctx.run_id.to_string(),
                "run.id.short" => short_id(ctx.run_id),
                "run.date" => ctx.run_date.to_string(),
                "run.summary" => ctx.run_summary.to_string(),
                "run.case_ids" => ctx.case_ids.to_string(),
                other => {
                    return Err(AppError::new(
                        ErrorCode::UnknownVar,
                        format!("unknown variable: {other}"),
                    ))
                }
            }
        };
        out.push_str(&replacement);
        last = m.end();
    }
    out.push_str(&template[last..]);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ctx<'a>(skill: &'a Path, root: &'a Path, cmds: &'a ProjectCommands) -> TemplateContext<'a> {
        TemplateContext {
            skill_dir: skill,
            project_root: root,
            project_name: "demo",
            commands: cmds,
            requirement: "做一个待办工具",
            run_id: "r-20270101-abc12345",
            run_date: "2027-01-01",
            run_summary: "summary",
            case_ids: "TC-01, TC-02",
        }
    }

    #[test]
    fn renders_all_simple_variables() {
        let dir = tempfile::tempdir().unwrap();
        let cmds = ProjectCommands {
            build: Some("cargo build".into()),
            lint: None,
            test: Some("cargo test".into()),
        };
        let c = ctx(dir.path(), dir.path(), &cmds);
        let out = render(
            "name={{project.name}} req={{requirement}} build={{project.commands.build}} lint={{project.commands.lint}} test={{project.commands.test}} id={{run.id}} short={{run.id.short}} date={{run.date}} sum={{run.summary}} cases={{run.case_ids}}",
            &c,
        )
        .unwrap();
        assert!(out.contains("name=demo"));
        assert!(out.contains("req=做一个待办工具"));
        assert!(out.contains("build=cargo build"));
        assert!(out.contains("lint= "));
        assert!(out.contains("test=cargo test"));
        assert!(out.contains("id=r-20270101-abc12345"));
        assert!(out.contains("short=abc12345"));
        assert!(out.contains("date=2027-01-01"));
        assert!(out.contains("cases=TC-01, TC-02"));
    }

    #[test]
    fn renders_skill_and_input_file_contents() {
        let root = tempfile::tempdir().unwrap();
        let skill = tempfile::tempdir().unwrap();
        std::fs::write(skill.path().join("SKILL.md"), "skill body").unwrap();
        std::fs::create_dir_all(root.path().join("docs")).unwrap();
        std::fs::write(root.path().join("docs/con.md"), "constraints").unwrap();
        let cmds = ProjectCommands::default();
        let c = ctx(skill.path(), root.path(), &cmds);
        let out = render("{{skill:SKILL.md}}|{{input:docs/con.md}}", &c).unwrap();
        assert_eq!(out, "skill body|constraints");
    }

    #[test]
    fn rejects_path_escape_and_unknown_variable() {
        let root = tempfile::tempdir().unwrap();
        let skill = tempfile::tempdir().unwrap();
        let cmds = ProjectCommands::default();
        let c = ctx(skill.path(), root.path(), &cmds);
        let err = render("{{input:../secret.txt}}", &c).unwrap_err();
        assert_eq!(err.code, ErrorCode::PathOutsideProject);
        let err = render("{{skill:../x}}", &c).unwrap_err();
        assert_eq!(err.code, ErrorCode::PathOutsideSkill);
        let err = render("{{nope}}", &c).unwrap_err();
        assert_eq!(err.code, ErrorCode::UnknownVar);
    }

    #[test]
    fn extract_vars_and_known_set() {
        let vars =
            extract_vars("{{skill:a.md}} {{input:docs/x.md}} {{project.name}} {{requirement}}");
        assert_eq!(vars.len(), 4);
        assert_eq!(vars[0].kind, "skill");
        assert_eq!(vars[1].kind, "input");
        assert!(is_known_var("project.name"));
        assert!(is_known_var("run.id.short"));
        assert!(!is_known_var("nope"));
    }
}
