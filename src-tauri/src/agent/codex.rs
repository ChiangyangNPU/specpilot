//! OpenAI Codex CLI（`codex exec --json`）事件行 → `AgentEvent`
//! 同时支持 0.180 的两套事件命名：`msg.type` 与 `item.*`（02-design 4.3.4，VA-5 待录制夹具确认）。
//!
//! @author chiangyang

use serde_json::Value;

use super::event::*;
use super::login::is_auth_error;

/// codex 解析状态：当前无需跨行状态，保留以统一 `Parser` 的分派与各解析器签名。
///
/// @author chiangyang
#[derive(Debug, Default)]
pub struct CodexParseState;

impl CodexParseState {
    /// 创建空状态。
    ///
    /// @author chiangyang
    pub fn new() -> Self {
        Self
    }
}

/// `crate::redact::redact` 的薄包装，供解析器内统一调用。
///
/// @author chiangyang
fn redact_text(s: &str) -> String {
    crate::redact::redact(s)
}

/// codex 的变更类型字串 → `FileOp`（大小写不敏感）：add / create 系为新增，delete / remove 系为删除，其余为修改。
///
/// @author chiangyang
fn parse_op(s: &str) -> FileOp {
    match s.to_ascii_lowercase().as_str() {
        "add" | "create" | "created" | "added" => FileOp::Add,
        "delete" | "remove" | "deleted" => FileOp::Delete,
        _ => FileOp::Update,
    }
}

/// 把 `command` 字段统一成字符串：字符串原样返回，数组（argv 形式）用空格连接，其他类型返回空串。
///
/// @author chiangyang
fn command_to_string(v: &Value) -> String {
    if let Some(s) = v.as_str() {
        return s.to_string();
    }
    if let Some(arr) = v.as_array() {
        return arr
            .iter()
            .filter_map(|x| x.as_str())
            .collect::<Vec<_>>()
            .join(" ");
    }
    String::new()
}

/// 构造终止性错误事件：消息命中鉴权模式时用 `AGENT_NOT_LOGGED_IN`，否则 `AGENT_TURN_FAILED`。
///
/// @author chiangyang
fn error_event(message: &str) -> AgentEvent {
    let code = if is_auth_error(message) {
        "AGENT_NOT_LOGGED_IN"
    } else {
        "AGENT_TURN_FAILED"
    };
    AgentEvent::Error {
        code: code.to_string(),
        message: scrub(message, ERROR_MAX_BYTES),
        fatal: true,
    }
}

/// 从 `changes` 字段提取文件变更：对象形式以键为路径，数组形式取各项的 `path`；
/// 类型字段兼容 `type` / `kind`，缺失按 update 处理。每个变更一条 `FileChange`，共用传入的 `call_id`。
///
/// @author chiangyang
fn file_changes_from_item(item: &Value, call_id: Option<String>) -> Vec<AgentEvent> {
    let mut out = Vec::new();
    let Some(changes) = item.get("changes") else {
        return out;
    };
    if let Some(map) = changes.as_object() {
        for (path, info) in map {
            let op = parse_op(
                info.get("type")
                    .or_else(|| info.get("kind"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("update"),
            );
            let diff = info
                .get("diff")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
            out.push(AgentEvent::FileChange {
                call_id: call_id.clone(),
                path: path.clone(),
                op,
                diff,
            });
        }
    } else if let Some(arr) = changes.as_array() {
        for info in arr {
            let path = info.get("path").and_then(|v| v.as_str()).unwrap_or("");
            if path.is_empty() {
                continue;
            }
            let op = parse_op(
                info.get("type")
                    .or_else(|| info.get("kind"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("update"),
            );
            let diff = info
                .get("diff")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
            out.push(AgentEvent::FileChange {
                call_id: call_id.clone(),
                path: path.to_string(),
                op,
                diff,
            });
        }
    }
    out
}

/// 处理 `msg` 形式的事件（载荷在 `msg` 对象内或平铺在顶层）：按 `type` 映射为 `AgentEvent`。
/// 噪声事件（token_count / task_started / task_complete）返回空，未知类型降级为 `Unknown`。
///
/// @author chiangyang
fn handle_msg(msg: &Value) -> Vec<AgentEvent> {
    let ty = msg.get("type").and_then(|v| v.as_str()).unwrap_or("");
    match ty {
        "thread.started" => vec![AgentEvent::SessionStarted {
            session_id: msg
                .get("thread_id")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string(),
            model: msg
                .get("model")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string()),
        }],
        "agent_message" => {
            let text = msg.get("message").and_then(|v| v.as_str()).unwrap_or("");
            vec![AgentEvent::TextDelta {
                text: redact_text(text),
                kind: TextKind::Text,
            }]
        }
        "agent_reasoning" => {
            let text = msg.get("text").and_then(|v| v.as_str()).unwrap_or("");
            vec![AgentEvent::TextDelta {
                text: redact_text(text),
                kind: TextKind::Reasoning,
            }]
        }
        "exec_command_begin" => {
            let call_id = msg
                .get("call_id")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let target = command_to_string(msg.get("command").unwrap_or(&Value::Null));
            let detail = msg
                .get("cwd")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
            vec![AgentEvent::ToolCallStart {
                call_id,
                tool: ToolKind::Command,
                target: redact_text(&target),
                detail,
            }]
        }
        "exec_command_end" => {
            let call_id = msg
                .get("call_id")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let exit_code = msg
                .get("exit_code")
                .and_then(|v| v.as_i64())
                .map(|n| n as i32);
            let status = msg.get("status").and_then(|v| v.as_str()).unwrap_or("");
            let ok = status.eq_ignore_ascii_case("completed") && exit_code == Some(0);
            let output = msg
                .get("aggregated_output")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string())
                .or_else(|| {
                    let stdout = msg.get("stdout").and_then(|v| v.as_str()).unwrap_or("");
                    let stderr = msg.get("stderr").and_then(|v| v.as_str()).unwrap_or("");
                    if stdout.is_empty() && stderr.is_empty() {
                        None
                    } else {
                        Some(format!("{stdout}{stderr}"))
                    }
                })
                .map(|s| scrub(&s, OUTPUT_MAX_BYTES));
            vec![AgentEvent::ToolCallEnd {
                call_id,
                ok,
                exit_code,
                output,
            }]
        }
        "patch_apply_begin" | "patch_apply_end" => {
            let mut out = file_changes_from_item(
                msg,
                msg.get("call_id")
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_string()),
            );
            if ty == "patch_apply_end" {
                let ok = msg.get("success").and_then(|v| v.as_bool()).unwrap_or(true);
                out.push(AgentEvent::ToolCallEnd {
                    call_id: msg
                        .get("call_id")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string(),
                    ok,
                    exit_code: None,
                    output: None,
                });
            }
            out
        }
        "turn.failed" => {
            let message = msg
                .pointer("/error/message")
                .and_then(|v| v.as_str())
                .or_else(|| msg.get("message").and_then(|v| v.as_str()))
                .unwrap_or("turn failed");
            vec![error_event(message)]
        }
        "token_count" | "task_started" | "task_complete" => Vec::new(),
        _ => vec![AgentEvent::Unknown {
            raw: scrub(&msg.to_string(), UNKNOWN_MAX_BYTES),
        }],
    }
}

/// 处理 `item.*` 形式的事件：`ev_type` 为顶层类型（`item.started` / `item.completed` 等），
/// 同一 `command_execution` 在 started 时发射 `ToolCallStart`，其余发射 `ToolCallEnd`；
/// 未识别的 item 类型返回空。
///
/// @author chiangyang
fn handle_item(ev_type: &str, item: &Value, root: &Value) -> Vec<AgentEvent> {
    let item_type = item.get("type").and_then(|v| v.as_str()).unwrap_or("");
    match item_type {
        "agent_message" => {
            let text = item
                .get("text")
                .and_then(|v| v.as_str())
                .or_else(|| item.get("message").and_then(|v| v.as_str()))
                .unwrap_or("");
            vec![AgentEvent::TextDelta {
                text: redact_text(text),
                kind: TextKind::Text,
            }]
        }
        "reasoning" => {
            let text = item.get("text").and_then(|v| v.as_str()).unwrap_or("");
            vec![AgentEvent::TextDelta {
                text: redact_text(text),
                kind: TextKind::Reasoning,
            }]
        }
        "command_execution" => {
            let call_id = item
                .get("id")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            if ev_type == "item.started" {
                let target = command_to_string(item.get("command").unwrap_or(&Value::Null));
                vec![AgentEvent::ToolCallStart {
                    call_id,
                    tool: ToolKind::Command,
                    target: redact_text(&target),
                    detail: item
                        .get("cwd")
                        .and_then(|v| v.as_str())
                        .map(|s| s.to_string()),
                }]
            } else {
                let exit_code = item
                    .get("exit_code")
                    .and_then(|v| v.as_i64())
                    .map(|n| n as i32);
                let status = item.get("status").and_then(|v| v.as_str()).unwrap_or("");
                let ok = status.eq_ignore_ascii_case("completed") && exit_code == Some(0);
                let output = item
                    .get("aggregated_output")
                    .and_then(|v| v.as_str())
                    .map(|s| scrub(s, OUTPUT_MAX_BYTES));
                vec![AgentEvent::ToolCallEnd {
                    call_id,
                    ok,
                    exit_code,
                    output,
                }]
            }
        }
        "file_change" => file_changes_from_item(
            item,
            item.get("id")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string()),
        ),
        _ => {
            let _ = root;
            Vec::new()
        }
    }
}

/// 解析一行 `codex exec --json` 的 JSONL 输出。
///
/// @author chiangyang
pub fn parse_line(line: &str, _state: &mut CodexParseState) -> Vec<AgentEvent> {
    let trimmed = line.trim();
    if trimmed.is_empty() {
        return Vec::new();
    }
    let Ok(v) = serde_json::from_str::<Value>(trimmed) else {
        return vec![AgentEvent::Unknown {
            raw: scrub(trimmed, UNKNOWN_MAX_BYTES),
        }];
    };

    // 形式一：`{"msg": {...}}`，事件类型与载荷都在 msg 内
    if let Some(msg) = v.get("msg") {
        if msg.is_object() {
            return handle_msg(msg);
        }
    }

    let top_type = v.get("type").and_then(|x| x.as_str()).unwrap_or("");
    // codex 0.180 exec --json 的回合起止标记：不作为事件（完成态由进程退出收口）
    if matches!(top_type, "turn.started" | "turn.completed") {
        return Vec::new();
    }
    if top_type == "error" {
        let message = v
            .get("message")
            .and_then(|x| x.as_str())
            .or_else(|| v.pointer("/error/message").and_then(|x| x.as_str()))
            .unwrap_or("error");
        return vec![error_event(message)];
    }
    // 形式二：`{"type": "item.*", "item": {...}}`，item 的起止由顶层 type 区分
    if let Some(item) = v.get("item") {
        return handle_item(top_type, item, &v);
    }
    if top_type == "turn.failed" {
        return handle_msg(&v);
    }
    if let Some(mt) = v.get("type").and_then(|x| x.as_str()) {
        // 顶层 msg 形式（字段平铺）
        if matches!(
            mt,
            "thread.started"
                | "agent_message"
                | "agent_reasoning"
                | "exec_command_begin"
                | "exec_command_end"
                | "patch_apply_begin"
                | "patch_apply_end"
                | "token_count"
                | "task_started"
                | "task_complete"
        ) {
            return handle_msg(&v);
        }
    }
    vec![AgentEvent::Unknown {
        raw: scrub(trimmed, UNKNOWN_MAX_BYTES),
    }]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(v: Value) -> Vec<AgentEvent> {
        let mut st = CodexParseState::new();
        parse_line(&v.to_string(), &mut st)
    }

    #[test]
    fn msg_style_thread_and_message_and_reasoning() {
        let ev = p(serde_json::json!({"msg": {"type": "thread.started", "thread_id": "t-1"}}));
        assert!(
            matches!(&ev[0], AgentEvent::SessionStarted { session_id, .. } if session_id == "t-1")
        );
        let ev = p(serde_json::json!({"msg": {"type": "agent_message", "message": "hello"}}));
        assert!(
            matches!(&ev[0], AgentEvent::TextDelta { text, kind: TextKind::Text } if text == "hello")
        );
        let ev = p(serde_json::json!({"msg": {"type": "agent_reasoning", "text": "thinking"}}));
        assert!(matches!(
            &ev[0],
            AgentEvent::TextDelta {
                kind: TextKind::Reasoning,
                ..
            }
        ));
    }

    #[test]
    fn msg_style_exec_command_begin_end() {
        let ev = p(
            serde_json::json!({"msg": {"type": "exec_command_begin", "call_id": "c1", "command": ["cargo", "test"], "cwd": "/work"}}),
        );
        assert!(
            matches!(&ev[0], AgentEvent::ToolCallStart { call_id, tool: ToolKind::Command, target, detail } if call_id == "c1" && target == "cargo test" && detail.as_deref() == Some("/work"))
        );
        let ev = p(
            serde_json::json!({"msg": {"type": "exec_command_end", "call_id": "c1", "exit_code": 1, "status": "completed", "aggregated_output": "fail"}}),
        );
        assert!(matches!(
            &ev[0],
            AgentEvent::ToolCallEnd {
                ok: false,
                exit_code: Some(1),
                ..
            }
        ));
        let ev = p(
            serde_json::json!({"msg": {"type": "exec_command_end", "call_id": "c1", "exit_code": 0, "status": "Completed", "aggregated_output": "ok"}}),
        );
        assert!(matches!(
            &ev[0],
            AgentEvent::ToolCallEnd {
                ok: true,
                exit_code: Some(0),
                ..
            }
        ));
    }

    #[test]
    fn item_style_events() {
        let ev = p(
            serde_json::json!({"type": "item.completed", "item": {"id": "i1", "type": "agent_message", "text": "done"}}),
        );
        assert!(matches!(&ev[0], AgentEvent::TextDelta { text, .. } if text == "done"));
        let ev = p(
            serde_json::json!({"type": "item.started", "item": {"id": "i2", "type": "command_execution", "command": "ls -la"}}),
        );
        assert!(
            matches!(&ev[0], AgentEvent::ToolCallStart { call_id, target, .. } if call_id == "i2" && target == "ls -la")
        );
        let ev = p(
            serde_json::json!({"type": "item.completed", "item": {"id": "i2", "type": "command_execution", "exit_code": 0, "status": "completed", "aggregated_output": "a\nb"}}),
        );
        assert!(matches!(&ev[0], AgentEvent::ToolCallEnd { ok: true, .. }));

        let ev = p(
            serde_json::json!({"type": "item.completed", "item": {"id": "i3", "type": "file_change", "changes": {"src/a.rs": {"type": "update", "diff": "+x"}}}}),
        );
        assert!(
            matches!(&ev[0], AgentEvent::FileChange { path, op: FileOp::Update, .. } if path == "src/a.rs")
        );
    }

    #[test]
    fn patch_and_error_and_noise_and_unknown() {
        let ev = p(
            serde_json::json!({"msg": {"type": "patch_apply_end", "call_id": "p1", "changes": {"a.txt": {"type": "add"}}, "success": true}}),
        );
        assert_eq!(ev.len(), 2);
        assert!(matches!(
            &ev[0],
            AgentEvent::FileChange {
                op: FileOp::Add,
                ..
            }
        ));
        assert!(matches!(&ev[1], AgentEvent::ToolCallEnd { ok: true, .. }));

        let ev = p(
            serde_json::json!({"msg": {"type": "turn.failed", "error": {"message": "Not logged in"}}}),
        );
        assert!(
            matches!(&ev[0], AgentEvent::Error { code, fatal: true, .. } if code == "AGENT_NOT_LOGGED_IN")
        );

        let ev = p(serde_json::json!({"msg": {"type": "token_count", "x": 1}}));
        assert!(ev.is_empty(), "token_count 等噪声事件不发射");

        let ev = p(serde_json::json!({"type": "error", "message": "boom"}));
        assert!(matches!(&ev[0], AgentEvent::Error { code, .. } if code == "AGENT_TURN_FAILED"));

        // codex 0.180 的 turn.started / turn.completed 回合标记不发射事件
        assert!(p(serde_json::json!({"type": "turn.started"})).is_empty());
        assert!(p(serde_json::json!({"type": "turn.completed", "usage": {}})).is_empty());

        let mut st = CodexParseState::new();
        let ev = parse_line("not json", &mut st);
        assert!(matches!(&ev[0], AgentEvent::Unknown { .. }));
        let ev = parse_line(&serde_json::json!({"foo": 1}).to_string(), &mut st);
        assert!(matches!(&ev[0], AgentEvent::Unknown { .. }));
    }
}
