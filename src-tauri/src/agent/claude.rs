//! Claude Code（`claude -p --output-format stream-json --include-partial-messages`）
//! 事件行 → `AgentEvent` 逐字段映射（02-design 4.3.3）。
//!
//! @author chiangyang

use serde_json::Value;

use super::event::*;
use super::login::is_auth_error;

/// 解析状态：`--include-partial-messages` 开启后，已由 delta 发射过的文本块不再重复发射。
///
/// @author chiangyang
#[derive(Debug, Default)]
pub struct ClaudeParseState {
    /// 当前回合是否已由 `stream_event` 的 `text_delta` 发射过文本；收到 `result` 时复位。
    saw_delta: bool,
}

impl ClaudeParseState {
    /// 创建初始状态（`saw_delta = false`）。
    ///
    /// @author chiangyang
    pub fn new() -> Self {
        Self::default()
    }
}

/// Claude 工具名 → `ToolKind`：Read 为读文件，Edit / Write 系列为写文件，Bash / PowerShell 为命令，其余归其他。
///
/// @author chiangyang
fn map_tool(name: &str) -> ToolKind {
    match name {
        "Read" => ToolKind::ReadFile,
        "Edit" | "Write" | "MultiEdit" | "NotebookEdit" => ToolKind::WriteFile,
        "Bash" | "PowerShell" => ToolKind::Command,
        _ => ToolKind::Other,
    }
}

/// 是否为会产生文件变更的工具（Edit / Write / MultiEdit / NotebookEdit），决定是否发射 `FileChange`。
///
/// @author chiangyang
fn is_file_tool(name: &str) -> bool {
    matches!(name, "Edit" | "Write" | "MultiEdit" | "NotebookEdit")
}

/// 从工具输出里的 `Exit code N` 文本提取退出码；找不到或其后非数字时返回 `None`。
///
/// @author chiangyang
fn exit_code_from_text(text: &str) -> Option<i32> {
    let idx = text.find("Exit code ")?;
    let rest = &text[idx + "Exit code ".len()..];
    let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
    digits.parse().ok()
}

/// 取 `tool_result` 块的文本内容：`content` 为字符串直接返回，为数组则用换行拼接各子块的 `text`。
///
/// @author chiangyang
fn tool_result_text(block: &Value) -> Option<String> {
    let content = block.get("content")?;
    if let Some(s) = content.as_str() {
        return Some(s.to_string());
    }
    if let Some(arr) = content.as_array() {
        let parts: Vec<String> = arr
            .iter()
            .filter_map(|b| {
                b.get("text")
                    .and_then(|t| t.as_str())
                    .map(|s| s.to_string())
            })
            .collect();
        return Some(parts.join("\n"));
    }
    None
}

/// 处理 `assistant` 消息：`text` 块在尚未收到 delta 时发射一次 `TextDelta`（去重）；
/// `tool_use` 块发射 `ToolCallStart`，文件工具额外在其之前发射 `FileChange`。事件追加到 `out`。
///
/// @author chiangyang
fn handle_assistant(msg: &Value, state: &mut ClaudeParseState, out: &mut Vec<AgentEvent>) {
    let Some(content) = msg.pointer("/message/content").and_then(|c| c.as_array()) else {
        return;
    };
    for block in content {
        let btype = block.get("type").and_then(|t| t.as_str()).unwrap_or("");
        match btype {
            "text" => {
                if let Some(text) = block.get("text").and_then(|t| t.as_str()) {
                    // 整块 text 与 stream_event 的 delta 是同一内容的两种形态：已发过 delta 就跳过，避免重复
                    if !state.saw_delta {
                        out.push(AgentEvent::TextDelta {
                            text: redact_text(text),
                            kind: TextKind::Text,
                        });
                    }
                }
            }
            "tool_use" => {
                let name = block
                    .get("name")
                    .and_then(|v| v.as_str())
                    .unwrap_or("unknown");
                let call_id = block
                    .get("id")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                let input = block.get("input").cloned().unwrap_or(Value::Null);
                let target = if name == "Bash" {
                    input
                        .get("command")
                        .and_then(|v| v.as_str())
                        .unwrap_or(name)
                        .to_string()
                } else if is_file_tool(name) {
                    input
                        .get("file_path")
                        .and_then(|v| v.as_str())
                        .unwrap_or(name)
                        .to_string()
                } else {
                    name.to_string()
                };
                let detail = input
                    .get("description")
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_string());

                if is_file_tool(name) {
                    let path = input
                        .get("file_path")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string();
                    // Write 不带 old_string 即整文件新建 → Add；带 old_string 的 Write 与 Edit 都算 Update
                    let op = if name == "Write" && input.get("old_string").is_none() {
                        FileOp::Add
                    } else {
                        FileOp::Update
                    };
                    let diff = match (
                        input.get("old_string").and_then(|v| v.as_str()),
                        input.get("new_string").and_then(|v| v.as_str()),
                    ) {
                        (Some(old), Some(new)) => Some(format!("- {old}\n+ {new}")),
                        _ => None,
                    };
                    out.push(AgentEvent::FileChange {
                        call_id: Some(call_id.clone()),
                        path,
                        op,
                        diff,
                    });
                }
                out.push(AgentEvent::ToolCallStart {
                    call_id,
                    tool: map_tool(name),
                    target: redact_text(&target),
                    detail,
                });
            }
            _ => {}
        }
    }
}

/// 处理 `user` 消息中的 `tool_result` 块：发射 `ToolCallEnd`（`is_error` 决定 `ok`，输出脱敏截断，
/// 并尽量从输出文本解析退出码）。其余块忽略，事件追加到 `out`。
///
/// @author chiangyang
fn handle_user(msg: &Value, out: &mut Vec<AgentEvent>) {
    let Some(content) = msg.pointer("/message/content").and_then(|c| c.as_array()) else {
        return;
    };
    for block in content {
        if block.get("type").and_then(|t| t.as_str()) != Some("tool_result") {
            continue;
        }
        let call_id = block
            .get("tool_use_id")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let is_error = block
            .get("is_error")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        let text = tool_result_text(block).unwrap_or_default();
        let exit_code = exit_code_from_text(&text);
        out.push(AgentEvent::ToolCallEnd {
            call_id,
            ok: !is_error,
            exit_code,
            output: if text.is_empty() {
                None
            } else {
                Some(scrub(&text, OUTPUT_MAX_BYTES))
            },
        });
    }
}

/// `crate::redact::redact` 的薄包装，供解析器内统一调用。
///
/// @author chiangyang
fn redact_text(s: &str) -> String {
    crate::redact::redact(s)
}

/// 解析一行 JSONL；无法识别 / 解析失败降级为 `Unknown`（原文截断）。
///
/// @author chiangyang
pub fn parse_line(line: &str, state: &mut ClaudeParseState) -> Vec<AgentEvent> {
    let trimmed = line.trim();
    if trimmed.is_empty() {
        return Vec::new();
    }
    let value: Value = match serde_json::from_str(trimmed) {
        Ok(v) => v,
        Err(_) => {
            return vec![AgentEvent::Unknown {
                raw: scrub(trimmed, UNKNOWN_MAX_BYTES),
            }]
        }
    };
    let ty = value.get("type").and_then(|v| v.as_str()).unwrap_or("");
    match ty {
        "system" => {
            if value.get("subtype").and_then(|v| v.as_str()) == Some("init") {
                vec![AgentEvent::SessionStarted {
                    session_id: value
                        .get("session_id")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string(),
                    model: value
                        .get("model")
                        .and_then(|v| v.as_str())
                        .map(|s| s.to_string()),
                }]
            } else {
                vec![AgentEvent::Unknown {
                    raw: scrub(trimmed, UNKNOWN_MAX_BYTES),
                }]
            }
        }
        "stream_event" => {
            let delta = value
                .pointer("/event/delta")
                .cloned()
                .unwrap_or(Value::Null);
            if delta.get("type").and_then(|v| v.as_str()) == Some("text_delta") {
                state.saw_delta = true;
                vec![AgentEvent::TextDelta {
                    text: redact_text(delta.get("text").and_then(|v| v.as_str()).unwrap_or("")),
                    kind: TextKind::Text,
                }]
            } else {
                // 其他流事件（内容块起止等）不发射
                Vec::new()
            }
        }
        "assistant" => {
            let mut out = Vec::new();
            handle_assistant(&value, state, &mut out);
            out
        }
        "user" => {
            let mut out = Vec::new();
            handle_user(&value, &mut out);
            out
        }
        "result" => {
            let subtype = value.get("subtype").and_then(|v| v.as_str()).unwrap_or("");
            let result_text = value.get("result").and_then(|v| v.as_str()).unwrap_or("");
            let is_error = value
                .get("is_error")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            state.saw_delta = false;
            // 真实 CLI 在未登录时也会输出 subtype=success 但 is_error=true、
            // result 为 "Not logged in · Please run /login"，不能按 Completed 处理
            let success = subtype == "success" && !is_error && !is_auth_error(result_text);
            if success {
                let final_text = value
                    .get("result")
                    .and_then(|v| v.as_str())
                    .map(redact_text);
                vec![AgentEvent::Completed {
                    session_id: value
                        .get("session_id")
                        .and_then(|v| v.as_str())
                        .map(|s| s.to_string()),
                    final_text,
                    turns: value
                        .get("num_turns")
                        .and_then(|v| v.as_u64())
                        .map(|n| n as u32),
                    cost_usd: value.get("total_cost_usd").and_then(|v| v.as_f64()),
                }]
            } else {
                let hay = format!(
                    "{subtype} {result_text} {}",
                    if is_error { "is_error" } else { "" }
                );
                let code = if is_auth_error(&hay) {
                    "AGENT_NOT_LOGGED_IN"
                } else {
                    "AGENT_TURN_FAILED"
                };
                vec![AgentEvent::Error {
                    code: code.to_string(),
                    message: scrub(&format!("{subtype}: {result_text}"), ERROR_MAX_BYTES),
                    fatal: true,
                }]
            }
        }
        _ => {
            let _ = is_error_unused();
            vec![AgentEvent::Unknown {
                raw: scrub(trimmed, UNKNOWN_MAX_BYTES),
            }]
        }
    }
}

/// 恒返回 `true` 的占位函数：`parse_line` 的兜底分支调用后丢弃结果，保留以维持现有分支结构。
///
/// @author chiangyang
fn is_error_unused() -> bool {
    true
}

/// 回合结束时的退出码映射（4.3.5 优先级表）：
/// 返回 `None` 表示不再追加终止事件；`Some(event)` 表示追加。
///
/// @author chiangyang
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExitOutcome {
    /// 不追加终止事件（用户已停止 / 已发射过错误 / 正常完成）。
    None,
    /// 追加一条终止性错误：`code` 为 `TIMEOUT` / `AGENT_NOT_FOUND` / `AGENT_NOT_LOGGED_IN` /
    /// `AGENT_FAILED` 之一，`fatal` 表示是否终止回合。
    Error { code: &'static str, fatal: bool },
}

/// 按 4.3.5 优先级表把回合收口信息映射为 `ExitOutcome`。
/// `exit_code` 为进程退出码，其余 bool 参数是进程生命周期里累积的标记（stopped / had_error /
/// had_completed / timed_out / not_found），`stderr` 仅用于在非零退出时兜底识别鉴权错误。
///
/// @author chiangyang
pub fn map_exit(
    exit_code: i32,
    stopped: bool,
    had_error: bool,
    had_completed: bool,
    timed_out: bool,
    not_found: bool,
    stderr: &str,
) -> ExitOutcome {
    if stopped {
        return ExitOutcome::None;
    }
    if had_error {
        return ExitOutcome::None;
    }
    if timed_out {
        return ExitOutcome::Error {
            code: "TIMEOUT",
            fatal: true,
        };
    }
    if not_found {
        return ExitOutcome::Error {
            code: "AGENT_NOT_FOUND",
            fatal: true,
        };
    }
    if exit_code == 0 && had_completed {
        return ExitOutcome::None;
    }
    if exit_code == 0 {
        return ExitOutcome::Error {
            code: "AGENT_FAILED",
            fatal: true,
        };
    }
    if is_auth_error(stderr) {
        return ExitOutcome::Error {
            code: "AGENT_NOT_LOGGED_IN",
            fatal: true,
        };
    }
    ExitOutcome::Error {
        code: "AGENT_FAILED",
        fatal: true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(v: Value) -> String {
        v.to_string()
    }

    #[test]
    fn system_init_maps_to_session_started() {
        let mut st = ClaudeParseState::new();
        let ev = parse_line(
            &line(serde_json::json!({
                "type": "system", "subtype": "init", "session_id": "s-1", "model": "claude-x"
            })),
            &mut st,
        );
        assert_eq!(ev.len(), 1);
        assert!(
            matches!(&ev[0], AgentEvent::SessionStarted { session_id, model } if session_id == "s-1" && model.as_deref() == Some("claude-x"))
        );
    }

    #[test]
    fn assistant_text_and_delta_dedup() {
        let mut st = ClaudeParseState::new();
        // 先到 assistant text（无 partial）→ 发射
        let ev = parse_line(
            &line(serde_json::json!({
                "type": "assistant", "message": {"content": [{"type": "text", "text": "hi"}]}
            })),
            &mut st,
        );
        assert!(
            matches!(&ev[0], AgentEvent::TextDelta { text, kind: TextKind::Text } if text == "hi")
        );

        // partial delta 到达 → 发射，之后 assistant text 不再重复
        let ev = parse_line(
            &line(serde_json::json!({
                "type": "stream_event", "event": {"delta": {"type": "text_delta", "text": "hello"}}
            })),
            &mut st,
        );
        assert!(matches!(&ev[0], AgentEvent::TextDelta { text, .. } if text == "hello"));
        let ev = parse_line(
            &line(serde_json::json!({
                "type": "assistant", "message": {"content": [{"type": "text", "text": "hello"}]}
            })),
            &mut st,
        );
        assert!(ev.is_empty(), "已由 delta 覆盖的文本块不应重复发射");
    }

    #[test]
    fn tool_use_and_file_change_and_tool_result() {
        let mut st = ClaudeParseState::new();
        let ev = parse_line(
            &line(serde_json::json!({
                "type": "assistant",
                "message": {"content": [{
                    "type": "tool_use", "id": "call-1", "name": "Edit",
                    "input": {"file_path": "src/a.rs", "old_string": "a", "new_string": "b"}
                }]}
            })),
            &mut st,
        );
        assert_eq!(ev.len(), 2);
        assert!(
            matches!(&ev[0], AgentEvent::FileChange { path, op: FileOp::Update, .. } if path == "src/a.rs")
        );
        assert!(
            matches!(&ev[1], AgentEvent::ToolCallStart { call_id, tool: ToolKind::WriteFile, .. } if call_id == "call-1")
        );

        let ev = parse_line(
            &line(serde_json::json!({
                "type": "user",
                "message": {"content": [{
                    "type": "tool_result", "tool_use_id": "call-1", "is_error": false,
                    "content": "done\nExit code 0"
                }]}
            })),
            &mut st,
        );
        assert_eq!(ev.len(), 1);
        assert!(
            matches!(&ev[0], AgentEvent::ToolCallEnd { call_id, ok: true, exit_code: Some(0), .. } if call_id == "call-1")
        );
    }

    #[test]
    fn bash_command_and_tool_result_exit_code() {
        let mut st = ClaudeParseState::new();
        let ev = parse_line(
            &line(serde_json::json!({
                "type": "assistant",
                "message": {"content": [{
                    "type": "tool_use", "id": "c2", "name": "Bash", "input": {"command": "cargo test", "description": "run tests"}
                }]}
            })),
            &mut st,
        );
        assert!(
            matches!(&ev[0], AgentEvent::ToolCallStart { tool: ToolKind::Command, target, detail, .. } if target == "cargo test" && detail.as_deref() == Some("run tests"))
        );

        let ev = parse_line(
            &line(serde_json::json!({
                "type": "user",
                "message": {"content": [{"type": "tool_result", "tool_use_id": "c2", "is_error": true, "content": "failed\nExit code 1"}]}
            })),
            &mut st,
        );
        assert!(matches!(
            &ev[0],
            AgentEvent::ToolCallEnd {
                ok: false,
                exit_code: Some(1),
                ..
            }
        ));
    }

    #[test]
    fn result_success_and_failure_and_auth() {
        let mut st = ClaudeParseState::new();
        let ev = parse_line(
            &line(serde_json::json!({
                "type": "result", "subtype": "success", "result": "all good", "num_turns": 3, "total_cost_usd": 0.01, "session_id": "s-1"
            })),
            &mut st,
        );
        assert!(
            matches!(&ev[0], AgentEvent::Completed { final_text: Some(t), turns: Some(3), .. } if t == "all good")
        );

        let ev = parse_line(
            &line(serde_json::json!({
                "type": "result", "subtype": "error_during_execution", "is_error": true, "result": "Not logged in. Please run login"
            })),
            &mut st,
        );
        assert!(
            matches!(&ev[0], AgentEvent::Error { code, fatal: true, .. } if code == "AGENT_NOT_LOGGED_IN")
        );

        let ev = parse_line(
            &line(serde_json::json!({
                "type": "result", "subtype": "error_max_turns", "is_error": true, "result": "max turns"
            })),
            &mut st,
        );
        assert!(matches!(&ev[0], AgentEvent::Error { code, .. } if code == "AGENT_TURN_FAILED"));

        // 真实 CLI 未登录：subtype=success 但 is_error=true，result 提示 Not logged in
        let ev = parse_line(
            &line(serde_json::json!({
                "type": "result", "subtype": "success", "is_error": true,
                "result": "Not logged in · Please run /login"
            })),
            &mut st,
        );
        assert!(
            matches!(&ev[0], AgentEvent::Error { code, fatal: true, .. } if code == "AGENT_NOT_LOGGED_IN")
        );
    }

    #[test]
    fn unknown_and_corrupt_lines_degrade_to_raw() {
        let mut st = ClaudeParseState::new();
        let ev = parse_line("{not json", &mut st);
        assert!(matches!(&ev[0], AgentEvent::Unknown { raw } if raw == "{not json"));
        let ev = parse_line(&line(serde_json::json!({"type": "weird", "x": 1})), &mut st);
        assert!(matches!(&ev[0], AgentEvent::Unknown { .. }));
    }

    #[test]
    fn map_exit_priority_table() {
        assert_eq!(
            map_exit(1, true, false, false, false, false, ""),
            ExitOutcome::None
        );
        assert_eq!(
            map_exit(2, false, true, false, false, false, "not logged in"),
            ExitOutcome::None
        );
        assert_eq!(
            map_exit(0, false, false, true, false, false, ""),
            ExitOutcome::None
        );
        assert_eq!(
            map_exit(0, false, false, false, false, false, ""),
            ExitOutcome::Error {
                code: "AGENT_FAILED",
                fatal: true
            }
        );
        assert_eq!(
            map_exit(0, false, false, false, true, false, ""),
            ExitOutcome::Error {
                code: "TIMEOUT",
                fatal: true
            }
        );
        assert_eq!(
            map_exit(127, false, false, false, false, true, ""),
            ExitOutcome::Error {
                code: "AGENT_NOT_FOUND",
                fatal: true
            }
        );
        assert_eq!(
            map_exit(
                1,
                false,
                false,
                false,
                false,
                false,
                "HTTP 401 unauthorized"
            ),
            ExitOutcome::Error {
                code: "AGENT_NOT_LOGGED_IN",
                fatal: true
            }
        );
        assert_eq!(
            map_exit(1, false, false, false, false, false, "boom"),
            ExitOutcome::Error {
                code: "AGENT_FAILED",
                fatal: true
            }
        );
    }
}
