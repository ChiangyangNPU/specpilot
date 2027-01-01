//! 模板渲染：只做字符串替换，不执行任何表达式。
//! 变量：{{skill:<rel>}}、{{input:<rel>}}、{{project.name}}、{{project.commands.build|lint|test}}、
//! {{requirement}}、{{run.id}}、{{run.id.short}}、{{run.date}}、{{run.summary}}、{{run.case_ids}}。

use std::path::Path;
use std::sync::OnceLock;

use regex::Regex;

use crate::error::{AppError, AppResult, ErrorCode};
use crate::platform::paths::resolve_under;

#[derive(Debug, Clone, Default)]
pub struct ProjectCommands {
    pub build: Option<String>,
    pub lint: Option<String>,
    pub test: Option<String>,
}

impl ProjectCommands {
    pub fn get(&self, key: &str) -> &str {
        match key {
            "build" => self.build.as_deref().unwrap_or(""),
            "lint" => self.lint.as_deref().unwrap_or(""),
            "test" => self.test.as_deref().unwrap_or(""),
            _ => "",
        }
    }
}

#[derive(Debug, Clone)]
pub struct TemplateContext<'a> {
    pub skill_dir: &'a Path,
    pub project_root: &'a Path,
    pub project_name: &'a str,
    pub commands: &'a ProjectCommands,
    pub requirement: &'a str,
    pub run_id: &'a str,
    pub run_date: &'a str,
    pub run_summary: &'a str,
    pub case_ids: &'a str,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VarRef {
    pub kind: String, // "skill" | "input" | "var"
    pub name: String, // 相对路径或变量名
    pub raw: String,
}

fn var_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"\{\{\s*([A-Za-z_][A-Za-z0-9_.:/\-]*)\s*\}\}").unwrap())
}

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

fn read_bounded(path: &Path) -> AppResult<String> {
    std::fs::read_to_string(path).map_err(|e| {
        AppError::new(
            ErrorCode::IoError,
            format!("cannot read {}: {e}", path.display()),
        )
    })
}

fn short_id(run_id: &str) -> String {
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
pub fn render(template: &str, ctx: &TemplateContext) -> AppResult<String> {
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
