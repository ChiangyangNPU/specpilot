//! 阶段结束判定协议：`<<<SPECPILOT_STATUS ... >>>` 状态块解析（02-design 4.4.4）。
//!
//! @author chiangyang

/// 状态块 `STATUS:` 行的取值。
///
/// @author chiangyang
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatusKind {
    /// Agent 声明阶段完成。
    Done,
    /// 需要用户澄清，问题来自 `QUESTIONS` 段。
    NeedInput,
    /// Agent 无法继续，引擎按失败处理。
    Blocked,
    /// 逐任务阶段：单个任务完成，`TASK:` 给出任务 ID。
    TaskDone,
}

impl StatusKind {
    /// 返回协议中的大写文本（`DONE` / `NEED_INPUT` / `BLOCKED` / `TASK_DONE`）。
    ///
    /// @author chiangyang
    pub fn as_str(&self) -> &'static str {
        match self {
            StatusKind::Done => "DONE",
            StatusKind::NeedInput => "NEED_INPUT",
            StatusKind::Blocked => "BLOCKED",
            StatusKind::TaskDone => "TASK_DONE",
        }
    }
}

/// 解析出的状态块：`status` 必有，其余字段按块内是否出现对应键取值。
///
/// @author chiangyang
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatusBlock {
    pub status: StatusKind,
    pub summary: Option<String>,
    pub questions: Vec<String>,
    /// `TASK:` 给出的任务 ID（仅 `TASK_DONE` 有意义）。
    pub task: Option<String>,
    pub outputs: Vec<String>,
    /// `FINDINGS:` 的数值；review 阶段大于 0 表示仍有未处理发现。
    pub findings: Option<u32>,
    /// 起止标记之间的原文（已 trim）。
    pub body: String,
}

/// 状态块起始标记；其后直到结束标记的键值行即状态块内容。
///
/// @author chiangyang
const START: &str = "<<<SPECPILOT_STATUS";
/// 状态块结束标记。
///
/// @author chiangyang
const END: &str = ">>>";

/// 把 `STATUS:` 的值映射为 `StatusKind`（大小写不敏感、忽略首尾空白）；未知值返回 `None`。
///
/// @author chiangyang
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
///
/// @author chiangyang
pub fn parse_status_block(text: &str) -> Option<StatusBlock> {
    // 取最后一个状态块：Agent 可能输出多块，以最终一块为准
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

    // 逐行状态机：进入 QUESTIONS 段后，`Q:` 开头为新问题，遇到已知键结束该段，其余行并入上一条问题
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

    // 块内缺少 STATUS 行或其值未知：status 仍为 None，整体视为畸形块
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

/// 判断大写键名是否为状态块协议的已知键（用于判定 QUESTIONS 段结束）。
///
/// @author chiangyang
fn is_known_key(k: &str) -> bool {
    matches!(
        k,
        "STATUS" | "SUMMARY" | "QUESTIONS" | "TASK" | "OUTPUTS" | "FINDINGS"
    )
}

/// 未找到状态块时用于"按产物存在性兜底"的判定辅助：提取最后一条消息里的正文（去掉块）。
///
/// @author chiangyang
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
