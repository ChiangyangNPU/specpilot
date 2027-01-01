//! 阶段结束判定协议：`<<<SPECPILOT_STATUS ... >>>` 状态块解析（02-design 4.4.4）。

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatusKind {
    Done,
    NeedInput,
    Blocked,
    TaskDone,
}

impl StatusKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            StatusKind::Done => "DONE",
            StatusKind::NeedInput => "NEED_INPUT",
            StatusKind::Blocked => "BLOCKED",
            StatusKind::TaskDone => "TASK_DONE",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatusBlock {
    pub status: StatusKind,
    pub summary: Option<String>,
    pub questions: Vec<String>,
    pub task: Option<String>,
    pub outputs: Vec<String>,
    pub findings: Option<u32>,
    pub body: String,
}

const START: &str = "<<<SPECPILOT_STATUS";
const END: &str = ">>>";

fn parse_status_value(v: &str) -> Option<StatusKind> {
    match v.trim().to_ascii_uppercase().as_str() {
        "DONE" => Some(StatusKind::Done),
        "NEED_INPUT" => Some(StatusKind::NeedInput),
        "BLOCKED" => Some(StatusKind::Blocked),
        "TASK_DONE" => Some(StatusKind::TaskDone),
        _ => None,
    }
}

/// 解析文本中最后一个状态块；不存在或畸形返回 None。
pub fn parse_status_block(text: &str) -> Option<StatusBlock> {
    let start = text.rfind(START)?;
    let after = &text[start + START.len()..];
    let end = after.find(END)?;
    let inside = &after[..end];
    let body = inside.trim().to_string();
    let lines: Vec<&str> = inside.lines().map(|l| l.trim()).collect();

    let mut status: Option<StatusKind> = None;
    let mut summary: Option<String> = None;
    let mut questions: Vec<String> = Vec::new();
    let mut task: Option<String> = None;
    let mut outputs: Vec<String> = Vec::new();
    let mut findings: Option<u32> = None;
    let mut in_questions = false;

    for line in &lines {
        if line.is_empty() {
            continue;
        }
        if in_questions {
            if let Some(q) = line.strip_prefix("Q:") {
                questions.push(q.trim().to_string());
                continue;
            }
            if let Some(idx) = line.find(':') {
                let key = line[..idx].trim().to_ascii_uppercase();
                if is_known_key(&key) {
                    in_questions = false;
                } else {
                    // 非键值行：视为问题续行
                    let last = questions.last_mut();
                    if let Some(l) = last {
                        l.push(' ');
                        l.push_str(line);
                    }
                    continue;
                }
            } else {
                continue;
            }
        }
        let Some(idx) = line.find(':') else {
            continue;
        };
        let key = line[..idx].trim().to_ascii_uppercase();
        let value = line[idx + 1..].trim();
        match key.as_str() {
            "STATUS" => status = parse_status_value(value),
            "SUMMARY" => {
                if !value.is_empty() {
                    summary = Some(value.to_string());
                }
            }
            "QUESTIONS" => {
                in_questions = true;
                if let Some(rest) = value.strip_prefix("Q:") {
                    questions.push(rest.trim().to_string());
                } else if !value.is_empty() {
                    questions.push(value.to_string());
                }
            }
            "TASK" => {
                if !value.is_empty() {
                    task = Some(value.to_string());
                }
            }
            "OUTPUTS" => {
                outputs = value
                    .split(',')
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty())
                    .collect();
            }
            "FINDINGS" => findings = value.parse().ok(),
            _ => {}
        }
    }

    Some(StatusBlock {
        status: status?,
        summary,
        questions,
        task,
        outputs,
        findings,
        body,
    })
}

fn is_known_key(k: &str) -> bool {
    matches!(
        k,
        "STATUS" | "SUMMARY" | "QUESTIONS" | "TASK" | "OUTPUTS" | "FINDINGS"
    )
}

/// 未找到状态块时用于"按产物存在性兜底"的判定辅助：提取最后一条消息里的正文（去掉块）。
pub fn strip_status_block(text: &str) -> String {
    if let Some(start) = text.rfind(START) {
        if let Some(rel_end) = text[start..].find(END) {
            let end = start + rel_end + END.len();
            return format!("{}{}", &text[..start], &text[end..])
                .trim()
                .to_string();
        }
    }
    text.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_done_block() {
        let text = "已完成。\n<<<SPECPILOT_STATUS\nSTATUS: DONE\nSUMMARY: 生成 SRS\nOUTPUTS: docs/01-srs.md, docs/x.md\nFINDINGS: 0\n>>>\n";
        let b = parse_status_block(text).unwrap();
        assert_eq!(b.status, StatusKind::Done);
        assert_eq!(b.summary.as_deref(), Some("生成 SRS"));
        assert_eq!(b.outputs, vec!["docs/01-srs.md", "docs/x.md"]);
        assert_eq!(b.findings, Some(0));
    }

    #[test]
    fn parses_need_input_with_questions() {
        let text = "<<<SPECPILOT_STATUS\nSTATUS: NEED_INPUT\nQUESTIONS:\nQ: 目标用户是谁？\nQ: 要支持导出吗？\n>>>";
        let b = parse_status_block(text).unwrap();
        assert_eq!(b.status, StatusKind::NeedInput);
        assert_eq!(b.questions, vec!["目标用户是谁？", "要支持导出吗？"]);
    }

    #[test]
    fn parses_task_done() {
        let b =
            parse_status_block("<<<SPECPILOT_STATUS\nSTATUS: TASK_DONE\nTASK: T3\n>>>").unwrap();
        assert_eq!(b.status, StatusKind::TaskDone);
        assert_eq!(b.task.as_deref(), Some("T3"));
    }

    #[test]
    fn missing_or_malformed_block_returns_none() {
        assert!(parse_status_block("no block here").is_none());
        assert!(parse_status_block("<<<SPECPILOT_STATUS\nSTATUS: WHATEVER\n>>>").is_none());
        assert!(parse_status_block("<<<SPECPILOT_STATUS\nSUMMARY: x\n>>>").is_none());
    }

    #[test]
    fn uses_last_block_when_multiple() {
        let text = "<<<SPECPILOT_STATUS\nSTATUS: DONE\n>>>\n later \n<<<SPECPILOT_STATUS\nSTATUS: BLOCKED\n>>>";
        assert_eq!(
            parse_status_block(text).unwrap().status,
            StatusKind::Blocked
        );
    }

    #[test]
    fn strip_status_block_removes_block() {
        let text = "hello <<<SPECPILOT_STATUS\nSTATUS: DONE\n>>> world";
        assert_eq!(strip_status_block(text), "hello  world");
        assert_eq!(strip_status_block("plain"), "plain");
    }
}
