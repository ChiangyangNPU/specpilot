//! 门禁评估器 + 四道内置 GateSpec。规则编号与 02-design.md 4.5.3 对应。
//!
//! @author chiangyang

use std::collections::HashMap;
use std::path::Path;

use regex::Regex;
use serde_json::json;

use crate::gate::markdown::*;
use crate::gate::report::{
    conclusion_line, conclusion_negative_marker, conclusion_positive, parse_results, parse_summary,
    DOC_BLOCKED_ACCEPTED_PREFIX,
};
use crate::gate::spec::*;

/// 按 `docs` 相对路径读取文档并归一化换行；读不到（含文件不存在）记为 None。
/// 结果按文件名缓存在 `cache` 中，同一次评估内每个文件只读一次。
///
/// @author chiangyang
fn doc(cache: &mut HashMap<String, Option<String>>, docs: &Path, file: &str) -> Option<String> {
    cache
        .entry(file.to_string())
        .or_insert_with(|| {
            std::fs::read_to_string(docs.join(file))
                .ok()
                .map(|s| normalize_newlines(&s))
        })
        .clone()
}

/// 首列是否为矩阵行 ID（`FR-n` / `NFR-n` / `AC-x.y`）；用于跳过矩阵中的分组表头等非数据行。
///
/// @author chiangyang
fn is_matrix_row_id(first: &str) -> bool {
    let re = Regex::new(r"^(?:FR-\d+|NFR-\d+|AC-\d+(?:\.\d+)?)$").unwrap();
    re.is_match(first)
}

/// 评估一道门禁：按 `GateSpec` 中非空的规则组逐项检查并汇总问题，无问题即通过。
/// 每个缺失的文件只报一次 `MISSING_FILE`，依赖它的后续规则直接跳过。
///
/// @author chiangyang
pub fn evaluate(spec: &GateSpec, ctx: &GateContext) -> GateReport {
    let mut problems: Vec<Problem> = Vec::new();
    let mut cache: HashMap<String, Option<String>> = HashMap::new();

    // 1) 必需文件（G1-1 / G2-1 / G3-1 / GF-1）
    for f in &spec.required_files {
        if doc(&mut cache, &ctx.docs, f).is_none() {
            problems.push(Problem::new(
                "MISSING_FILE",
                json!({"path": format!("docs/{f}")}),
                f.clone(),
            ));
        }
    }

    // 2) 必需章节（二级及以上标题含关键词）
    for rule in &spec.required_headings {
        // 文件缺失则跳过：属必需文件时 1) 已报过 MISSING_FILE，不重复报
        let Some(text) = doc(&mut cache, &ctx.docs, &rule.file) else {
            continue;
        };
        for kw in &rule.keywords {
            let found = text
                .lines()
                .any(|ln| heading_level(ln).is_some_and(|l| l >= 2) && ln.contains(kw));
            if !found {
                problems.push(Problem::new(
                    "MISSING_HEADING",
                    json!({"file": rule.file, "keyword": kw}),
                    rule.file.clone(),
                ));
            }
        }
    }

    // 3) 表格列非空（FR 验收标准 / NFR 验证方式）
    for rule in &spec.non_empty_columns {
        let Some(text) = doc(&mut cache, &ctx.docs, &rule.file) else {
            continue;
        };
        let re = Regex::new(&rule.id_pattern).unwrap();
        for cells in table_rows(&text) {
            let Some(first) = cells.first() else {
                continue;
            };
            if !re.is_match(first) {
                continue;
            }
            // 列数不足 `min_cols` 也按末列缺失报（此时末格只是别的列），与末列为空一并判定
            let last = cells.last().map(|s| s.trim()).unwrap_or("");
            if cells.len() < rule.min_cols || last.is_empty() {
                problems.push(Problem::new(
                    "EMPTY_COLUMN",
                    json!({"file": rule.file, "id": first, "label": rule.label}),
                    rule.file.clone(),
                ));
            }
        }
    }

    // 4) 必需子节非空（G1-5 仅澄清耗尽时）
    if ctx.require_assumptions {
        for rule in &spec.non_empty_sections {
            let Some(text) = doc(&mut cache, &ctx.docs, &rule.file) else {
                continue;
            };
            // 按固定标题级别锚定子节，避免把相邻子节（如 7.1 待确认表）的数据行算进来
            let sec = extract_section(&text, &rule.keyword, Some(rule.level));
            if !section_has_data_rows(&sec) {
                problems.push(Problem::new(
                    "EMPTY_SECTION",
                    json!({"file": rule.file, "keyword": rule.keyword}),
                    rule.file.clone(),
                ));
            }
        }
    }

    // 5) 章节存在 + 需求落点（G2-2 / G2-3）
    for rule in &spec.mentions {
        let Some(text) = doc(&mut cache, &ctx.docs, &rule.file) else {
            continue;
        };
        let sec = extract_section(&text, &rule.keyword, None);
        if sec.trim().is_empty() {
            problems.push(Problem::new(
                "MISSING_TABLE",
                json!({"file": rule.file, "keyword": rule.keyword}),
                rule.file.clone(),
            ));
            continue;
        }
        if rule.srs_ids_from_first_column {
            if let Some(srs) = doc(&mut cache, &ctx.docs, "01-srs.md") {
                // SRS 全部需求编号与该节表格首列按整格相等逐一比对，缺一个报一条
                let first_cols: Vec<String> = table_rows(&sec)
                    .into_iter()
                    .filter_map(|r| r.into_iter().next())
                    .collect();
                for id in requirement_ids(&srs) {
                    if !first_cols.iter().any(|c| c == &id) {
                        problems.push(Problem::new(
                            "REQ_NOT_MENTIONED",
                            json!({"file": rule.file, "id": id}),
                            rule.file.clone(),
                        ));
                    }
                }
            }
        }
    }

    // 6) 覆盖矩阵（G3-* / GF-3）
    if let Some(cov) = &spec.coverage {
        // G3-9 任务对照（即使矩阵缺失也应检查，独立于 TC 段）
        if let Some(tm) = &cov.task_map_file {
            if let (Some(tasks), Some(srs)) = (
                doc(&mut cache, &ctx.docs, tm),
                doc(&mut cache, &ctx.docs, "01-srs.md"),
            ) {
                let sec = extract_section(&tasks, "任务与需求对照", None);
                let first_cols: Vec<String> = table_rows(&sec)
                    .into_iter()
                    .filter_map(|r| r.into_iter().next())
                    .collect();
                for id in requirement_ids(&srs) {
                    if !first_cols.iter().any(|c| c == &id) {
                        problems.push(Problem::new(
                            "TASK_MAP_MISSING",
                            json!({"id": id}),
                            tm.clone(),
                        ));
                    }
                }
            }
        }
        // `matrix_file` 为空表示该门禁只做任务对照（如 tasks 阶段门禁），不检查覆盖矩阵
        let matrix_doc = if cov.matrix_file.is_empty() {
            None
        } else {
            doc(&mut cache, &ctx.docs, &cov.matrix_file)
        };
        if let Some(tc) = matrix_doc {
            let sec = extract_section(&tc, "覆盖矩阵", None);
            if sec.trim().is_empty() {
                problems.push(Problem::new(
                    "MISSING_TABLE",
                    json!({"file": cov.matrix_file, "keyword": "覆盖矩阵"}),
                    cov.matrix_file.clone(),
                ));
            } else {
                let rows = table_rows(&sec);
                // 显式缺口行先在此收集，供下方 G3-5 去重（同一行只报一次）
                let mut gaps: Vec<String> = Vec::new();

                // G3-4 缺口行
                for r in &rows {
                    let first = r.first().map(|s| s.trim()).unwrap_or("");
                    // 只看 ID 行；分组表头（如「验收标准编号」）不是数据行
                    if !is_matrix_row_id(first) {
                        continue;
                    }
                    let joined = r.join(" | ");
                    // 整行任一列出现「—」/ ❌ / 「缺口」即视为缺口行
                    if joined.contains('—') || joined.contains('❌') || joined.contains("缺口")
                    {
                        gaps.push(first.to_string());
                        problems.push(Problem::new(
                            "COVERAGE_GAP",
                            json!({"row": first}),
                            cov.matrix_file.clone(),
                        ));
                    }
                }

                if let Some(srs) = doc(&mut cache, &ctx.docs, "01-srs.md") {
                    // G3-5 整行缺失（修正 ③）
                    if cov.check_missing_rows {
                        for id in requirement_ids(&srs) {
                            let row = rows
                                .iter()
                                .find(|r| r.first().map(|s| s.trim()) == Some(id.as_str()));
                            match row {
                                None => problems.push(Problem::new(
                                    "COVERAGE_ROW_MISSING",
                                    json!({"id": id}),
                                    cov.matrix_file.clone(),
                                )),
                                Some(r) => {
                                    // 行存在也查内容：用例列为空或为「—」、覆盖列含 ❌ 均算未覆盖；
                                    // 已按 G3-4 报过 COVERAGE_GAP 的行不重复报
                                    let use_col = r.get(1).map(|s| s.trim()).unwrap_or("");
                                    let cover_col = r.get(2).map(|s| s.trim()).unwrap_or("");
                                    if (use_col.is_empty()
                                        || use_col == "—"
                                        || cover_col.contains('❌'))
                                        && !gaps.contains(&id)
                                    {
                                        problems.push(Problem::new(
                                            "COVERAGE_ROW_MISSING",
                                            json!({"id": id}),
                                            cov.matrix_file.clone(),
                                        ));
                                    }
                                }
                            }
                        }
                    }

                    // G3-6 AC 级覆盖
                    if cov.check_ac {
                        for id in acceptance_ids(&srs) {
                            // AC 行只要求存在，不查内容
                            let exists = rows
                                .iter()
                                .any(|r| r.first().map(|s| s.trim()) == Some(id.as_str()));
                            if !exists {
                                problems.push(Problem::new(
                                    "COVERAGE_ROW_MISSING",
                                    json!({"id": id}),
                                    cov.matrix_file.clone(),
                                ));
                            }
                        }
                    }
                }

                // G3-8 断言强度（用例清单每行末列非空）
                if cov.check_assertion_column {
                    let list_sec = extract_section(&tc, "用例清单", None);
                    for r in table_rows(&list_sec) {
                        let first = r.first().map(|s| s.trim()).unwrap_or("");
                        if first.starts_with("TC-") {
                            // 末列即失效检测点（断言），为空说明断言强度不足
                            let last = r.last().map(|s| s.trim()).unwrap_or("");
                            if last.is_empty() {
                                problems.push(Problem::new(
                                    "ASSERTION_EMPTY",
                                    json!({"tc": first}),
                                    cov.matrix_file.clone(),
                                ));
                            }
                        }
                    }
                }

                // G3-7 接口覆盖
                if let Some(iface) = &cov.check_interfaces {
                    if let Some(design) = doc(&mut cache, &ctx.docs, &iface.design_file) {
                        let names = interface_names(&design, &iface.design_heading);
                        let list_sec = extract_section(&tc, "用例清单", None);
                        for name in names {
                            // 整词匹配（`\b` 词边界），避免 `add` 命中 `add_item`
                            let re = Regex::new(&format!(r"\b{}\b", regex::escape(&name))).unwrap();
                            if !re.is_match(&list_sec) {
                                problems.push(Problem::new(
                                    "INTERFACE_UNCOVERED",
                                    json!({"name": name}),
                                    cov.matrix_file.clone(),
                                ));
                            }
                        }
                    }
                }
            }
        }
    }

    // 7) 报告类规则（GF-*）
    if let Some(rep) = &spec.report {
        if let Some(text) = doc(&mut cache, &ctx.docs, &rep.file) {
            // GF-4 / GF-5
            let conclusion = conclusion_line(&text);
            if rep.require_conclusion {
                match &conclusion {
                    None => problems.push(Problem::new(
                        "CONCLUSION_MISSING",
                        json!({}),
                        rep.file.clone(),
                    )),
                    Some(c) => {
                        // 否定标记优先：含任一否定标记即不通过，即便同时出现「可交付」
                        let negative = conclusion_negative_marker(c);
                        let positive = conclusion_positive(c);
                        if negative.is_some() || !positive {
                            problems.push(Problem::new(
                                "CONCLUSION_NEGATIVE",
                                json!({"text": c}),
                                rep.file.clone(),
                            ));
                        }
                    }
                }
            }

            // GF-6 结论与事实一致；test 阶段门禁（无 require_conclusion）则直接要求结果无失败用例
            if rep.require_no_failures {
                let parsed = parse_results(&text);
                let summary = parse_summary(&text);
                // 失败数取「结果表」与「概要行」的较大值：任一处记有失败即不通过
                let failed = parsed
                    .failed
                    .max(summary.as_ref().map(|s| s.failed).unwrap_or(0));
                if !rep.require_conclusion {
                    // 仅要求「无失败用例」（test 阶段门禁）：不要求结论行，失败数 > 0 即报
                    if failed > 0 {
                        problems.push(Problem::new(
                            "REPORT_INCONSISTENT",
                            json!({"failed": failed}),
                            rep.file.clone(),
                        ));
                    }
                } else {
                    let conclusion_ok = conclusion
                        .as_deref()
                        .map(|c| conclusion_positive(c) && conclusion_negative_marker(c).is_none())
                        .unwrap_or(false);
                    if conclusion_ok && failed > 0 {
                        problems.push(Problem::new(
                            "REPORT_INCONSISTENT",
                            json!({"failed": failed}),
                            rep.file.clone(),
                        ));
                    } else if let Some(s) = &summary {
                        // 结论为肯定时，概要的三个数字还须与结果表逐项一致
                        if conclusion_ok
                            && (s.total != parsed.total
                                || s.passed != parsed.passed
                                || s.failed != parsed.failed)
                        {
                            problems.push(Problem::new(
                                "REPORT_INCONSISTENT",
                                json!({"failed": parsed.failed}),
                                rep.file.clone(),
                            ));
                        }
                    }
                }
            }

            // GF-7 BLOCKED 已处置（修正 ②）
            if rep.require_blocked_handled {
                let unhandled = crate::gate::report::unhandled_blocked_ids(&text);
                if !unhandled.is_empty() {
                    problems.push(Problem::new(
                        "BLOCKED_UNHANDLED",
                        json!({"count": unhandled.len(), "tcIds": unhandled}),
                        rep.file.clone(),
                    ));
                }
            }

            // GF-8 熔断未解除
            if rep.require_not_tripped && ctx.tripped {
                problems.push(Problem::new("TRIPPED", json!({}), rep.file.clone()));
            }

            // GF-9 README
            if rep.readme_if_from_scratch {
                if let Some(dev) = doc(&mut cache, &ctx.docs, "05-dev-doc.md") {
                    // 开发文档标明工程类型为「从零新建」时，才要求项目根存在 README.md
                    if dev.contains("从零新建") && !ctx.root.join("README.md").exists() {
                        problems.push(Problem::new("README_MISSING", json!({}), rep.file.clone()));
                    }
                }
            }
        }
    }

    // 8) 任务全勾选
    if let Some(f) = &spec.unchecked_tasks_file {
        if let Some(text) = doc(&mut cache, &ctx.docs, f) {
            let count = text.matches('☐').count();
            if count > 0 {
                problems.push(Problem::new(
                    "TASK_UNCHECKED",
                    json!({"count": count}),
                    f.clone(),
                ));
            }
        }
    }

    // 9) 自检勾选
    for f in &spec.self_check_files {
        if let Some(text) = doc(&mut cache, &ctx.docs, f) {
            let count = self_check_unchecked(&text);
            if count > 0 {
                problems.push(Problem::new(
                    "SELF_CHECK_UNCHECKED",
                    json!({"file": f, "count": count}),
                    f.clone(),
                ));
            }
        }
    }

    GateReport {
        passed: problems.is_empty(),
        problems,
        skipped: None,
    }
}

/// BLOCKED 处置列判定：文档契约前缀（与写回器共用）或补跑结果（✅ / ❌）。
///
/// @author chiangyang
pub fn blocked_handled(disposition: &str) -> bool {
    let d = disposition.trim();
    if d.is_empty() {
        return false;
    }
    if d.starts_with(DOC_BLOCKED_ACCEPTED_PREFIX) {
        return true;
    }
    d.contains('✅') || d.contains('❌')
}

/// gate 1（SRS 完整性）。
///
/// @author chiangyang
pub fn gate1_spec() -> GateSpec {
    GateSpec {
        id: "gate1".into(),
        required_files: vec!["01-srs.md".into()],
        required_headings: vec![HeadingRule {
            file: "01-srs.md".into(),
            keywords: [
                "项目概述",
                "用例",
                "业务流程",
                "功能需求",
                "非功能需求",
                "系统边界",
                "待确认",
            ]
            .iter()
            .map(|s| s.to_string())
            .collect(),
        }],
        non_empty_columns: vec![
            ColumnRule {
                file: "01-srs.md".into(),
                id_pattern: r"^FR-\d+$".into(),
                min_cols: 5,
                label: "验收标准".into(),
            },
            ColumnRule {
                file: "01-srs.md".into(),
                id_pattern: r"^NFR-\d+$".into(),
                min_cols: 4,
                label: "验证方式".into(),
            },
        ],
        non_empty_sections: vec![SectionRule {
            file: "01-srs.md".into(),
            level: 3,
            keyword: "已按默认值处理的假设".into(),
        }],
        ..Default::default()
    }
}

/// gate 2（设计覆盖）。
///
/// @author chiangyang
pub fn gate2_spec() -> GateSpec {
    GateSpec {
        id: "gate2".into(),
        required_files: vec!["01-srs.md".into(), "02-design.md".into()],
        mentions: vec![MentionRule {
            file: "02-design.md".into(),
            keyword: "需求覆盖对照表".into(),
            srs_ids_from_first_column: true,
        }],
        self_check_files: vec!["02-design.md".into()],
        ..Default::default()
    }
}

/// gate 3（编码前一致性；v1 只有完整级）。
///
/// @author chiangyang
pub fn gate3_spec() -> GateSpec {
    GateSpec {
        id: "gate3".into(),
        required_files: vec![
            "01-srs.md".into(),
            "03-tasks.md".into(),
            "04-test-cases.md".into(),
        ],
        coverage: Some(CoverageSpec {
            matrix_file: "04-test-cases.md".into(),
            check_missing_rows: true,
            check_ac: true,
            check_interfaces: Some(InterfaceRule {
                design_file: "02-design.md".into(),
                design_heading: "接口定义".into(),
            }),
            check_assertion_column: true,
            task_map_file: Some("03-tasks.md".into()),
        }),
        self_check_files: vec!["03-tasks.md".into(), "04-test-cases.md".into()],
        ..Default::default()
    }
}

/// 按名称取内置门禁规格（流水线定义中的 gate preset）。
/// 可选值：`gate1` / `gate2` / `gate3` / `gate_final` / `constitution` / `tasks` / `tasks_check` /
/// `test_report`；其余返回 None。
///
/// @author chiangyang
pub fn spec_for_preset(preset: &str) -> Option<GateSpec> {
    match preset {
        "gate1" => Some(gate1_spec()),
        "gate2" => Some(gate2_spec()),
        "gate3" => Some(gate3_spec()),
        "gate_final" => Some(final_spec()),
        // 以下几个 preset 规则简单，直接内联构造
        "constitution" => Some(GateSpec {
            id: "constitution".into(),
            required_files: vec!["00-constitution.md".into()],
            ..Default::default()
        }),
        // tasks 阶段后置门禁：required_files 03、任务与需求对照（G3-9）、03 自检勾选
        "tasks" => Some(GateSpec {
            id: "tasks".into(),
            required_files: vec!["03-tasks.md".into()],
            coverage: Some(CoverageSpec {
                matrix_file: String::new(),
                check_missing_rows: false,
                check_ac: false,
                check_interfaces: None,
                check_assertion_column: false,
                task_map_file: Some("03-tasks.md".into()),
            }),
            self_check_files: vec!["03-tasks.md".into()],
            ..Default::default()
        }),
        "tasks_check" => Some(GateSpec {
            id: "tasks_check".into(),
            required_files: vec!["03-tasks.md".into(), "05-dev-doc.md".into()],
            unchecked_tasks_file: Some("03-tasks.md".into()),
            ..Default::default()
        }),
        // test 阶段后置门禁：测试报告不得有失败用例（设计 4.6.3 的 report：require_no_failures）
        "test_report" => Some(GateSpec {
            id: "test_report".into(),
            report: Some(ReportSpec {
                file: "06-test-report.md".into(),
                require_conclusion: false,
                require_no_failures: true,
                require_blocked_handled: false,
                readme_if_from_scratch: false,
                require_not_tripped: false,
            }),
            ..Default::default()
        }),
        _ => None,
    }
}

/// gate final（收敛核对）。
///
/// @author chiangyang
pub fn final_spec() -> GateSpec {
    GateSpec {
        id: "gate_final".into(),
        required_files: vec![
            "00-constitution.md".into(),
            "01-srs.md".into(),
            "02-design.md".into(),
            "03-tasks.md".into(),
            "04-test-cases.md".into(),
            "05-dev-doc.md".into(),
            "06-test-report.md".into(),
        ],
        coverage: Some(CoverageSpec {
            matrix_file: "04-test-cases.md".into(),
            check_missing_rows: true,
            check_ac: false,
            check_interfaces: None,
            check_assertion_column: false,
            task_map_file: None,
        }),
        report: Some(ReportSpec {
            file: "06-test-report.md".into(),
            require_conclusion: true,
            require_no_failures: true,
            require_blocked_handled: true,
            readme_if_from_scratch: true,
            require_not_tripped: true,
        }),
        unchecked_tasks_file: Some("03-tasks.md".into()),
        self_check_files: vec!["06-test-report.md".into()],
        ..Default::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn write(root: &Path, rel: &str, content: &str) {
        let p = root.join(rel);
        if let Some(parent) = p.parent() {
            fs::create_dir_all(parent).unwrap();
        }
        fs::write(p, content).unwrap();
    }

    fn srs_ok() -> String {
        "## 1. 项目概述\nx\n## 2. 参与者与用例\nx\n## 3. 业务流程\nx\n## 4. 功能需求\n| 编号 | 描述 | 关联用例 | 优先级 | 验收标准 |\n|---|---|---|---|---|\n| FR-1 | a | UC-1 | 必须 | 退出码 0 |\n## 5. 非功能需求\n| 编号 | 类别 | 要求 | 验证方式 |\n|---|---|---|---|\n| NFR-1 | 性能 | 快 | time <= 1s |\n## 6. 系统边界\nx\n## 7. 待确认\n### 7.1 待确认问题\n| # | 问题 |\n|---|---|\n| 1 | 待定 |\n### 7.2 已按默认值处理的假设\n| # | 缺口 | 默认值 | 理由 | 影响 |\n|---|---|---|---|---|\n| 1 | a | b | c | d |\nAC-1.1\n".to_string()
    }

    fn design_ok() -> String {
        "## 9. 接口定义\n| 接口 | 方法 |\n|---|---|\n| add | 子命令 |\n## 12. 需求覆盖对照表\n| 需求编号 | 摘要 | 实现 |\n|---|---|---|\n| FR-1 | a | m |\n| NFR-1 | b | m |\n## 13. 产出物自检\n- [x] 覆盖\n- [x] 全有\n".to_string()
    }

    fn tasks_ok() -> String {
        "## 任务清单\n| # | 任务 | 状态 |\n|---|---|---|\n| T1 | a | ☑ |\n## 任务与需求对照\n| 需求编号 | 任务 |\n|---|---|\n| FR-1 | T1 |\n| NFR-1 | T1 |\n## 产出物自检\n- [x] ok\n".to_string()
    }

    fn tc_ok() -> String {
        "## 1. 用例清单\n| 用例 ID | 来源 | 前置 | 步骤 | 输入 | 预期 | 失效检测点 |\n|---|---|---|---|---|---|---|\n| TC-01 | AC-1.1 | 无 | 运行 add | x | y | z |\n## 2. 需求覆盖矩阵\n| 验收标准编号 | 对应用例 | 覆盖情况 |\n|---|---|---|\n| AC-1.1 | TC-01 | ✅ 已覆盖 |\n| 需求编号 | 对应用例 | 覆盖情况 |\n|---|---|---|\n| FR-1 | TC-01 | ✅ 已覆盖 |\n| NFR-1 | TC-01 | ✅ 已覆盖 |\n## 5. 产出物自检\n- [x] ok\n".to_string()
    }

    fn report_ok() -> String {
        "## 1. 执行概要\n- **用例总数**：1 ｜ 通过：1 ｜ 失败：0\n- **结论**：全部通过，可交付\n## 3. 功能用例执行结果\n| 用例 ID | 来源需求 | 结果 | 实际结果 |\n|---|---|---|---|\n| TC-01 | FR-1 | ✅ | ok |\n## 4. 阻塞用例清单（BLOCKED）\n| 用例 ID | 受影响需求 | 阻塞原因 | 解除条件 | 处置 |\n|---|---|---|---|---|\n| （无） | —— | —— | —— | —— |\n## 8. 产出物自检\n- [x] ok\n".to_string()
    }

    fn build_valid_project() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        write(root, "README.md", "# demo");
        write(root, "docs/00-constitution.md", "# 约束\n");
        write(root, "docs/01-srs.md", &srs_ok());
        write(root, "docs/02-design.md", &design_ok());
        write(root, "docs/03-tasks.md", &tasks_ok());
        write(root, "docs/04-test-cases.md", &tc_ok());
        write(
            root,
            "docs/05-dev-doc.md",
            "# 开发文档\n- **工程类型**：从零新建\n",
        );
        write(root, "docs/06-test-report.md", &report_ok());
        dir
    }

    fn codes(r: &GateReport) -> Vec<String> {
        r.problems.iter().map(|p| p.code.clone()).collect()
    }

    #[test]
    fn all_four_gates_pass_on_valid_fixture() {
        let dir = build_valid_project();
        let ctx = GateContext::new(dir.path());
        assert!(
            evaluate(&gate1_spec(), &ctx).passed,
            "{:?}",
            evaluate(&gate1_spec(), &ctx).problems
        );
        assert!(evaluate(&gate2_spec(), &ctx).passed);
        assert!(
            evaluate(&gate3_spec(), &ctx).passed,
            "{:?}",
            evaluate(&gate3_spec(), &ctx).problems
        );
        assert!(
            evaluate(&final_spec(), &ctx).passed,
            "{:?}",
            evaluate(&final_spec(), &ctx).problems
        );
    }

    // ---- G1 ----
    #[test]
    fn g1_reports_missing_file_and_heading_and_empty_columns() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = GateContext::new(dir.path());
        let r = evaluate(&gate1_spec(), &ctx);
        assert!(!r.passed);
        assert!(codes(&r).contains(&"MISSING_FILE".to_string()));

        write(dir.path(), "docs/01-srs.md", "## 4. 功能需求\n| 编号 | 描述 | 关联用例 | 优先级 | 验收标准 |\n|---|---|---|---|---|\n| FR-3 | a | UC-1 | 必须 |  |\n| NFR-2 | 性能 | 快 |  |\n");
        let r = evaluate(&gate1_spec(), &ctx);
        let c = codes(&r);
        assert!(c.contains(&"MISSING_HEADING".to_string()));
        let empty: Vec<_> = r
            .problems
            .iter()
            .filter(|p| p.code == "EMPTY_COLUMN")
            .collect();
        assert_eq!(empty.len(), 2);
        assert_eq!(empty[0].params["label"], "验收标准");
        assert_eq!(empty[1].params["label"], "验证方式");
    }

    #[test]
    fn g1_assumptions_anchored_to_level3_subsection() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        write(
            root,
            "docs/01-srs.md",
            &srs_ok().replace("| 1 | a | b | c | d |\n", ""),
        );
        let mut ctx = GateContext::new(root);
        ctx.require_assumptions = true;
        let r = evaluate(&gate1_spec(), &ctx);
        assert!(
            r.problems.iter().any(|p| p.code == "EMPTY_SECTION"),
            "{:?}",
            r.problems
        );

        // 7.1 有行、7.2 为空也必须报（P0-2）
        let no72 = srs_ok().replace(
            "### 7.2 已按默认值处理的假设\n| # | 缺口 | 默认值 | 理由 | 影响 |\n|---|---|---|---|---|\n| 1 | a | b | c | d |\n",
            "### 7.2 已按默认值处理的假设\n| # | 缺口 | 默认值 | 理由 | 影响 |\n|---|---|---|---|---|\n",
        );
        write(root, "docs/01-srs.md", &no72);
        let r = evaluate(&gate1_spec(), &ctx);
        assert!(
            r.problems.iter().any(|p| p.code == "EMPTY_SECTION"),
            "{:?}",
            r.problems
        );
    }

    // ---- G2 ----
    #[test]
    fn g2_reports_missing_table_missing_ids_and_unchecked_selfcheck() {
        let dir = tempfile::tempdir().unwrap();
        write(dir.path(), "docs/01-srs.md", &srs_ok());
        write(
            dir.path(),
            "docs/02-design.md",
            "## 1. 技术选型\n- [ ] 未勾选\n",
        );
        let ctx = GateContext::new(dir.path());
        let r = evaluate(&gate2_spec(), &ctx);
        let c = codes(&r);
        assert!(c.contains(&"MISSING_TABLE".to_string()), "{:?}", r.problems);
        assert!(c.contains(&"SELF_CHECK_UNCHECKED".to_string()));

        let design_missing_fr = design_ok().replace("| FR-1 | a | m |\n", "");
        write(dir.path(), "docs/02-design.md", &design_missing_fr);
        let r = evaluate(&gate2_spec(), &ctx);
        assert!(r
            .problems
            .iter()
            .any(|p| p.code == "REQ_NOT_MENTIONED" && p.params["id"] == "FR-1"));
    }

    // ---- G3 ----
    #[test]
    fn g3_reports_gaps_and_missing_rows_and_assertion_and_interface() {
        let dir = build_valid_project();
        let root = dir.path();
        let ctx = GateContext::new(root);
        // 缺陷 ③：整行缺失 FR-1 → COVERAGE_ROW_MISSING
        let tc = tc_ok().replace("| FR-1 | TC-01 | ✅ 已覆盖 |\n", "");
        write(root, "docs/04-test-cases.md", &tc);
        let r = evaluate(&gate3_spec(), &ctx);
        assert!(
            r.problems
                .iter()
                .any(|p| p.code == "COVERAGE_ROW_MISSING" && p.params["id"] == "FR-1"),
            "{:?}",
            r.problems
        );

        // AC 级缺失
        let tc2 = tc_ok().replace("| AC-1.1 | TC-01 | ✅ 已覆盖 |\n", "");
        write(root, "docs/04-test-cases.md", &tc2);
        let r = evaluate(&gate3_spec(), &ctx);
        assert!(r
            .problems
            .iter()
            .any(|p| p.code == "COVERAGE_ROW_MISSING" && p.params["id"] == "AC-1.1"));

        // 缺口行
        let tc3 = tc_ok().replace("| NFR-1 | TC-01 | ✅ 已覆盖 |", "| NFR-1 | — | ❌ 缺口 |");
        write(root, "docs/04-test-cases.md", &tc3);
        let r = evaluate(&gate3_spec(), &ctx);
        assert!(r
            .problems
            .iter()
            .any(|p| p.code == "COVERAGE_GAP" && p.params["row"] == "NFR-1"));

        // 断言强度空
        let tc4 = tc_ok().replace("| y | z |", "| y |  |");
        write(root, "docs/04-test-cases.md", &tc4);
        let r = evaluate(&gate3_spec(), &ctx);
        assert!(r
            .problems
            .iter()
            .any(|p| p.code == "ASSERTION_EMPTY" && p.params["tc"] == "TC-01"));

        // 接口未覆盖
        let tc5 = tc_ok().replace("运行 add", "运行");
        write(root, "docs/04-test-cases.md", &tc5);
        let r = evaluate(&gate3_spec(), &ctx);
        assert!(
            r.problems
                .iter()
                .any(|p| p.code == "INTERFACE_UNCOVERED" && p.params["name"] == "add"),
            "{:?}",
            r.problems
        );

        // 任务对照缺失
        write(root, "docs/04-test-cases.md", &tc_ok());
        write(
            root,
            "docs/03-tasks.md",
            &tasks_ok().replace("| NFR-1 | T1 |\n", ""),
        );
        let r = evaluate(&gate3_spec(), &ctx);
        assert!(r
            .problems
            .iter()
            .any(|p| p.code == "TASK_MAP_MISSING" && p.params["id"] == "NFR-1"));
    }

    // ---- GF ----
    #[test]
    fn gf5_rejects_negative_conclusion_even_with_substring_keyword() {
        let dir = build_valid_project();
        let root = dir.path();
        let ctx = GateContext::new(root);
        let rep = report_ok().replace(
            "- **结论**：全部通过，可交付",
            "- **结论**：存在失败用例，进入修复循环（第 2/5 轮），当前不可交付",
        );
        write(root, "docs/06-test-report.md", &rep);
        let r = evaluate(&final_spec(), &ctx);
        assert!(
            r.problems.iter().any(|p| p.code == "CONCLUSION_NEGATIVE"),
            "{:?}",
            r.problems
        );
    }

    #[test]
    fn gf6_rejects_positive_conclusion_with_failed_row() {
        let dir = build_valid_project();
        let root = dir.path();
        let ctx = GateContext::new(root);
        let rep = report_ok().replace(
            "| TC-01 | FR-1 | ✅ | ok |",
            "| TC-01 | FR-1 | ❌ | failed |",
        );
        write(root, "docs/06-test-report.md", &rep);
        let r = evaluate(&final_spec(), &ctx);
        assert!(
            r.problems
                .iter()
                .any(|p| p.code == "REPORT_INCONSISTENT" && p.params["failed"] == 1),
            "{:?}",
            r.problems
        );
    }

    #[test]
    fn gf7_accepts_user_accepted_blocked_and_blocks_empty_disposition() {
        let dir = build_valid_project();
        let root = dir.path();
        let ctx = GateContext::new(root);
        let blocked_section = "| 用例 ID | 受影响需求 | 阻塞原因 | 解除条件 | 处置 |\n|---|---|---|---|---|\n| TC-09 | FR-9 | 缺环境 | 装依赖 |  |\n";
        let rep = report_ok().replace(
            "| 用例 ID | 受影响需求 | 阻塞原因 | 解除条件 | 处置 |\n|---|---|---|---|---|\n| （无） | —— | —— | —— | —— |\n",
            blocked_section,
        );
        write(root, "docs/06-test-report.md", &rep);
        let r = evaluate(&final_spec(), &ctx);
        assert!(
            r.problems
                .iter()
                .any(|p| p.code == "BLOCKED_UNHANDLED" && p.params["count"] == 1),
            "{:?}",
            r.problems
        );

        let accepted = rep.replace(
            "| TC-09 | FR-9 | 缺环境 | 装依赖 |  |",
            "| TC-09 | FR-9 | 缺环境 | 装依赖 | 用户已接受（运行 r-20270101-1，2027-01-01） |",
        );
        write(root, "docs/06-test-report.md", &accepted);
        let r = evaluate(&final_spec(), &ctx);
        assert!(
            !r.problems.iter().any(|p| p.code == "BLOCKED_UNHANDLED"),
            "{:?}",
            r.problems
        );

        let rerun = rep.replace(
            "| TC-09 | FR-9 | 缺环境 | 装依赖 |  |",
            "| TC-09 | FR-9 | 缺环境 | 装依赖 | ✅ 补跑通过 |",
        );
        write(root, "docs/06-test-report.md", &rerun);
        let r = evaluate(&final_spec(), &ctx);
        assert!(
            !r.problems.iter().any(|p| p.code == "BLOCKED_UNHANDLED"),
            "{:?}",
            r.problems
        );
    }

    #[test]
    fn gf_other_rules_tripped_unchecked_readme_conclusion_missing() {
        let dir = build_valid_project();
        let root = dir.path();
        let mut ctx = GateContext::new(root);
        write(root, "docs/03-tasks.md", &tasks_ok().replace('☑', "☐"));
        write(
            root,
            "docs/06-test-report.md",
            &report_ok().replace("- **结论**：全部通过，可交付\n", ""),
        );
        write(
            root,
            "docs/05-dev-doc.md",
            "# 开发文档\n- **工程类型**：从零新建\n",
        );
        fs::remove_file(root.join("README.md")).unwrap();
        ctx.tripped = true;
        let r = evaluate(&final_spec(), &ctx);
        let c = codes(&r);
        assert!(
            c.contains(&"TASK_UNCHECKED".to_string()),
            "{:?}",
            r.problems
        );
        assert!(c.contains(&"CONCLUSION_MISSING".to_string()));
        assert!(c.contains(&"README_MISSING".to_string()));
        assert!(c.contains(&"TRIPPED".to_string()));
    }

    #[test]
    fn alignment_with_todo_cli_docs_when_skill_dir_present() {
        let Ok(skill_dir) = std::env::var("SPECPILOT_SKILL_DIR") else {
            eprintln!("skip: SPECPILOT_SKILL_DIR 未设置");
            return;
        };
        let root = Path::new(&skill_dir).join("examples/todo-cli");
        if !root.join("docs").exists() {
            eprintln!("skip: todo-cli docs 不存在：{}", root.display());
            return;
        }
        let ctx = GateContext::new(&root);
        for (name, spec) in [
            ("gate1", gate1_spec()),
            ("gate2", gate2_spec()),
            ("gate3", gate3_spec()),
            ("gate_final", final_spec()),
        ] {
            let r = evaluate(&spec, &ctx);
            assert!(r.passed, "{name} 未通过：{:?}", r.problems);
        }
    }
}
