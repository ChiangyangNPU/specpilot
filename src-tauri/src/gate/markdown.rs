//! 宽容 Markdown 解析：只依赖模板的结构特征（标题、表格行、自检勾选）。

use std::path::Path;

use regex::Regex;

use crate::gate::spec::Problem;

/// 解析前统一 `\r\n` 为 `\n`。
pub fn normalize_newlines(text: &str) -> String {
    text.replace("\r\n", "\n")
}

/// 标题级别（ATX 标题：`#` 后跟空格）；非标题返回 None。
pub fn heading_level(line: &str) -> Option<u8> {
    let trimmed = line.trim_start();
    let hashes = trimmed.chars().take_while(|c| *c == '#').count();
    if hashes == 0 {
        return None;
    }
    let rest = &trimmed[hashes..];
    if rest.starts_with(' ') {
        Some(hashes as u8)
    } else {
        None
    }
}

/// 读取 docs 目录下的一篇文档；缺失时压入 `MISSING_FILE` 并返回 None。
pub fn read_doc(docs: &Path, file: &str, problems: &mut Vec<Problem>) -> Option<String> {
    match std::fs::read_to_string(docs.join(file)) {
        Ok(s) => Some(normalize_newlines(&s)),
        Err(_) => {
            problems.push(Problem::new(
                "MISSING_FILE",
                serde_json::json!({"path": format!("docs/{file}")}),
                file,
            ));
            None
        }
    }
}

/// 取第一个匹配 keyword 的标题节的正文。
///
/// - `level = Some(n)`：标题级别必须恰好为 n（G1-5 锚定三级子节）；
/// - `level = None`：任意 `##` 及以上级别；
/// - 区间到下一个「级别不深于起始标题」的标题行止。
pub fn extract_section(text: &str, keyword: &str, level: Option<u8>) -> String {
    let lines: Vec<&str> = text.lines().collect();
    let mut start = None;
    let mut matched_level = 0u8;
    for (i, line) in lines.iter().enumerate() {
        if let Some(l) = heading_level(line) {
            let ok = match level {
                Some(want) => l == want,
                None => l >= 2,
            };
            if ok && line.contains(keyword) {
                start = Some(i + 1);
                matched_level = l;
                break;
            }
        }
    }
    let Some(start) = start else {
        return String::new();
    };
    let mut out: Vec<&str> = Vec::new();
    for line in &lines[start..] {
        if let Some(l) = heading_level(line) {
            if l <= matched_level {
                break;
            }
        }
        out.push(*line);
    }
    out.join("\n")
}

fn is_separator_line(line: &str) -> bool {
    let inner = line.trim().trim_matches('|');
    !inner.is_empty() && inner.chars().all(|c| matches!(c, '-' | ':' | ' ' | '|'))
}

/// 按未转义竖线切分表格行。
pub fn split_row(line: &str) -> Vec<String> {
    let inner = line.trim().trim_start_matches('|').trim_end_matches('|');
    let mut cells = Vec::new();
    let mut cur = String::new();
    let mut chars = inner.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\\' && chars.peek() == Some(&'|') {
            cur.push('|');
            chars.next();
        } else if c == '|' {
            cells.push(cur.trim().to_string());
            cur.clear();
        } else {
            cur.push(c);
        }
    }
    cells.push(cur.trim().to_string());
    cells
}

/// 表格行（以竖线开头且结尾、非分隔行）。
pub fn table_rows(text: &str) -> Vec<Vec<String>> {
    text.lines()
        .filter_map(|line| {
            let s = line.trim();
            if s.starts_with('|') && s.ends_with('|') && !is_separator_line(s) {
                Some(split_row(s))
            } else {
                None
            }
        })
        .collect()
}

/// 表格是否至少有一行数据（表头之外）。
pub fn section_has_data_rows(section: &str) -> bool {
    table_rows(section).len() >= 2
}

fn id_sort_key(s: &str) -> (u8, u64, u64) {
    if let Some(r) = s.strip_prefix("FR-") {
        (0, r.parse().unwrap_or(0), 0)
    } else if let Some(r) = s.strip_prefix("NFR-") {
        (1, r.parse().unwrap_or(0), 0)
    } else if let Some(r) = s.strip_prefix("AC-") {
        let mut parts = r.split('.');
        (
            2,
            parts.next().and_then(|x| x.parse().ok()).unwrap_or(0),
            parts.next().and_then(|x| x.parse().ok()).unwrap_or(0),
        )
    } else if let Some(r) = s.strip_prefix('T') {
        (3, r.parse().unwrap_or(0), 0)
    } else {
        (9, 0, 0)
    }
}

fn sort_ids(mut ids: Vec<String>) -> Vec<String> {
    ids.sort_by_key(|s| id_sort_key(s));
    ids
}

/// SRS 表格首列完全匹配 FR-n / NFR-n 的编号集合（去重、排序）。
pub fn requirement_ids(text: &str) -> Vec<String> {
    let re = Regex::new(r"^(?:FR|NFR)-\d+$").unwrap();
    let mut ids: Vec<String> = table_rows(text)
        .into_iter()
        .filter_map(|r| r.into_iter().next())
        .filter(|c| re.is_match(c))
        .collect();
    ids.sort();
    ids.dedup();
    sort_ids(ids)
}

/// 全文出现的 AC-x.y 编号集合。
pub fn acceptance_ids(text: &str) -> Vec<String> {
    let re = Regex::new(r"AC-\d+(?:\.\d+)?").unwrap();
    let mut ids: Vec<String> = re.find_iter(text).map(|m| m.as_str().to_string()).collect();
    ids.sort();
    ids.dedup();
    sort_ids(ids)
}

/// 任务清单表格首列 T-n 的编号集合。
pub fn task_ids(text: &str) -> Vec<String> {
    let re = Regex::new(r"^T\d+$").unwrap();
    let mut ids: Vec<String> = table_rows(text)
        .into_iter()
        .filter_map(|r| r.into_iter().next())
        .filter(|c| re.is_match(c))
        .collect();
    ids.sort();
    ids.dedup();
    sort_ids(ids)
}

/// 未勾选的自检项数量（`- [ ]` 行）。
pub fn self_check_unchecked(text: &str) -> usize {
    text.lines()
        .filter(|l| {
            let t = l.trim_start();
            t.starts_with("- [ ]")
        })
        .count()
}

/// 任务清单是否存在未勾选项（`☐`）。
pub fn has_unchecked_task(text: &str) -> bool {
    text.contains('☐')
}

/// 从接口定义表提取接口名：识别首列表头为「接口」或「命令」的表，首列按「、」/逗号/空白拆分。
pub fn interface_names(design: &str, heading: &str) -> Vec<String> {
    let sec = extract_section(design, heading, None);
    let lines: Vec<&str> = sec.lines().collect();
    let mut names: Vec<String> = Vec::new();
    let mut i = 0;
    while i < lines.len() {
        let line = lines[i].trim();
        if line.starts_with('|') && line.ends_with('|') && !is_separator_line(line) {
            let header = split_row(line);
            let header_first = header.first().map(|s| s.as_str()).unwrap_or("");
            if header_first == "接口" || header_first == "命令" {
                i += 1;
                while i < lines.len() {
                    let l = lines[i].trim();
                    if !(l.starts_with('|') && l.ends_with('|')) {
                        break;
                    }
                    if is_separator_line(l) {
                        i += 1;
                        continue;
                    }
                    let cells = split_row(l);
                    if let Some(c0) = cells.first() {
                        if c0 != "接口" && c0 != "命令" {
                            for part in c0
                                .split(['、', ',', '，'])
                                .flat_map(|p| p.split_whitespace())
                            {
                                let ok = !part.is_empty()
                                    && part.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
                                    && part
                                        .chars()
                                        .next()
                                        .is_some_and(|c| c.is_ascii_lowercase() || c == '_');
                                if ok {
                                    names.push(part.to_string());
                                }
                            }
                        }
                    }
                    i += 1;
                }
                continue;
            }
        }
        i += 1;
    }
    names.sort();
    names.dedup();
    names
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extract_section_level2_respects_deeper_subheadings() {
        let text = "## A\n内容1\n### 子节\n子内容\n## 覆盖矩阵\n矩阵行\n### 2.1\n更多\n## C\n其他";
        assert_eq!(
            extract_section(text, "覆盖矩阵", None),
            "矩阵行\n### 2.1\n更多"
        );
    }

    #[test]
    fn extract_section_level3_anchors_subsection_only() {
        let text = "## 7. 待确认\n### 7.1 待确认问题\n| # | 问题 |\n| 1 | x |\n### 7.2 已按默认值处理的假设\n| # | 缺口 |\n| 1 | y |\n## 8. 变更记录\n";
        let sec = extract_section(text, "已按默认值处理的假设", Some(3));
        assert!(sec.contains("缺口"));
        assert!(!sec.contains("待确认问题"));
        assert!(!sec.contains("变更记录"));
    }

    #[test]
    fn extract_section_missing_returns_empty() {
        assert_eq!(extract_section("no headings", "覆盖矩阵", None), "");
        assert_eq!(extract_section("## 覆盖矩阵\nx", "覆盖矩阵", Some(3)), "");
    }

    #[test]
    fn table_rows_and_split_handle_escaped_pipes_and_separator() {
        let text = "| a | b \\| c |\n|---|---|\n| 1 | 2 |\n";
        let rows = table_rows(text);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0][1], "b | c");
        assert_eq!(rows[1], vec!["1".to_string(), "2".to_string()]);
    }

    #[test]
    fn requirement_and_acceptance_and_task_ids() {
        let srs = "| 编号 | 需求 |\n| FR-10 | x |\n| FR-2 | x |\n| NFR-1 | y |\n| 其他 | z |\nAC-1.1 and AC-10.2 and AC-2.10";
        assert_eq!(requirement_ids(srs), vec!["FR-2", "FR-10", "NFR-1"]);
        assert_eq!(acceptance_ids(srs), vec!["AC-1.1", "AC-2.10", "AC-10.2"]);
        let tasks = "| T1 | a |\n| T2 | b |\n| T10 | c |\n| 任务 | x |";
        assert_eq!(task_ids(tasks), vec!["T1", "T2", "T10"]);
    }

    #[test]
    fn self_check_and_unchecked_tasks() {
        let md = "- [x] done\n- [ ] todo\n  - [ ] nested\n- [x] ok";
        assert_eq!(self_check_unchecked(md), 2);
        assert!(has_unchecked_task("| T1 | ☐ |"));
        assert!(!has_unchecked_task("| T1 | ☑ |"));
    }

    #[test]
    fn interface_names_reads_interface_or_command_tables() {
        let design = "## 9. 接口定义\n\n| 接口 | 方法 |\n|---|---|\n| add | 子命令 |\n| list | 子命令 |\n\n| 错误码 | 含义 |\n|---|---|\n| E1 | x |\n";
        assert_eq!(interface_names(design, "接口定义"), vec!["add", "list"]);
        let ours = "## 9. 接口定义\n### 9.2 Tauri commands（全表）\n| 命令 | 入参 |\n|---|----|\n| list_projects | 无 |\n| terminal_write、terminal_resize、terminal_close | k |\n";
        assert_eq!(
            interface_names(ours, "接口定义"),
            vec![
                "list_projects",
                "terminal_close",
                "terminal_resize",
                "terminal_write"
            ]
        );
    }
}
