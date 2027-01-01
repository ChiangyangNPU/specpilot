//! 对话 commands：会话 CRUD、发送消息（流式 agent://event）、停止、删除。

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, State};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

use crate::agent::claude::{self, ClaudeParseState};
use crate::agent::codex::{self, CodexParseState};
use crate::agent::event::AgentEvent;
use crate::agent::login::is_auth_error;
use crate::agent::spawn::build_args;
use crate::app_state::AppState;
use crate::cmd::agents::AgentSettingsDto;
use crate::error::{AppError, AppResult, ErrorCode};
use crate::platform::cli_find::find_cli;
use crate::platform::env::{build_agent_env, current_env};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatSessionDto {
    pub id: String,
    pub project_id: i64,
    pub agent_id: String,
    pub cli_session_id: Option<String>,
    pub title: String,
    pub model: Option<String>,
    pub permission: String,
    pub created_at: i64,
    pub message_count: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatMessageDto {
    pub id: i64,
    pub session_id: String,
    pub role: String,
    pub content: String,
    pub status: String,
    pub error_code: Option<String>,
    pub process_run_id: Option<String>,
    pub created_at: i64,
    pub events: Vec<serde_json::Value>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SendMessageResult {
    pub message_id: i64,
}

fn load_agent_settings(state: &State<'_, AppState>, agent_id: &str) -> AgentSettingsDto {
    if let Ok(store) = state.store.lock() {
        if let Ok(Some(raw)) = store.get_setting("agent_settings") {
            if let Ok(v) = serde_json::from_str::<serde_json::Value>(&raw) {
                if let Some(a) = v.get(agent_id) {
                    if let Ok(s) = serde_json::from_value::<AgentSettingsDto>(a.clone()) {
                        return s;
                    }
                }
            }
        }
    }
    AgentSettingsDto::default()
}

fn session_dto(
    row: crate::store::ChatSessionRow,
    count: i64,
    st: &State<'_, AppState>,
) -> ChatSessionDto {
    let s = load_agent_settings(st, &row.agent_id);
    ChatSessionDto {
        id: row.id,
        project_id: row.project_id,
        agent_id: row.agent_id,
        cli_session_id: row.cli_session_id,
        title: row.title,
        model: s.model,
        permission: s.permission,
        created_at: row.created_at,
        message_count: count,
    }
}

#[tauri::command]
pub fn list_sessions(
    project_id: i64,
    state: State<'_, AppState>,
) -> AppResult<Vec<ChatSessionDto>> {
    let store = state
        .store
        .lock()
        .map_err(|_| AppError::new(ErrorCode::InternalError, "store lock"))?;
    let rows = store.list_sessions(project_id)?;
    Ok(rows
        .into_iter()
        .map(|(row, count)| {
            let s = load_agent_settings(&state, &row.agent_id);
            ChatSessionDto {
                id: row.id,
                project_id: row.project_id,
                agent_id: row.agent_id,
                cli_session_id: row.cli_session_id,
                title: row.title,
                model: s.model,
                permission: s.permission,
                created_at: row.created_at,
                message_count: count,
            }
        })
        .collect())
}

#[tauri::command]
pub fn create_session(
    project_id: i64,
    agent_id: String,
    state: State<'_, AppState>,
) -> AppResult<ChatSessionDto> {
    if !matches!(agent_id.as_str(), "claude" | "codex") {
        return Err(AppError::new(
            ErrorCode::AgentNotFound,
            format!("unknown agent: {agent_id}"),
        ));
    }
    let store = state
        .store
        .lock()
        .map_err(|_| AppError::new(ErrorCode::InternalError, "store lock"))?;
    let _ = store.get_project(project_id)?.ok_or_else(|| {
        AppError::new(
            ErrorCode::ProjectNotFound,
            format!("project not found: {project_id}"),
        )
    })?;
    let row = store.create_session(project_id, &agent_id, "新会话")?;
    Ok(session_dto(row, 0, &state))
}

#[tauri::command]
pub fn list_messages(
    session_id: String,
    state: State<'_, AppState>,
) -> AppResult<Vec<ChatMessageDto>> {
    let store = state
        .store
        .lock()
        .map_err(|_| AppError::new(ErrorCode::InternalError, "store lock"))?;
    if store.get_session(&session_id)?.is_none() {
        return Err(AppError::new(
            ErrorCode::SessionNotFound,
            format!("session not found: {session_id}"),
        ));
    }
    let rows = store.list_messages(&session_id)?;
    Ok(rows
        .into_iter()
        .map(|m| ChatMessageDto {
            id: m.id,
            session_id: m.session_id,
            role: m.role,
            content: m.content,
            status: m.status,
            error_code: m.error_code,
            process_run_id: m.process_run_id,
            created_at: m.created_at,
            events: Vec::new(),
        })
        .collect())
}

#[tauri::command]
pub fn delete_session(session_id: String, state: State<'_, AppState>) -> AppResult<()> {
    let store = state
        .store
        .lock()
        .map_err(|_| AppError::new(ErrorCode::InternalError, "store lock"))?;
    store.delete_session(&session_id)
}

#[tauri::command]
pub fn stop_message(
    session_id: String,
    message_id: i64,
    state: State<'_, AppState>,
) -> AppResult<()> {
    let _ = session_id;
    if let Ok(map) = state.active_chats.lock() {
        if let Some(active) = map.get(&message_id) {
            active.cancelled.store(true, Ordering::SeqCst);
            if let Ok(mut child) = active.child.try_lock() {
                let _ = child.start_kill();
            } else {
                // 后台任务持有锁时仍可先标记取消；任务里在 wait 之前不会阻塞太久
                let child = active.child.clone();
                tauri::async_runtime::spawn(async move {
                    let mut c = child.lock().await;
                    let _ = c.start_kill();
                });
            }
            return Ok(());
        }
    }
    Ok(())
}

#[tauri::command]
pub async fn send_message(
    session_id: String,
    text: String,
    app: AppHandle,
    state: State<'_, AppState>,
) -> AppResult<SendMessageResult> {
    if text.trim().is_empty() {
        return Err(AppError::new(ErrorCode::ValidationFailed, "empty message"));
    }
    let (session, assistant_id, user_id) = {
        let store = state
            .store
            .lock()
            .map_err(|_| AppError::new(ErrorCode::InternalError, "store lock"))?;
        let session = store.get_session(&session_id)?.ok_or_else(|| {
            AppError::new(
                ErrorCode::SessionNotFound,
                format!("session not found: {session_id}"),
            )
        })?;
        let _user_id = store.insert_message(&session_id, "user", &text, "done")?;
        let assistant_id = store.insert_message(&session_id, "assistant", "", "streaming")?;
        (session, assistant_id, _user_id)
    };
    let _ = user_id;

    let agent_id = session.agent_id.clone();
    let Some(exe) = find_cli(&agent_id, None) else {
        let _ = state
            .store
            .lock()
            .map(|s| s.update_message(assistant_id, "", "error", Some("AGENT_NOT_FOUND")));
        return Err(AppError::new(
            ErrorCode::AgentNotFound,
            format!("agent CLI not found: {agent_id}"),
        ));
    };
    let settings = load_agent_settings(&state, &agent_id);
    let new_sid = uuid::Uuid::new_v4().to_string();
    let args = build_args(
        &agent_id,
        settings.model.as_deref(),
        &settings.permission,
        session.cli_session_id.as_deref(),
        &new_sid,
        None,
    );

    let mut cmd = tokio::process::Command::new(&exe);
    cmd.args(&args);
    cmd.env_clear();
    for (k, v) in build_agent_env(&agent_id, &current_env()) {
        cmd.env(k, v);
    }
    cmd.current_dir(
        state
            .store
            .lock()
            .ok()
            .and_then(|s| s.get_project(session.project_id).ok().flatten())
            .map(|p| p.path)
            .unwrap_or_else(|| ".".to_string()),
    );
    cmd.stdin(std::process::Stdio::piped());
    cmd.stdout(std::process::Stdio::piped());
    cmd.stderr(std::process::Stdio::piped());
    cmd.kill_on_drop(true);

    let mut child = cmd
        .spawn()
        .map_err(|e| AppError::new(ErrorCode::AgentFailed, format!("spawn failed: {e}")))?;
    let mut stdin = child.stdin.take();
    let stdout = child.stdout.take();
    let stderr = child.stderr.take();
    let child = Arc::new(tokio::sync::Mutex::new(child));
    let cancelled = Arc::new(AtomicBool::new(false));

    {
        let mut map = state
            .active_chats
            .lock()
            .map_err(|_| AppError::new(ErrorCode::InternalError, "chat lock"))?;
        map.insert(
            assistant_id,
            crate::app_state::ActiveChat {
                child: child.clone(),
                cancelled: cancelled.clone(),
            },
        );
    }

    let state_store = state.clone_handle();
    let app_handle = app.clone();
    tokio::spawn(async move {
        // 写 prompt（走 stdin，不进 argv）
        if let Some(mut sin) = stdin.take() {
            let _ = sin.write_all(text.as_bytes()).await;
            let _ = sin.write_all(b"\n").await;
            let _ = sin.shutdown().await;
        }

        // 后台收集 stderr（用于非 0 退出时的鉴权错误判定）
        let stderr_task = tokio::spawn(async move {
            let mut buf = String::new();
            if let Some(se) = stderr {
                let mut r = BufReader::new(se).lines();
                while let Ok(Some(line)) = r.next_line().await {
                    if buf.len() < 8192 {
                        buf.push_str(&line);
                        buf.push('\n');
                    }
                }
            }
            buf
        });

        let mut seq: u64 = 0;
        let mut acc = String::new();
        let mut claude_state = ClaudeParseState::new();
        let mut codex_state = CodexParseState::new();
        let mut completed = false;
        let mut fatal_error: Option<(String, String)> = None;
        let mut session_started: Option<String> = None;

        if let Some(so) = stdout {
            let mut reader = BufReader::new(so);
            let mut line = String::new();
            loop {
                line.clear();
                match reader.read_line(&mut line).await {
                    Ok(0) | Err(_) => break,
                    Ok(_) => {}
                }
                if cancelled.load(Ordering::SeqCst) {
                    break;
                }
                let events: Vec<AgentEvent> = if agent_id == "codex" {
                    codex::parse_line(&line, &mut codex_state)
                } else {
                    claude::parse_line(&line, &mut claude_state)
                };
                for ev in events {
                    match &ev {
                        AgentEvent::TextDelta { text, kind } => {
                            if matches!(kind, crate::agent::event::TextKind::Text) {
                                acc.push_str(text);
                            }
                        }
                        AgentEvent::SessionStarted {
                            session_id: sid, ..
                        } => {
                            if !sid.is_empty() {
                                session_started = Some(sid.clone());
                            }
                        }
                        AgentEvent::Completed { .. } => completed = true,
                        AgentEvent::Error {
                            code,
                            message,
                            fatal: true,
                        } => {
                            fatal_error = Some((code.clone(), message.clone()));
                        }
                        _ => {}
                    }
                    seq += 1;
                    let payload = serde_json::json!({
                        "sessionKey": format!("chat:{assistant_id}"),
                        "seq": seq,
                        "event": ev,
                    });
                    let _ = app_handle.emit("agent://event", payload);
                }
            }
        }

        let _exit_status = {
            let mut c = child.lock().await;
            c.wait().await
        };
        let stderr_text = stderr_task.await.unwrap_or_default();
        let was_cancelled = cancelled.load(Ordering::SeqCst);

        let (final_status, error_code) = if was_cancelled {
            ("stopped", None)
        } else if completed {
            ("done", None)
        } else if let Some((code, _)) = &fatal_error {
            ("error", Some(code.clone()))
        } else if is_auth_error(&stderr_text) {
            ("error", Some("AGENT_NOT_LOGGED_IN".to_string()))
        } else {
            ("error", Some("AGENT_FAILED".to_string()))
        };

        if let Some(sid) = session_started {
            if let Ok(store) = state_store.store.lock() {
                let _ = store.set_cli_session_id(&session_id, &sid);
            }
        }
        if let Ok(store) = state_store.store.lock() {
            let _ = store.update_message(assistant_id, &acc, final_status, error_code.as_deref());
        }

        // 终止事件（前端据此收敛气泡状态）
        let terminal = match final_status {
            "stopped" => AgentEvent::Stopped {
                reason: "cancelled".into(),
            },
            "error" => AgentEvent::Error {
                code: error_code.clone().unwrap_or_else(|| "AGENT_FAILED".into()),
                message: "回合失败".into(),
                fatal: true,
            },
            _ => AgentEvent::Completed {
                session_id: None,
                final_text: None,
                turns: None,
                cost_usd: None,
            },
        };
        seq += 1;
        let payload = serde_json::json!({
            "sessionKey": format!("chat:{assistant_id}"),
            "seq": seq,
            "event": terminal,
        });
        let _ = app_handle.emit("agent://event", payload);

        if let Ok(mut map) = state_store.active_chats.lock() {
            map.remove(&assistant_id);
        }
    });

    Ok(SendMessageResult {
        message_id: assistant_id,
    })
}
