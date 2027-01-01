//! DeepSeek Harness（`dsh headless --json`）事件行 → `AgentEvent`。
//! 按行 JSON（dsh-headless README「机器可读输出」）：`session` 开头、`final` 收口，其间 `status` / `text` /
//! `thinking` / `tool_call` / `tool_result`；文本在步骤提交时整块到达（非逐 token）。轮次外失败只有
//! `error` 事件而没有 `final`；轮次内失败仍以 `final`（reason 非 completed）结束且进程退出 1。
//!
//! @author chiangyang

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use serde_json::Value;

use super::event::*;
use super::login::is_auth_error;

/// headless profile 默认禁用凭据存储、authorization 与 DeepSeek account，只用启动环境里的密钥；
/// 叠加此 patch 恢复后才能用 GUI / CC Switch 保存的登录（dsh-headless README「凭据」）。
///
/// @author chiangyang
pub const RESTORE_CREDENTIALS_PATCH: &str = "\
- id: credentials
  disabled: false
- id: authorization
  disabled: false
- id: deepseek-account
  disabled: false
";

/// headless 出厂默认供应商（`agent-default-model.provider`）。
///
/// @author chiangyang
const DEFAULT_PROVIDER: &str = "deepseek-official";

/// dsh 解析状态：登记进行中的文件类工具调用（路径 + 操作），供 `tool_result` 成功时补发 `FileChange`。
///
/// @author chiangyang
#[derive(Debug, Default)]
pub struct DshParseState {
    /// callId → (文件路径, 操作)：tool_result 成功时据此补发 FileChange
    file_calls: HashMap<String, (String, FileOp)>,
}

impl DshParseState {
    /// 创建空状态。
    ///
    /// @author chiangyang
    pub fn new() -> Self {
        Self::default()
    }
}

/// dsh 工具名 → `ToolKind`：read / glob / grep 系为读文件，write / edit / apply_patch 系为写文件，
/// bash / pwsh 为命令，其余归其他。
///
/// @author chiangyang
fn map_tool(name: &str) -> ToolKind {
    match name {
        "read" | "read_image" | "glob" | "grep" => ToolKind::ReadFile,
        "write" | "edit" | "apply_patch" | "str_replace_editor" => ToolKind::WriteFile,
        "bash" | "pwsh" => ToolKind::Command,
        _ => ToolKind::Other,
    }
}

/// 是否为会产生文件变更的工具（write / edit / apply_patch / str_replace_editor），决定是否登记并补发 `FileChange`。
///
/// @author chiangyang
fn is_file_tool(name: &str) -> bool {
    matches!(
        name,
        "write" | "edit" | "apply_patch" | "str_replace_editor"
    )
}

/// 取 JSON 对象的字符串字段；缺失或非字符串时返回 `None`。
///
/// @author chiangyang
fn str_field<'a>(v: &'a Value, key: &str) -> Option<&'a str> {
    v.get(key).and_then(|x| x.as_str())
}

/// `text` / `thinking` 事件的文本块 → 单个 `TextDelta`（已脱敏）；文本为空时不发射。
///
/// @author chiangyang
fn text_delta(v: &Value, kind: TextKind) -> Vec<AgentEvent> {
    match str_field(v, "text") {
        Some(t) if !t.is_empty() => vec![AgentEvent::TextDelta {
            text: crate::redact::redact(t),
            kind,
        }],
        _ => Vec::new(),
    }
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

/// `final.reason` 里的失败描述：兼容 `reason.message` / `reason.error.message` / `reason.code`，都没有时用 kind。
///
/// @author chiangyang
fn reason_text(reason: &Value) -> String {
    if let Some(m) = str_field(reason, "message") {
        return m.to_string();
    }
    if let Some(m) = reason.pointer("/error/message").and_then(|x| x.as_str()) {
        return m.to_string();
    }
    if let Some(c) = str_field(reason, "code") {
        return c.to_string();
    }
    str_field(reason, "kind")
        .unwrap_or("no terminal turn")
        .to_string()
}

/// 处理 `tool_call`：发射 `ToolCallStart`（命令以 command 为 target，文件工具以 file_path / path 为 target，
/// 其余为工具名），并把文件类调用登记到 `state.file_calls`。
///
/// @author chiangyang
fn handle_tool_call(v: &Value, state: &mut DshParseState) -> Vec<AgentEvent> {
    let name = str_field(v, "tool").unwrap_or("unknown");
    let call_id = str_field(v, "callId").unwrap_or("").to_string();
    let null = Value::Null;
    let input = v.get("input").unwrap_or(&null);
    let is_command = matches!(name, "bash" | "pwsh");
    let target = if is_command {
        input
            .get("command")
            .and_then(|x| x.as_str())
            .unwrap_or(name)
            .to_string()
    } else if is_file_tool(name) {
        input
            .get("file_path")
            .or_else(|| input.get("path"))
            .and_then(|x| x.as_str())
            .unwrap_or(name)
            .to_string()
    } else {
        name.to_string()
    };
    let detail = input
        .get("description")
        .and_then(|x| x.as_str())
        .map(|s| s.to_string());

    if is_file_tool(name) {
        let path = input
            .get("file_path")
            .or_else(|| input.get("path"))
            .and_then(|x| x.as_str())
            .unwrap_or("")
            .to_string();
        let op = if name == "write" {
            FileOp::Add
        } else {
            FileOp::Update
        };
        state.file_calls.insert(call_id.clone(), (path, op));
    }
    vec![AgentEvent::ToolCallStart {
        call_id,
        tool: map_tool(name),
        target: crate::redact::redact(&target),
        detail,
    }]
}

/// 处理 `tool_result`：发射 `ToolCallEnd`（`status == completed` 为成功；带 `error` 时把错误码追加到输出末尾），
/// 仅在成功时补发已登记的 `FileChange`，随后无论成败都清掉登记。
///
/// @author chiangyang
fn handle_tool_result(v: &Value, state: &mut DshParseState) -> Vec<AgentEvent> {
    let call_id = str_field(v, "callId").unwrap_or("").to_string();
    let ok = str_field(v, "status") == Some("completed");
    let mut output = str_field(v, "result").map(|s| s.to_string());
    // 带错误对象时把 code（或 name）以 [CODE] 形式追加到输出末尾，不让失败原因被吞掉
    if let Some(err) = v.get("error") {
        let tag = err
            .get("code")
            .or_else(|| err.get("name"))
            .and_then(|x| x.as_str())
            .unwrap_or("error");
        output = Some(match output {
            Some(o) => format!("{o}\n[{tag}]"),
            None => format!("[{tag}]"),
        });
    }
    let mut out = Vec::new();
    // 只有工具真正成功才记文件变更（沙箱拒绝 / 失败的写入不算）
    if ok {
        if let Some((path, op)) = state.file_calls.remove(&call_id) {
            out.push(AgentEvent::FileChange {
                call_id: Some(call_id.clone()),
                path,
                op,
                diff: None,
            });
        }
    } else {
        state.file_calls.remove(&call_id);
    }
    out.push(AgentEvent::ToolCallEnd {
        call_id,
        ok,
        exit_code: None,
        output: output.map(|s| scrub(&s, OUTPUT_MAX_BYTES)),
    });
    out
}

/// 处理 `final`：`reason.kind == completed` 发射 `Completed`（含 `text`），否则按 `reason` 构造终止性错误。
///
/// @author chiangyang
fn handle_final(v: &Value) -> Vec<AgentEvent> {
    let session_id = str_field(v, "sessionId").map(|s| s.to_string());
    let text = str_field(v, "text").unwrap_or("").to_string();
    let reason = v.get("reason").cloned().unwrap_or(Value::Null);
    let completed = str_field(&reason, "kind") == Some("completed");
    if completed {
        vec![AgentEvent::Completed {
            session_id,
            final_text: Some(text),
            turns: None,
            cost_usd: None,
        }]
    } else {
        vec![error_event(&reason_text(&reason))]
    }
}

/// 解析一行 `dsh headless --json` 输出。
///
/// @author chiangyang
pub fn parse_line(line: &str, state: &mut DshParseState) -> Vec<AgentEvent> {
    let trimmed = line.trim();
    if trimmed.is_empty() {
        return Vec::new();
    }
    let Ok(v) = serde_json::from_str::<Value>(trimmed) else {
        return vec![AgentEvent::Unknown {
            raw: scrub(trimmed, UNKNOWN_MAX_BYTES),
        }];
    };
    let ty = str_field(&v, "type").unwrap_or("");
    match ty {
        "session" => vec![AgentEvent::SessionStarted {
            session_id: str_field(&v, "sessionId").unwrap_or("").to_string(),
            model: None,
        }],
        "text" => text_delta(&v, TextKind::Text),
        "thinking" => text_delta(&v, TextKind::Reasoning),
        "tool_call" => handle_tool_call(&v, state),
        "tool_result" => handle_tool_result(&v, state),
        // 回合 / 步骤起止：完成态由 final 收口
        "status" => Vec::new(),
        "final" => handle_final(&v),
        "error" => {
            let message = str_field(&v, "message").unwrap_or("error");
            vec![error_event(message)]
        }
        _ => vec![AgentEvent::Unknown {
            raw: scrub(trimmed, UNKNOWN_MAX_BYTES),
        }],
    }
}

/// 取 YAML 双引号标量（JSON 字符串是其子集），避免模型名里的特殊字符破坏 patch 文件。
///
/// @author chiangyang
fn yaml_scalar(s: &str) -> String {
    serde_json::to_string(s).unwrap_or_else(|_| "\"\"".to_string())
}

/// 模型设置 → `agent-default-model` 覆盖项。`--patch` 对 `config` 是整体替换，必须连同 provider 一起给出；
/// 约定 `provider/model` 指定自定义供应商（如 CC Switch 写入的 `cc-switch-deep-seek/deepseek-flash`），
/// 否则使用出厂默认供应商。
///
/// @author chiangyang
pub fn model_patch_entry(model: &str) -> String {
    // 只取第一行，杜绝换行注入其他 patch 条目
    let first = model.lines().next().unwrap_or("").trim().to_string();
    let (provider, name) = match first.split_once('/') {
        Some((p, m)) if !p.is_empty() && !m.is_empty() => (p.to_string(), m.to_string()),
        _ => (DEFAULT_PROVIDER.to_string(), first),
    };
    format!(
        "- id: agent-default-model\n  config:\n    provider: {}\n    model: {}\n",
        yaml_scalar(&provider),
        yaml_scalar(&name)
    )
}

/// 写出本次运行叠加到 headless profile 的 patch（恢复凭据存储 + 可选模型覆盖）；内容未变时不重写。
///
/// @author chiangyang
pub fn ensure_patch_file(data_dir: &Path, model: Option<&str>) -> std::io::Result<PathBuf> {
    let mut content = RESTORE_CREDENTIALS_PATCH.to_string();
    if let Some(m) = model.map(str::trim).filter(|m| !m.is_empty()) {
        content.push_str(&model_patch_entry(m));
    }
    let path = data_dir.join("dsh").join("headless.patch.yml");
    // 旧文件与新内容逐字节比对，一致则不写；文件不存在时 read 失败视为不等，走写入
    if std::fs::read(&path).ok().as_deref() != Some(content.as_bytes()) {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(&path, content)?;
    }
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(v: Value) -> Vec<AgentEvent> {
        let mut st = DshParseState::new();
        parse_line(&v.to_string(), &mut st)
    }

    #[test]
    fn session_text_thinking_and_status() {
        let ev = p(serde_json::json!({"type":"session","sessionId":"session-abc","cwd":"C:\\w"}));
        assert!(
            matches!(&ev[0], AgentEvent::SessionStarted { session_id, .. } if session_id == "session-abc")
        );
        let ev = p(serde_json::json!({"type":"text","text":"hello"}));
        assert!(
            matches!(&ev[0], AgentEvent::TextDelta { text, kind: TextKind::Text } if text == "hello")
        );
        let ev = p(serde_json::json!({"type":"thinking","text":"plan"}));
        assert!(matches!(
            &ev[0],
            AgentEvent::TextDelta {
                kind: TextKind::Reasoning,
                ..
            }
        ));
        // 空推理块与回合 / 步骤状态不发射
        assert!(p(serde_json::json!({"type":"thinking","text":""})).is_empty());
        assert!(p(serde_json::json!({"type":"status","phase":"turn_end","turn":1,"reason":{"kind":"completed"}})).is_empty());
    }

    #[test]
    fn tool_call_and_result_emit_file_change_only_on_success() {
        let mut st = DshParseState::new();
        let ev = parse_line(
            &serde_json::json!({"type":"tool_call","callId":"c1","tool":"write","input":{"file_path":"src/a.rs","content":"x"}}).to_string(),
            &mut st,
        );
        assert!(matches!(
            &ev[0],
            AgentEvent::ToolCallStart { call_id, tool: ToolKind::WriteFile, target, .. } if call_id == "c1" && target == "src/a.rs"
        ));
        // 失败结果：不发 FileChange
        let ev = parse_line(
            &serde_json::json!({"type":"tool_result","callId":"c1","status":"error","result":"Error: denied","error":{"name":"FsError","code":"FS_SANDBOX_DENIED"}}).to_string(),
            &mut st,
        );
        assert_eq!(ev.len(), 1);
        assert!(matches!(
            &ev[0],
            AgentEvent::ToolCallEnd { ok: false, output: Some(o), .. } if o.contains("FS_SANDBOX_DENIED")
        ));

        let ev = parse_line(
            &serde_json::json!({"type":"tool_call","callId":"c2","tool":"edit","input":{"file_path":"src/b.rs","old":"a","new":"b"}}).to_string(),
            &mut st,
        );
        assert_eq!(ev.len(), 1);
        let ev = parse_line(
            &serde_json::json!({"type":"tool_result","callId":"c2","status":"completed","result":"ok"}).to_string(),
            &mut st,
        );
        assert_eq!(ev.len(), 2);
        assert!(matches!(
            &ev[0],
            AgentEvent::FileChange { path, op: FileOp::Update, call_id: Some(c), .. } if path == "src/b.rs" && c == "c2"
        ));
        assert!(matches!(&ev[1], AgentEvent::ToolCallEnd { ok: true, .. }));
    }

    #[test]
    fn shell_command_tool_uses_command_as_target() {
        let ev = p(
            serde_json::json!({"type":"tool_call","callId":"c3","tool":"pwsh","input":{"description":"list files","command":"type hello.txt","workdir":"C:\\w"}}),
        );
        assert!(matches!(
            &ev[0],
            AgentEvent::ToolCallStart { tool: ToolKind::Command, target, detail, .. } if target == "type hello.txt" && detail.as_deref() == Some("list files")
        ));
        let ev = p(
            serde_json::json!({"type":"tool_call","callId":"c4","tool":"bash","input":{"command":"ls -la"}}),
        );
        assert!(
            matches!(&ev[0], AgentEvent::ToolCallStart { tool: ToolKind::Command, target, .. } if target == "ls -la")
        );
        // 未知工具归 Other，目标为工具名
        let ev = p(
            serde_json::json!({"type":"tool_call","callId":"c5","tool":"ask_user_question","input":{"q":"?"}}),
        );
        assert!(
            matches!(&ev[0], AgentEvent::ToolCallStart { tool: ToolKind::Other, target, .. } if target == "ask_user_question")
        );
    }

    #[test]
    fn final_completed_and_failed_reason() {
        let ev = p(
            serde_json::json!({"type":"final","sessionId":"session-1","reason":{"kind":"completed"},"text":"answer"}),
        );
        assert!(matches!(
            &ev[0],
            AgentEvent::Completed { session_id: Some(s), final_text: Some(t), .. } if s == "session-1" && t == "answer"
        ));
        let ev = p(
            serde_json::json!({"type":"final","sessionId":"session-1","reason":{"kind":"error","error":{"message":"HTTP 401 Unauthorized"}},"text":""}),
        );
        assert!(
            matches!(&ev[0], AgentEvent::Error { code, fatal: true, .. } if code == "AGENT_NOT_LOGGED_IN")
        );
        let ev = p(
            serde_json::json!({"type":"final","sessionId":"session-1","reason":{"kind":"aborted"},"text":""}),
        );
        assert!(
            matches!(&ev[0], AgentEvent::Error { code, message, .. } if code == "AGENT_TURN_FAILED" && message == "aborted")
        );
        // reason 缺失（没有终止轮次）也按失败处理
        let ev =
            p(serde_json::json!({"type":"final","sessionId":"session-1","reason":null,"text":""}));
        assert!(matches!(&ev[0], AgentEvent::Error { .. }));
    }

    #[test]
    fn out_of_turn_error_and_unknown_lines() {
        let ev = p(serde_json::json!({"type":"error","message":"session \"x\" does not exist"}));
        assert!(
            matches!(&ev[0], AgentEvent::Error { code, fatal: true, .. } if code == "AGENT_TURN_FAILED")
        );
        let mut st = DshParseState::new();
        assert!(matches!(
            parse_line("not json", &mut st)[0],
            AgentEvent::Unknown { .. }
        ));
        assert!(matches!(
            parse_line("{\"type\":\"future\"}", &mut st)[0],
            AgentEvent::Unknown { .. }
        ));
        assert!(parse_line("   ", &mut st).is_empty());
    }

    #[test]
    fn model_patch_entry_keeps_provider_and_blocks_injection() {
        let e = model_patch_entry("deepseek-v4-pro");
        assert!(e.contains("provider: \"deepseek-official\""));
        assert!(e.contains("model: \"deepseek-v4-pro\""));
        let e = model_patch_entry("cc-switch-deep-seek/deepseek-flash");
        assert!(e.contains("provider: \"cc-switch-deep-seek\""));
        assert!(e.contains("model: \"deepseek-flash\""));
        // 换行注入只取第一行
        let e = model_patch_entry("x\n- id: sandbox\n  disabled: true");
        assert!(!e.contains("sandbox"));
        assert!(e.contains("model: \"x\""));
        // 特殊字符加引号转义
        let e = model_patch_entry("a: b #c");
        assert!(e.contains("model: \"a: b #c\""));
    }

    #[test]
    fn patch_file_restores_credentials_and_overrides_model() {
        let dir = tempfile::tempdir().unwrap();
        let path = ensure_patch_file(dir.path(), None).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("- id: credentials\n  disabled: false"));
        assert!(text.contains("- id: authorization\n  disabled: false"));
        assert!(text.contains("- id: deepseek-account\n  disabled: false"));
        assert!(!text.contains("agent-default-model"));

        let path = ensure_patch_file(dir.path(), Some("deepseek-v4-pro")).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("model: \"deepseek-v4-pro\""));
        assert!(text.contains("provider: \"deepseek-official\""));
        assert!(path.ends_with("dsh/headless.patch.yml"));
    }

    /// 真机冒烟用：与 Chat / 流水线相同的 spawn 路径跑一轮，返回解析出的事件与 stderr 文本。
    async fn real_round(
        exe: &Path,
        workspace: &Path,
        patch: &Path,
        resume: Option<&str>,
        prompt: &str,
    ) -> (Vec<AgentEvent>, String) {
        use super::super::spawn::build_args;
        use crate::agent::Parser;
        use crate::platform::env::{build_agent_env, current_env};
        use crate::platform::proc::spawn_tree;
        use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

        let args = build_args(
            "deepseek",
            None,
            "workspace_auto",
            resume,
            "unused",
            Some(&workspace.to_string_lossy()),
            Some(patch),
        );
        let env = build_agent_env("deepseek", &current_env());
        let mut child = spawn_tree(exe, &args, workspace, &env).expect("spawn dsh");
        let mut stdin = child.stdin().take().unwrap();
        stdin.write_all(prompt.as_bytes()).await.unwrap();
        stdin.write_all(b"\n").await.unwrap();
        stdin.shutdown().await.unwrap();
        let stderr = child.stderr().take().unwrap();
        let stderr_task = tokio::spawn(async move {
            let mut s = String::new();
            let mut r = BufReader::new(stderr).lines();
            while let Ok(Some(l)) = r.next_line().await {
                if s.len() < 8192 {
                    s.push_str(&l);
                    s.push('\n');
                }
            }
            s
        });
        let mut events = Vec::new();
        let mut parser = Parser::new("deepseek");
        if let Some(so) = child.stdout().take() {
            let mut reader = BufReader::new(so);
            let mut line = String::new();
            loop {
                line.clear();
                match reader.read_line(&mut line).await {
                    Ok(0) | Err(_) => break,
                    Ok(_) => {}
                }
                events.extend(parser.parse_line(&line));
            }
        }
        let status = child.wait().await.unwrap();
        let stderr = stderr_task.await.unwrap();
        assert!(
            status.success(),
            "dsh exited with {status}: stderr={stderr:?} events={events:?}"
        );
        (events, stderr)
    }

    /// 真机冒烟（默认跳过）：`SPECPILOT_REAL_DSH=1 cargo test real_dsh -- --nocapture`。
    /// 走与 Chat / 流水线相同的路径（find_cli → build_args + patch → spawn_tree 白名单环境 → Parser），
    /// 需要本机已安装 dsh 且有可用凭据；会发起两次极短的模型请求（新会话 + `--session-id` 恢复）。
    #[tokio::test]
    async fn real_dsh_end_to_end_new_and_resumed_session() {
        if std::env::var_os("SPECPILOT_REAL_DSH").is_none() {
            eprintln!("SPECPILOT_REAL_DSH 未设置，跳过真机冒烟");
            return;
        }
        use crate::platform::cli_find::{cli_name, find_cli};
        // 真实检测：已安装、能取到版本、登录态由本地凭据判定
        let st = crate::cmd::agents::detect_agent("deepseek");
        assert!(st.installed, "dsh not detected: {st:?}");
        assert!(st.version.is_some(), "no version: {st:?}");
        assert_eq!(st.login, "yes", "stored credentials not recognized: {st:?}");
        let exe = find_cli(cli_name("deepseek"), None).expect("dsh not found in PATH");
        let workspace = tempfile::tempdir().unwrap();
        let patch = ensure_patch_file(workspace.path(), None).unwrap();

        let (events, _) = tokio::time::timeout(
            std::time::Duration::from_secs(180),
            real_round(
                &exe,
                workspace.path(),
                &patch,
                None,
                "Reply with exactly the word OK and nothing else.",
            ),
        )
        .await
        .expect("new session timed out");
        let sid = events
            .iter()
            .find_map(|e| match e {
                AgentEvent::SessionStarted { session_id, .. } if !session_id.is_empty() => {
                    Some(session_id.clone())
                }
                _ => None,
            })
            .expect("session event with id");
        assert!(
            events
                .iter()
                .any(|e| matches!(e, AgentEvent::Completed { .. })),
            "no Completed event: {events:?}"
        );
        assert!(sid.starts_with("session-"), "unexpected session id: {sid}");

        let (events, _) = tokio::time::timeout(
            std::time::Duration::from_secs(180),
            real_round(
                &exe,
                workspace.path(),
                &patch,
                Some(&sid),
                "Reply with exactly the word OK again and nothing else.",
            ),
        )
        .await
        .expect("resumed session timed out");
        assert!(
            events.iter().any(
                |e| matches!(e, AgentEvent::SessionStarted { session_id, .. } if session_id == &sid)
            ),
            "resumed run must report the same session id: {events:?}"
        );
        assert!(
            events
                .iter()
                .any(|e| matches!(e, AgentEvent::Completed { .. })),
            "no Completed event on resume: {events:?}"
        );
    }
}
