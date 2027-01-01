//! 06 测试报告解析：执行概要、结果表、BLOCKED 处置、缺陷表。
//! 文档契约文本（写入项目 docs/ 的固定前缀）是后端唯一保留的中文常量，写入器与 GF-7 解析器共用。

use std::sync::OnceLock;

use regex::Regex;

use crate::gate::markdown::{extract_section, table_rows};

/// 写入 06 报告 BLOCKED 处置列的固定前缀；GF-7 以精确前缀匹配。
pub const DOC_BLOCKED_ACCEPTED_PREFIX: &str = "用户已接受（运行 ";

/// 生成写回 06 报告的处置文本，例如 `用户已接受（运行 r-20270101-1，2027-01-01）`。
pub fn format_blocked_accepted(run_id: &str, date: &str) -> String {
    format!("{DOC_BLOCKED_ACCEPTED_PREFIX}{run_id}，{date}）")
}

fn rewrite_last_cell(row: &str, disposition: &str) -> Option<String> {
    let body = row.trim_end();
    if !body.ends_with('|') {
        return None;
    }
    let inner = &body[..body.len() - 1];
    let last_pipe = inner.rfind('|')?;
    Some(format!("{} {} |", &inner[..last_pipe + 1], disposition))
}

/// 把 06 报告 BLOCKED 表中的处置列写为「用户已接受（运行 …，日期）」。
/// `tc_ids` 为 None 时处理表中全部 TC 行；返回 (更新后的全文, 写回条数)。
/// 仅改写 `## … BLOCKED …` 章节内的表格行，保留其余内容与换行符。
pub fn mark_blocked_accepted(
    text: &str,
    run_id: &str,
    date: &str,
    tc_ids: Option<&[String]>,
) -> (String, usize) {
    let disposition = format_blocked_accepted(run_id, date);
    let mut out = String::with_capacity(text.len());
    let mut in_blocked = false;
    let mut count = 0usize;
    for line in text.split_inclusive('\n') {
        let body = line.trim_end_matches(['\n', '\r']);
        let ending = &line[body.len()..];
        if body.starts_with("## ") {
            in_blocked = body.contains("BLOCKED");
            out.push_str(line);
            continue;
        }
        if in_blocked && body.trim_start().starts_with('|') {
            let first = body
                .trim()
                .trim_matches('|')
                .split('|')
                .next()
                .map(str::trim)
                .unwrap_or("");
            let wanted = first.starts_with("TC-")
                && tc_ids
                    .map(|ids| ids.iter().any(|id| id == first))
                    .unwrap_or(true);
            if wanted {
                if let Some(rewritten) = rewrite_last_cell(body, &disposition) {
                    out.push_str(&rewritten);
                    out.push_str(ending);
                    count += 1;
                    continue;
                }
            }
        }
        out.push_str(line);
    }
    (out, count)
}

/// BLOCKED 表中尚未处置的用例 ID（GF-7 判定与写回后重解析共用）。
pub fn unhandled_blocked_ids(text: &str) -> Vec<String> {
    let sec = extract_section(text, "BLOCKED", None);
    let mut out = Vec::new();
    for r in table_rows(&sec) {
        let first = r.first().map(|s| s.trim()).unwrap_or("");
        if first.starts_with("TC-") {
            let disposition = r.last().map(|s| s.trim()).unwrap_or("");
            if !crate::gate::evaluate::blocked_handled(disposition) {
                out.push(first.to_string());
            }
        }
    }
    out
}

/// 提取执行概要里的结论行文本（`- **结论**：...`）。
pub fn conclusion_line(text: &str) -> Option<String> {
    static RE: OnceLock<Regex> = OnceLock::new();
    let re = RE.get_or_init(|| Regex::new(r"(?m)^-\s*\*\*结论\*\*[:：]\s*(.+)$").unwrap());
    re.captures_iter(text)
        .next()
        .map(|c| c[1].trim().to_string())
}

/// 结论肯定短语。
pub fn conclusion_positive(text: &str) -> bool {
    text.contains("可交付") || text.contains("全部通过")
}

/// 结论否定标记（先于肯定短语判定，修正缺陷 ①）。
pub fn conclusion_negative_marker(text: &str) -> Option<&'static str> {
    const NEGATIVES: &[&str] = &[
        "不可交付",
        "不得交付",
        "进入修复循环",
        "存在失败",
        "存在 BLOCKED",
        "需补环境补跑",
        "用户决策",
    ];
    NEGATIVES.iter().copied().find(|m| text.contains(m))
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ParsedResults {
    pub total: usize,
    pub passed: usize,
    pub failed: usize,
    pub blocked: usize,
    pub unrecognized: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SummaryLine {
    pub total: usize,
    pub passed: usize,
    pub failed: usize,
}

/// 解析「功能用例执行结果」表中的 TC 行（结果列为第 3 列）。
pub fn parse_results(text: &str) -> ParsedResults {
    let sec = extract_section(text, "功能用例执行结果", None);
    let mut out = ParsedResults::default();
    for r in table_rows(&sec) {
        let first = r.first().map(|s| s.trim()).unwrap_or("");
        if !first.starts_with("TC-") {
            continue;
        }
        let result = r.get(2).map(|s| s.trim()).unwrap_or("");
        if result.contains('❌') {
            out.failed += 1;
            out.total += 1;
        } else if result.contains('✅') {
            out.passed += 1;
            out.total += 1;
        } else if result.contains('🚫') {
            out.blocked += 1;
            out.total += 1;
        } else {
            out.unrecognized += 1;
        }
    }
    out
}

/// 解析执行概要里的用例数字行。
pub fn parse_summary(text: &str) -> Option<SummaryLine> {
    static RE: OnceLock<Regex> = OnceLock::new();
    let re = RE.get_or_init(|| {
        Regex::new(r"用例总数\*\*：\s*(\d+)\s*｜\s*(?:\*\*)?通过(?:\*\*)?：\s*(\d+)\s*｜\s*(?:\*\*)?失败(?:\*\*)?：\s*(\d+)")
            .unwrap()
    });
    re.captures(text).map(|c| SummaryLine {
        total: c[1].parse().unwrap_or(0),
        passed: c[2].parse().unwrap_or(0),
        failed: c[3].parse().unwrap_or(0),
    })
}

/// 06 报告里的单条用例结果行。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CaseRow {
    pub tc_id: String,
    pub source: String,
    pub result: CaseResult,
    pub detail: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CaseResult {
    Pass,
    Fail,
    Blocked,
    Unrecognized,
}

impl CaseResult {
    pub fn as_str(&self) -> &'static str {
        match self {
            CaseResult::Pass => "pass",
            CaseResult::Fail => "fail",
            CaseResult::Blocked => "blocked",
            CaseResult::Unrecognized => "unrecognized",
        }
    }
}

/// 提取全部功能用例结果行（供流水线修复循环判断失败用例）。
pub fn case_rows(text: &str) -> Vec<CaseRow> {
    let sec = extract_section(text, "功能用例执行结果", None);
    let mut out = Vec::new();
    for r in table_rows(&sec) {
        let first = r.first().map(|s| s.trim()).unwrap_or("");
        if !first.starts_with("TC-") {
            continue;
        }
        let source = r.get(1).map(|s| s.trim().to_string()).unwrap_or_default();
        let raw = r.get(2).map(|s| s.trim()).unwrap_or("");
        let detail = r.get(3).map(|s| s.trim().to_string()).unwrap_or_default();
        let result = if raw.contains('❌') {
            CaseResult::Fail
        } else if raw.contains('✅') {
            CaseResult::Pass
        } else if raw.contains('🚫') {
            CaseResult::Blocked
        } else {
            CaseResult::Unrecognized
        };
        out.push(CaseRow {
            tc_id: first.to_string(),
            source,
            result,
            detail,
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const REPORT: &str = "## 1. 执行概要\n- **用例总数**：3 ｜ 通过：1 ｜ 失败：1 ｜ 阻塞：1\n- **结论**：全部通过，可交付\n## 3. 功能用例执行结果\n| 用例 ID | 来源需求 | 结果 | 实际结果/缺陷编号 |\n|---|---|---|---|\n| TC-01 | FR-1 | ✅ | ok |\n| TC-02 | FR-2 | ❌ | BUG-1 |\n| TC-03 | FR-3 | 🚫 | 缺环境 |\n## 4. 阻塞用例清单（BLOCKED）\n| 用例 ID | 受影响需求 | 阻塞原因 | 解除条件 | 处置 |\n|---|---|---|---|---|\n| TC-03 | FR-3 | 缺环境 | 装依赖 |  |\n";

    #[test]
    fn conclusion_extracted_and_classified() {
        assert_eq!(
            conclusion_line(REPORT),
            Some("全部通过，可交付".to_string())
        );
        assert!(conclusion_positive("全部通过，可交付"));
        assert!(conclusion_negative_marker("当前不可交付").is_some());
        assert!(conclusion_negative_marker("全部通过，可交付").is_none());
        assert_eq!(conclusion_line("no conclusion"), None);
    }

    #[test]
    fn results_and_summary_parse() {
        let r = parse_results(REPORT);
        assert_eq!((r.total, r.passed, r.failed, r.blocked), (3, 1, 1, 1));
        let s = parse_summary(REPORT).unwrap();
        assert_eq!((s.total, s.passed, s.failed), (3, 1, 1));
        let rows = case_rows(REPORT);
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[1].result, CaseResult::Fail);
        assert_eq!(rows[1].detail, "BUG-1");
    }

    #[test]
    fn blocked_accepted_text_format() {
        let txt = format_blocked_accepted("r-20270101-1", "2027-01-01");
        assert_eq!(txt, "用户已接受（运行 r-20270101-1，2027-01-01）");
        assert!(txt.starts_with(DOC_BLOCKED_ACCEPTED_PREFIX));
    }

    #[test]
    fn blocked_roundtrip_write_back_then_gf7_passes() {
        let report = "## 4. 阻塞用例清单（BLOCKED）\n| 用例 ID | 受影响需求 | 阻塞原因 | 解除条件 | 处置 |\n|---|---|---|---|---|\n| TC-03 | FR-3 | 缺环境 | 装依赖 | （待处置） |\n| TC-04 | FR-4 | 缺环境 | 装依赖 |  |\n";
        assert_eq!(unhandled_blocked_ids(report), vec!["TC-03", "TC-04"]);

        let (updated, count) = mark_blocked_accepted(report, "r-20270101-1", "2027-01-01", None);
        assert_eq!(count, 2);
        assert!(updated.contains("用户已接受（运行 r-20270101-1，2027-01-01）"));
        assert!(
            unhandled_blocked_ids(&updated).is_empty(),
            "写回后重解析 GF-7 应通过"
        );
        assert_eq!(parse_results(&updated).total, 0, "不改动功能用例表");

        // 指定子集只写回对应行
        let ids = vec!["TC-03".to_string()];
        let (partial, partial_count) =
            mark_blocked_accepted(report, "r-x", "2027-01-02", Some(&ids));
        assert_eq!(partial_count, 1);
        assert_eq!(unhandled_blocked_ids(&partial), vec!["TC-04"]);

        // 补跑结果 ✅ 也通过 GF-7
        let rerun = report.replace(
            "| TC-03 | FR-3 | 缺环境 | 装依赖 | （待处置） |",
            "| TC-03 | FR-3 | 缺环境 | 装依赖 | ✅ 补跑通过 |",
        );
        let left = unhandled_blocked_ids(&rerun);
        assert_eq!(left, vec!["TC-04"]);
    }

    #[test]
    fn unrecognized_results_are_counted_separately() {
        let text = "## 3. 功能用例执行结果\n| TC-01 | FR-1 | ? | d |\n| TC-02 | FR-1 | ✅ | d |\n";
        let r = parse_results(text);
        assert_eq!((r.total, r.passed, r.unrecognized), (1, 1, 1));
    }
}
