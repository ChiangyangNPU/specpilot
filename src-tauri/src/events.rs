//! 统一事件发射：事件名常量（对齐 02-design §9.3 全表）与带 seq / run_id 的发射封装。

use serde::Serialize;
use serde_json::{json, Value};
use tauri::{AppHandle, Emitter};

pub const AGENT_EVENT: &str = "agent://event";
pub const RUN_UPDATED: &str = "run://updated";
pub const RUN_STAGE: &str = "run://stage";
pub const GATE_RESULT: &str = "gate://result";
pub const COMMAND_OUTPUT: &str = "command://output";
pub const COMMAND_FINISHED: &str = "command://finished";
pub const CHECKPOINT_PENDING: &str = "checkpoint://pending";
pub const CLARIFY_PENDING: &str = "clarify://pending";
pub const SKILL_STATUS: &str = "skill://status";
pub const WORKSPACE_CHANGED: &str = "workspace://changed";
pub const GIT_CHANGED: &str = "git://changed";
pub const TERMINAL_OUTPUT: &str = "terminal://output";
pub const TERMINAL_CLOSED: &str = "terminal://closed";
pub const APP_ERROR: &str = "app://error";

/// 设计 9.3 全表（顺序与文档一致；单测据此校验常量同步）。
pub const ALL: &[&str] = &[
    AGENT_EVENT,
    RUN_UPDATED,
    RUN_STAGE,
    GATE_RESULT,
    COMMAND_OUTPUT,
    COMMAND_FINISHED,
    CHECKPOINT_PENDING,
    CLARIFY_PENDING,
    SKILL_STATUS,
    WORKSPACE_CHANGED,
    GIT_CHANGED,
    TERMINAL_OUTPUT,
    TERMINAL_CLOSED,
    APP_ERROR,
];

/// 为对象载荷补充 `runId`（若提供且尚未自带），返回新载荷。
pub fn with_run_id(payload: Value, run_id: Option<&str>) -> Value {
    match (run_id, payload) {
        (Some(rid), Value::Object(mut map)) => {
            map.entry("runId".to_string())
                .or_insert_with(|| Value::String(rid.to_string()));
            Value::Object(map)
        }
        (_, other) => other,
    }
}

/// 运行相关事件统一发射：对象载荷自动带 `runId`；发射失败仅忽略（前端未就绪等）。
pub fn emit_run<T: Serialize>(
    app: &AppHandle,
    name: &str,
    run_id: Option<&str>,
    payload: T,
) -> bool {
    let value = with_run_id(serde_json::to_value(payload).unwrap_or(Value::Null), run_id);
    app.emit(name, value).is_ok()
}

/// 发射 `agent://event`：载荷 `{sessionKey, seq, event}`，seq 由调用方按会话递增。
pub fn emit_agent<T: Serialize>(app: &AppHandle, session_key: &str, seq: u64, event: &T) -> bool {
    app.emit(
        AGENT_EVENT,
        json!({ "sessionKey": session_key, "seq": seq, "event": event }),
    )
    .is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_match_design_9_3_table() {
        let expected = [
            "agent://event",
            "run://updated",
            "run://stage",
            "gate://result",
            "command://output",
            "command://finished",
            "checkpoint://pending",
            "clarify://pending",
            "skill://status",
            "workspace://changed",
            "git://changed",
            "terminal://output",
            "terminal://closed",
            "app://error",
        ];
        assert_eq!(ALL, expected);
        assert_eq!(
            ALL.iter().collect::<std::collections::BTreeSet<_>>().len(),
            expected.len()
        );
    }

    #[test]
    fn with_run_id_injects_only_when_absent() {
        let v = with_run_id(json!({"status": "running"}), Some("r-1"));
        assert_eq!(v["runId"], "r-1");
        let custom = with_run_id(json!({"runId": "own"}), Some("r-1"));
        assert_eq!(custom["runId"], "own");
        let untouched = with_run_id(json!({"x": 1}), None);
        assert!(untouched.get("runId").is_none());
        let scalar = with_run_id(json!("plain"), Some("r-1"));
        assert_eq!(scalar, json!("plain"));
    }
}
