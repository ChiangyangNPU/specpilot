//! 对话 commands：会话 CRUD、发送消息（流式 agent://event）、停止、删除。
//! 回合事件不落库：解析出的 `AgentEvent` 以路由键 `chat:<assistant 消息 id>` 实时推给前端，
//! 回合结束后只回写消息的正文与终态。
//!
//! @author chiangyang

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, State};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

use crate::agent::event::AgentEvent;
use crate::agent::login::is_auth_error;
use crate::agent::spawn::{build_args, prepare};
use crate::agent::Parser;
use crate::app_state::AppState;
use crate::cmd::agents::AgentSettingsDto;
use crate::error::{AppError, AppResult, ErrorCode};
use crate::platform::cli_find::{cli_name, find_cli};
use crate::platform::env::{build_agent_env, current_env};

/// 会话 DTO；`model` / `permission` 不是会话级数据，取自该 agent 的当前设置。
///
/// @author chiangyang
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatSessionDto {
    /// 会话 id（UUID 字符串）。
    pub id: String,
    /// 所属项目 id。
    pub project_id: i64,
    /// Agent id：`claude` / `codex` / `deepseek`。
    pub agent_id: String,
    /// CLI 回报的会话 id，续聊时回传给 CLI；CLI 尚未回报时为 `None`。
    pub cli_session_id: Option<String>,
    /// 会话标题（新建时为「新会话」）。
    pub title: String,
    /// 模型名；`None` 表示使用 CLI 默认模型。
    pub model: Option<String>,
    /// 权限模式：`workspace_auto` / `full_auto`。
    pub permission: String,
    /// 创建时间，Unix 毫秒。
    pub created_at: i64,
    /// 会话内消息条数。
    pub message_count: i64,
}

/// 消息 DTO：`role` 为 `user` / `assistant`；`status` 为 `streaming`（生成中）/ `done` /
/// `stopped`（用户停止）/ `error`（失败，原因见 `error_code`）。
///
/// @author chiangyang
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatMessageDto {
    /// 消息 id；assistant 消息 id 同时是该回合的事件路由键后缀（`chat:<id>`）。
    pub id: i64,
    /// 所属会话 id。
    pub session_id: String,
    /// `user` / `assistant`。
    pub role: String,
    /// 消息正文；assistant 消息在生成中为已累积的文本。
    pub content: String,
    /// `streaming` / `done` / `stopped` / `error`。
    pub status: String,
    /// 失败时的错误码（如 `AGENT_NOT_LOGGED_IN` / `AGENT_FAILED`），其余为 `None`。
    pub error_code: Option<String>,
    /// 产生该消息的 agent 进程运行 id（对应 `logs/<id>.log`）；用户消息或进程未启动时为 `None`。
    pub process_run_id: Option<String>,
    /// 创建时间，Unix 毫秒。
    pub created_at: i64,
    /// 恒为空数组：回合事件只经 `agent://event` 实时推送，不随消息列表返回。
    pub events: Vec<serde_json::Value>,
}

/// `send_message` 的返回值。
///
/// @author chiangyang
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SendMessageResult {
    /// 新建的 assistant 消息 id；前端据此订阅路由键 `chat:<messageId>` 接收流式输出。
    pub message_id: i64,
}

/// 读取某 agent 的已存设置（settings 表 `agent_settings` 键下按 agent id 分组）。
/// 任何一步读取或解析失败都退回默认值，不向上报错。
///
/// @author chiangyang
fn load_agent_settings(state: &AppState, agent_id: &str) -> AgentSettingsDto {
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

/// 会话行 → DTO，`count` 为该会话的消息条数。
///
/// 注意：内部会调用 `load_agent_settings` 再次加 store 锁，调用方不得在持有 store 锁时调用本函数
/// （`std::sync::Mutex` 不可重入，重入会死锁）。
///
/// @author chiangyang
fn session_dto(row: crate::store::ChatSessionRow, count: i64, st: &AppState) -> ChatSessionDto {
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

/// `list_sessions` 的实现：先在独立作用域取出行并释放 store 锁，再逐项查 agent 设置组装 DTO。
///
/// @author chiangyang
fn list_sessions_impl(state: &AppState, project_id: i64) -> AppResult<Vec<ChatSessionDto>> {
    let rows = {
        let store = state
            .store
            .lock()
            .map_err(|_| AppError::new(ErrorCode::InternalError, "store lock"))?;
        store.list_sessions(project_id)?
    };
    Ok(rows
        .into_iter()
        .map(|(row, count)| session_dto(row, count, state))
        .collect())
}

/// 列出项目下全部会话（含消息条数），按创建时间倒序（最新在前）。
///
/// @author chiangyang
#[tauri::command]
pub fn list_sessions(
    project_id: i64,
    state: State<'_, AppState>,
) -> AppResult<Vec<ChatSessionDto>> {
    list_sessions_impl(&state, project_id)
}

/// `create_session` 的实现：校验后在同一把 store 锁内完成项目存在性检查与会话插入，释放锁后组装 DTO。
///
/// @author chiangyang
fn create_session_impl(
    state: &AppState,
    project_id: i64,
    agent_id: &str,
) -> AppResult<ChatSessionDto> {
    if !matches!(agent_id, "claude" | "codex" | "deepseek") {
        return Err(AppError::new(
            ErrorCode::AgentNotFound,
            format!("unknown agent: {agent_id}"),
        ));
    }
    let row = {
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
        store.create_session(project_id, agent_id, "新会话")?
    };
    Ok(session_dto(row, 0, state))
}

/// 在项目下新建一个空会话（标题固定为「新会话」），返回 DTO。
/// agent 不受支持返回 `AGENT_NOT_FOUND`；项目不存在返回 `PROJECT_NOT_FOUND`。
///
/// @author chiangyang
#[tauri::command]
pub fn create_session(
    project_id: i64,
    agent_id: String,
    state: State<'_, AppState>,
) -> AppResult<ChatSessionDto> {
    create_session_impl(&state, project_id, &agent_id)
}

/// 按 id 升序（即发送顺序）列出会话内全部消息；会话不存在返回 `SESSION_NOT_FOUND`。
///
/// @author chiangyang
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

/// 删除会话及其全部消息；会话不存在返回 `SESSION_NOT_FOUND`。
///
/// @author chiangyang
#[tauri::command]
pub fn delete_session(session_id: String, state: State<'_, AppState>) -> AppResult<()> {
    let store = state
        .store
        .lock()
        .map_err(|_| AppError::new(ErrorCode::InternalError, "store lock"))?;
    store.delete_session(&session_id)
}

/// 停止某条 assistant 消息对应的 agent 回合：置取消标志并终止进程树，回合最终落为 `stopped`。
/// `session_id` 当前未使用；消息已不在活跃表中（回合已结束）时静默返回成功。
///
/// @author chiangyang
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

/// 发送一条用户消息并启动 agent 回合，返回新建的 assistant 消息 id。
/// 先落库 user（`done`）与 assistant（`streaming`）两条消息，再启动 CLI：prompt 经 stdin 写入，
/// stdout 逐行解析为 `AgentEvent` 并以路由键 `chat:<assistant 消息 id>` 经 `agent://event` 实时推送；
/// 回合结束后判定终态并回写 assistant 消息。cwd 取会话所属项目根目录（项目缺失时退回当前目录）。
/// 文本全为空白返回 `VALIDATION_FAILED`；会话不存在返回 `SESSION_NOT_FOUND`；CLI 未找到时把
/// assistant 消息标为 `error`（`AGENT_NOT_FOUND`）并返回同码错误。
///
/// @author chiangyang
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
    let Some(exe) = find_cli(cli_name(&agent_id), None) else {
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
    let dsh_patch = prepare(&agent_id, &state.data_dir, settings.model.as_deref())
        .map_err(|e| AppError::new(ErrorCode::AgentFailed, e))?;
    let args = build_args(
        &agent_id,
        settings.model.as_deref(),
        &settings.permission,
        session.cli_session_id.as_deref(),
        &new_sid,
        None,
        dsh_patch.as_deref(),
    );

    let env = build_agent_env(&agent_id, &current_env());
    let cwd = std::path::PathBuf::from(
        state
            .store
            .lock()
            .ok()
            .and_then(|s| s.get_project(session.project_id).ok().flatten())
            .map(|p| p.path)
            .unwrap_or_else(|| ".".to_string()),
    );
    let mut child = crate::platform::proc::spawn_tree(&exe, &args, &cwd, &env)
        .map_err(|e| AppError::new(ErrorCode::AgentFailed, format!("spawn failed: {e}")))?;
    let mut stdin = child.stdin().take();
    let stdout = child.stdout().take();
    let stderr = child.stderr().take();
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
        let mut parser = Parser::new(&agent_id);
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
                let events: Vec<AgentEvent> = parser.parse_line(&line);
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
                    let _ = crate::events::emit_agent(
                        &app_handle,
                        &format!("chat:{assistant_id}"),
                        seq,
                        &ev,
                    );
                }
            }
        }

        let _exit_status = {
            let mut c = child.lock().await;
            c.wait().await
        };
        let stderr_text = stderr_task.await.unwrap_or_default();
        let was_cancelled = cancelled.load(Ordering::SeqCst);

        // 终态判定按优先级短路：用户取消 > 解析器报告完成 > 致命错误事件 > stderr 命中鉴权错误 > 其余失败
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
        let _ =
            crate::events::emit_agent(&app_handle, &format!("chat:{assistant_id}"), seq, &terminal);

        if let Ok(mut map) = state_store.active_chats.lock() {
            map.remove(&assistant_id);
        }
    });

    Ok(SendMessageResult {
        message_id: assistant_id,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;
    use std::time::Duration;

    /// 回归：`list_sessions` / `create_session` 曾在持有 store 锁时调用 `load_agent_settings`
    /// 再次加锁（不可重入的 `std::sync::Mutex` 会死锁），导致打开项目或点「新会话」后界面卡死。
    #[test]
    fn list_and_create_session_do_not_deadlock_on_store_lock() {
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let dir = tempfile::tempdir().unwrap();
            let state = AppState::open(dir.path()).unwrap();
            let project = {
                let store = state.store.lock().unwrap();
                store
                    .upsert_project(dir.path().to_str().unwrap(), "demo")
                    .unwrap()
            };
            let created = create_session_impl(&state, project.id, "claude").unwrap();
            let listed = list_sessions_impl(&state, project.id).unwrap();
            let _ = tx.send((
                created.id,
                listed.into_iter().map(|s| s.id).collect::<Vec<_>>(),
            ));
        });
        let (created_id, listed_ids) = rx
            .recv_timeout(Duration::from_secs(10))
            .expect("list_sessions / create_session 死锁：store 锁不可重入");
        assert_eq!(listed_ids, vec![created_id]);
    }
}
