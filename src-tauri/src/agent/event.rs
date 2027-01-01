//! 统一事件模型 `AgentEvent`（claude / codex 的差异在各自解析器内消化）。

use serde::{Deserialize, Serialize};

use crate::redact::redact;

pub const OUTPUT_MAX_BYTES: usize = 4096;
pub const UNKNOWN_MAX_BYTES: usize = 8192;
pub const ERROR_MAX_BYTES: usize = 2048;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TextKind {
    Text,
    Reasoning,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ToolKind {
    ReadFile,
    WriteFile,
    Command,
    Other,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FileOp {
    Add,
    Update,
    Delete,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum AgentEvent {
    SessionStarted {
        session_id: String,
        model: Option<String>,
    },
    TextDelta {
        text: String,
        kind: TextKind,
    },
    ToolCallStart {
        call_id: String,
        tool: ToolKind,
        target: String,
        detail: Option<String>,
    },
    ToolCallEnd {
        call_id: String,
        ok: bool,
        exit_code: Option<i32>,
        output: Option<String>,
    },
    FileChange {
        call_id: Option<String>,
        path: String,
        op: FileOp,
        diff: Option<String>,
    },
    Completed {
        session_id: Option<String>,
        final_text: Option<String>,
        turns: Option<u32>,
        cost_usd: Option<f64>,
    },
    Error {
        code: String,
        message: String,
        fatal: bool,
    },
    Stopped {
        reason: String,
    },
    Unknown {
        raw: String,
    },
}

/// 按 UTF-8 字符边界截断到 `max_bytes` 以内。
pub fn truncate_utf8(s: &str, max_bytes: usize) -> String {
    if s.len() <= max_bytes {
        return s.to_string();
    }
    let mut end = max_bytes;
    while end > 0 && !s.is_char_boundary(end) {
        end -= 1;
    }
    s[..end].to_string()
}

/// 脱敏 + 截断（工具输出、Unknown 原文、错误消息共用）。
pub fn scrub(s: &str, max_bytes: usize) -> String {
    truncate_utf8(&redact(s), max_bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn event_serializes_with_type_tag() {
        let e = AgentEvent::SessionStarted {
            session_id: "s1".into(),
            model: None,
        };
        let v = serde_json::to_value(&e).unwrap();
        assert_eq!(v["type"], "session_started");
        assert_eq!(v["session_id"], "s1");

        let e = AgentEvent::ToolCallStart {
            call_id: "c".into(),
            tool: ToolKind::Command,
            target: "ls".into(),
            detail: None,
        };
        assert_eq!(serde_json::to_value(&e).unwrap()["tool"], "command");
    }

    #[test]
    fn truncate_respects_utf8_boundaries() {
        let s = "中文中文";
        assert_eq!(truncate_utf8(s, 7), "中文");
        assert_eq!(truncate_utf8(s, 6), "中文");
        assert_eq!(truncate_utf8(s, 100), s);
    }

    #[test]
    fn scrub_redacts_and_truncates() {
        let out = scrub("token sk-ant-ABCDEFGH12345678 end", 10);
        assert!(out.len() <= 10);
        assert!(!out.contains("sk-ant-ABCDEFGH12345678"));
    }
}
