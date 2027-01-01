//! 统一事件模型 `AgentEvent`（claude / codex 的差异在各自解析器内消化）。
//!
//! @author chiangyang

use serde::{Deserialize, Serialize};

use crate::redact::redact;

/// 工具调用输出（`ToolCallEnd.output`）的截断上限（字节，按 UTF-8 字符边界截断）。
///
/// @author chiangyang
pub const OUTPUT_MAX_BYTES: usize = 4096;
/// `Unknown.raw` 的截断上限（字节）；比工具输出上限宽一倍以保留更多原文。
///
/// @author chiangyang
pub const UNKNOWN_MAX_BYTES: usize = 8192;
/// 错误消息（`Error.message`）的截断上限（字节）。
///
/// @author chiangyang
pub const ERROR_MAX_BYTES: usize = 2048;

/// 文本块类型：正文或推理（thinking）；序列化为 `text` / `reasoning`。
///
/// @author chiangyang
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TextKind {
    Text,
    Reasoning,
}

/// 工具调用的粗分类：读文件 / 写文件 / 命令 / 其他；各 CLI 的工具名由解析器映射而来。
///
/// @author chiangyang
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ToolKind {
    ReadFile,
    WriteFile,
    Command,
    /// 未能归类的工具；此时 `ToolCallStart.target` 为原始工具名。
    Other,
}

/// 文件变更操作：新增 / 修改 / 删除。
///
/// @author chiangyang
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FileOp {
    Add,
    Update,
    Delete,
}

/// 各 CLI 归一化后的事件；序列化时以 `type` 字段区分变体（snake_case），直接作为 `agent://event` 的载荷。
/// 一行 CLI 输出可产生 0..n 个事件；工具输出与错误消息在各解析器内脱敏并截断。
///
/// @author chiangyang
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum AgentEvent {
    /// 会话开始（CLI 回报会话 id 时）。
    SessionStarted {
        /// CLI 回报的会话 id，恢复会话时原样回传；CLI 未给出时为空串。
        session_id: String,
        /// 模型名；CLI 未回报（dsh 恒不回报）时为 `None`。
        model: Option<String>,
    },
    /// 增量文本：正文或推理。
    TextDelta {
        /// 本次增量的文本（已脱敏，不截断）。
        text: String,
        /// 正文（`Text`）还是推理（`Reasoning`）。
        kind: TextKind,
    },
    /// 工具调用开始。
    ToolCallStart {
        /// CLI 的工具调用 id，用于与 `ToolCallEnd` 配对；缺失时为空串。
        call_id: String,
        /// 工具分类。
        tool: ToolKind,
        /// 命令行 / 文件路径，其余工具为工具名（已脱敏）。
        target: String,
        /// 补充说明：命令的 description（claude / dsh）或 cwd（codex），CLI 未给出时为 `None`。
        detail: Option<String>,
    },
    /// 工具调用结束。
    ToolCallEnd {
        /// 对应 `ToolCallStart` 的调用 id。
        call_id: String,
        /// 是否成功：claude 看 `is_error`，codex / dsh 看 `status`（codex 另要求退出码为 0）。
        ok: bool,
        /// 命令退出码；非命令工具或 CLI 未回报时为 `None`。
        exit_code: Option<i32>,
        /// 工具输出（已脱敏并截断到 `OUTPUT_MAX_BYTES`）；无输出时为 `None`。
        output: Option<String>,
    },
    /// 文件变更；可能先于对应的 `ToolCallStart`（claude）或在成功的 `ToolCallEnd` 前补发（dsh）。
    FileChange {
        /// 关联的工具调用 id；CLI 未给出时为 `None`。
        call_id: Option<String>,
        /// 变更文件的路径。
        path: String,
        /// 操作类型。
        op: FileOp,
        /// 变更片段：claude Edit 给出 old/new 两行，codex 取 CLI 的 diff；整文件写入与 dsh 为 `None`。
        diff: Option<String>,
    },
    /// 回合正常完成。
    Completed {
        /// 结束时的会话 id；CLI 未给出时为 `None`。
        session_id: Option<String>,
        /// 最终回复全文；CLI 未给出时为 `None`。
        final_text: Option<String>,
        /// 本回合的对话轮数（claude 的 `num_turns`）；其他 CLI 为 `None`。
        turns: Option<u32>,
        /// 本回合费用（美元，claude 的 `total_cost_usd`）；其他 CLI 为 `None`。
        cost_usd: Option<f64>,
    },
    /// 回合失败。
    Error {
        /// 错误码：`AGENT_NOT_LOGGED_IN` / `AGENT_TURN_FAILED`（解析器）或 `TIMEOUT` /
        /// `AGENT_NOT_FOUND` / `AGENT_FAILED`（退出码映射，见 claude 的 `map_exit`）。
        code: String,
        /// 错误描述（已脱敏并截断到 `ERROR_MAX_BYTES`）。
        message: String,
        /// 是否终止回合（当前产生处均为 `true`）。
        fatal: bool,
    },
    /// 回合被停止（用户取消等）；由进程管理侧而非解析器产生。
    Stopped {
        /// 停止原因，如 `cancelled`。
        reason: String,
    },
    /// 无法识别或解析失败的原始行，保留原文供排查。
    Unknown {
        /// 原始行（已脱敏并截断到 `UNKNOWN_MAX_BYTES`）。
        raw: String,
    },
}

/// 按 UTF-8 字符边界截断到 `max_bytes` 以内。
///
/// @author chiangyang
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
///
/// @author chiangyang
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
