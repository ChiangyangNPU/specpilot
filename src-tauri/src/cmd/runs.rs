//! 流水线运行控制 commands：start_run / list_runs / get_run / cancel_run /
//! answer_clarification / resolve_checkpoint / reset_breaker / list_gate_results / list_command_runs。
//! 另含 resume_run / resolve_attention / rollback_run / cleanup_worktree /
//! read_command_output / read_agent_log。
//! 运行中的状态机由 `pipeline::actor` 的后台任务驱动，本层只做参数校验、落库与命令转发。
//!
//! @author chiangyang

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use serde::Deserialize;
use serde_json::{json, Value};
use tauri::{AppHandle, State};
use tokio::sync::mpsc::unbounded_channel;

use crate::app_state::AppState;
use crate::error::{AppError, AppResult, ErrorCode};
use crate::pipeline::actor::{run_actor, run_payload, ActorContext};
use crate::pipeline::definition::PipelineDefinition;
use crate::pipeline::engine::{RunCommand, RunState, RunStatus};
use crate::pipeline::validate::validate;
use crate::platform::cli_find::{cli_name, find_cli};
use crate::store::{now_ms, GateResultRow, RunRow};

/// `start_run` 请求体（前端 JSON 为 camelCase）。
///
/// @author chiangyang
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StartRunRequest {
    /// 目标项目 id；项目须已登记且目录存在。
    pub project_id: i64,
    /// 需求原文（注入各阶段 prompt），不能全为空白。
    pub requirement: String,
    /// 流水线 id：`specpilot` 为内置定义，其余对应数据目录 `pipelines/<id>.toml`。
    pub pipeline_id: String,
    /// Agent id：`claude` / `codex` / `deepseek`。
    pub agent_id: String,
    /// 模型名；`None` 表示不覆盖，沿用 CLI 默认模型。
    pub model: Option<String>,
    /// 权限模式：`workspace_auto` / `full_auto`。
    pub permission: String,
    /// 是否为本次运行创建独立 git worktree（缺省 `false`；要求项目是 git 仓库）。
    #[serde(default)]
    pub use_worktree: bool,
    /// 运行标题；为空时取需求前 24 个字符。
    pub title: Option<String>,
    /// 沙箱不可用时是否确认继续（缺省 `false`）；后端目前只接收、未消费该字段。
    #[serde(default)]
    pub confirm_sandbox_unavailable: bool,
}

/// 按 id 加载流水线定义并做静态校验：`specpilot` 取编译期内置 TOML，其余读数据目录
/// `pipelines/<id>.toml`。文件缺失返回 `PIPELINE_NOT_FOUND`；解析或校验失败返回
/// `PIPELINE_INVALID`，`details.errors` 带全部错误。
///
/// @author chiangyang
fn load_def_for(state: &AppState, pipeline_id: &str) -> AppResult<PipelineDefinition> {
    let content = if pipeline_id == "specpilot" {
        None
    } else {
        let path = state
            .data_dir
            .join("pipelines")
            .join(format!("{pipeline_id}.toml"));
        Some(std::fs::read_to_string(&path).map_err(|_| {
            AppError::new(
                ErrorCode::PipelineNotFound,
                format!("pipeline not found: {pipeline_id}"),
            )
        })?)
    };
    let parsed = match &content {
        None => crate::pipeline::builtin::builtin_specpilot(),
        Some(text) => crate::pipeline::definition::parse_definition(text),
    };
    match parsed {
        Ok(def) => {
            let errs = validate(&def, None);
            if !errs.is_empty() {
                return Err(
                    AppError::new(ErrorCode::PipelineInvalid, "pipeline invalid")
                        .with_details(json!({"errors": errs})),
                );
            }
            Ok(def)
        }
        Err(errs) => Err(
            AppError::new(ErrorCode::PipelineInvalid, "pipeline parse error")
                .with_details(json!({"errors": errs})),
        ),
    }
}

/// 从运行行的 `state_json` 反序列化运行状态；内容不可解析时返回 `None`。
///
/// @author chiangyang
fn state_from_row(row: &RunRow) -> Option<RunState> {
    serde_json::from_str::<RunState>(&row.state_json).ok()
}

/// 构造返回给前端的 run JSON：以 `run_payload` 的阶段结构为底，补上行字段
/// （需求、标题、agent、模型、权限、创建 / 更新时间）；时间戳为 Unix 毫秒。
///
/// @author chiangyang
fn run_value(def: &PipelineDefinition, row: &RunRow) -> Value {
    match state_from_row(row) {
        Some(st) => {
            let mut v = run_payload(def, &st);
            if let Some(obj) = v.as_object_mut() {
                obj.insert("requirement".into(), json!(row.requirement));
                obj.insert("title".into(), json!(row.title));
                obj.insert("agentId".into(), json!(row.agent_id));
                obj.insert("model".into(), json!(row.model));
                obj.insert("permission".into(), json!(row.permission));
                obj.insert("createdAt".into(), json!(row.created_at));
                obj.insert("updatedAt".into(), json!(row.updated_at));
            }
            v
        }
        // state_json 不可解析（旧版本或损坏数据）时降级为最小摘要，保证列表 / 详情仍可打开
        None => json!({
            "id": row.id, "status": row.status, "title": row.title,
            "requirement": row.requirement, "agentId": row.agent_id,
            "stages": [], "createdAt": row.created_at, "updatedAt": row.updated_at
        }),
    }
}

/// 门禁结果行 → 前端 JSON；`problems` 由 `problems_json` 反序列化，失败时为空数组。
/// `skipped` 为跳过原因码（未跳过时为 `null`），时间戳与 `durationMs` 为 Unix 毫秒。
///
/// @author chiangyang
fn gate_value(r: &GateResultRow) -> Value {
    let problems: Value = serde_json::from_str(&r.problems_json).unwrap_or(json!([]));
    json!({
        "id": r.id, "runId": r.run_id, "stageId": r.stage_id, "attempt": r.attempt,
        "gateKind": r.gate_kind, "passed": r.passed, "problems": problems,
        "skipped": r.skipped_code, "createdAt": r.created_at, "durationMs": r.duration_ms
    })
}

/// 命令执行记录行 → 前端 JSON；`startedAt` / `finishedAt` 为 Unix 毫秒，`durationMs` 为耗时毫秒，
/// 未结束或未执行时相应字段为 `null`，`skipped` 为跳过原因码。
///
/// @author chiangyang
fn command_value(r: &crate::store::CommandRunRow) -> Value {
    json!({
        "id": r.id, "runId": r.run_id, "stageId": r.stage_id, "command": r.command,
        "cwd": r.cwd, "startedAt": r.started_at, "finishedAt": r.finished_at,
        "exitCode": r.exit_code, "durationMs": r.duration_ms, "skipped": r.skipped_code,
        "output": r.output
    })
}

/// 创建并启动一次流水线运行，返回 `{runId}`（形如 `r-YYYYMMDD-xxxxxxxx`）。
/// 依次校验需求 / agent / 项目目录 / 流水线（含是否被禁用），快照当前 skill 目录做版本锁定，
/// 落库为 `queued` 后在后台任务中启动 actor；并发达到上限时保持 `queued` 轮询等待。
/// 任一前置校验失败返回对应错误码，不会写入运行记录。
///
/// @author chiangyang
#[tauri::command]
pub fn start_run(
    req: StartRunRequest,
    app: AppHandle,
    state: State<'_, AppState>,
) -> AppResult<Value> {
    if req.requirement.trim().is_empty() {
        return Err(AppError::new(
            ErrorCode::ValidationFailed,
            "requirement is empty",
        ));
    }
    if !matches!(req.agent_id.as_str(), "claude" | "codex" | "deepseek") {
        return Err(AppError::new(
            ErrorCode::AgentNotFound,
            format!("unknown agent: {}", req.agent_id),
        ));
    }
    // 无命令沙箱的平台（当前 Windows 上的 claude / codex）：启动前须用户显式确认
    if crate::platform::sandbox::capability_current(&req.agent_id)
        == crate::platform::sandbox::SandboxCapability::Unavailable
        && !req.confirm_sandbox_unavailable
    {
        return Err(AppError::new(
            ErrorCode::ValidationFailed,
            "sandbox unavailable: user confirmation required",
        )
        .with_details(json!({
            "field": "confirmSandboxUnavailable",
            "agentId": req.agent_id
        })));
    }
    let row = {
        let store = state
            .store
            .lock()
            .map_err(|_| AppError::new(ErrorCode::InternalError, "store lock"))?;
        store.get_project(req.project_id)?.ok_or_else(|| {
            AppError::new(
                ErrorCode::ProjectNotFound,
                format!("project not found: {}", req.project_id),
            )
        })?
    };
    let project_root = PathBuf::from(&row.path);
    if !project_root.is_dir() {
        return Err(AppError::new(
            ErrorCode::IoError,
            format!("project dir missing: {}", row.path),
        ));
    }
    let def = load_def_for(&state, &req.pipeline_id)?;
    if req.pipeline_id != "specpilot" {
        let disabled = state
            .store
            .lock()
            .ok()
            .and_then(|s| s.get_setting("pipeline_disabled").ok().flatten())
            .and_then(|raw| serde_json::from_str::<Vec<String>>(&raw).ok())
            .unwrap_or_default();
        if disabled.contains(&req.pipeline_id) {
            return Err(AppError::new(
                ErrorCode::PipelineNotFound,
                "pipeline is disabled",
            ));
        }
    }
    let short = &uuid::Uuid::new_v4().to_string()[..8];
    let run_id = format!("r-{}-{}", chrono::Local::now().format("%Y%m%d"), short);
    let Some(skill) = crate::cmd::skill::resolve_active_skill_dir(&state) else {
        return Err(AppError::new(
            ErrorCode::SkillNotReady,
            "skill not pulled: SKILL.md not found",
        ));
    };
    // 运行期 skill 版本锁定：把当前 skill 目录快照到 runs/<run_id>/skill，后续阶段只读快照
    let run_skill_dir = state.data_dir.join("runs").join(&run_id).join("skill");
    if let Err(e) = crate::skill::snapshot_skill(&skill, &run_skill_dir) {
        return Err(AppError::new(
            ErrorCode::SkillPullFailed,
            format!("skill snapshot failed: {e}"),
        ));
    }
    let skill = run_skill_dir;
    let missing = crate::cmd::pipelines::missing_skill_files(&def, &skill);
    if !missing.is_empty() {
        return Err(
            AppError::new(ErrorCode::SkillFilesMissing, "skill files missing")
                .with_details(json!({"files": missing})),
        );
    }
    if find_cli(cli_name(&req.agent_id), None).is_none() {
        return Err(AppError::new(
            ErrorCode::AgentNotFound,
            format!("agent CLI not found: {}", req.agent_id),
        ));
    }

    // worktree 隔离：先创建 worktree（失败直接返回，不落库），避免留下孤儿 queued 运行记录
    let mut worktree = false;
    let mut run_root = project_root;
    if req.use_worktree {
        if !crate::gitx::is_repo(&run_root) {
            return Err(AppError::new(
                ErrorCode::GitNotRepo,
                "useWorktree requires a git repository",
            ));
        }
        let wt = state
            .data_dir
            .join("worktrees")
            .join(format!("proj-{}", req.project_id))
            .join(&run_id);
        crate::gitx::worktree_add(&run_root, &run_id, &wt)?;
        run_root = wt;
        worktree = true;
    }

    let initial = RunState::initial(&def, &run_id);
    let title = req
        .title
        .clone()
        .filter(|t| !t.trim().is_empty())
        .unwrap_or_else(|| req.requirement.chars().take(24).collect());
    let now = now_ms();
    let state_json = serde_json::to_string(&initial).unwrap_or_else(|_| "{}".into());
    {
        let store = state
            .store
            .lock()
            .map_err(|_| AppError::new(ErrorCode::InternalError, "store lock"))?;
        store.insert_run(&RunRow {
            id: run_id.clone(),
            project_id: req.project_id,
            requirement: req.requirement.clone(),
            title,
            pipeline_id: req.pipeline_id.clone(),
            agent_id: req.agent_id.clone(),
            model: req.model.clone(),
            permission: req.permission.clone(),
            status: "queued".into(),
            state_json,
            created_at: now,
            updated_at: now,
        })?;
    }

    let (tx, rx) = unbounded_channel::<RunCommand>();
    {
        let mut map = state
            .active_runs
            .lock()
            .map_err(|_| AppError::new(ErrorCode::InternalError, "runs lock"))?;
        map.insert(run_id.clone(), tx.clone());
    }
    // 并发上限（settings.general.maxParallel，默认 3）
    let max_parallel: usize = state
        .store
        .lock()
        .ok()
        .and_then(|s| s.get_setting("app_settings").ok().flatten())
        .and_then(|raw| serde_json::from_str::<Value>(&raw).ok())
        .and_then(|v| v.pointer("/general/maxParallel").and_then(|n| n.as_u64()))
        .map(|n| n.max(1) as usize)
        .unwrap_or(3);
    let ctx = ActorContext {
        app,
        handle: state.clone_handle(),
        run_id: run_id.clone(),
        project_id: req.project_id,
        project_root: run_root,
        main_root: PathBuf::from(&row.path),
        project_name: row.name.clone(),
        skill_dir: skill,
        data_dir: state.data_dir.clone(),
        worktree,
        agent_id: req.agent_id.clone(),
        model: req.model.clone(),
        permission: req.permission.clone(),
        requirement: req.requirement.clone(),
        sessions: Arc::new(Mutex::new(HashMap::new())),
        cancel_slot: Arc::new(Mutex::new(None)),
        task_fail_counts: Arc::new(Mutex::new(HashMap::new())),
        tx: tx.clone(),
    };
    let handle_ctx = state.clone_handle();
    let tx_start = tx.clone();
    tauri::async_runtime::spawn(async move {
        // 达到并发上限时保持 queued 状态等待（释放后按到达顺序竞争启动）
        loop {
            let n = handle_ctx
                .running_count
                .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            if n < max_parallel {
                break;
            }
            handle_ctx
                .running_count
                .fetch_sub(1, std::sync::atomic::Ordering::SeqCst);
            tokio::time::sleep(std::time::Duration::from_millis(300)).await;
        }
        let _ = tx_start.send(RunCommand::Start);
        run_actor(ctx, def, initial, rx).await;
        handle_ctx
            .running_count
            .fetch_sub(1, std::sync::atomic::Ordering::SeqCst);
    });
    Ok(json!({ "runId": run_id }))
}

/// 列出项目下全部运行的摘要（`run_value` 结构）；流水线定义已失效的运行降级为
/// 只含 id / 状态 / 标题 / 需求的最小对象，不因单个定义损坏导致整表失败。
///
/// @author chiangyang
#[tauri::command]
pub fn list_runs(project_id: i64, state: State<'_, AppState>) -> AppResult<Vec<Value>> {
    let rows = {
        let store = state
            .store
            .lock()
            .map_err(|_| AppError::new(ErrorCode::InternalError, "store lock"))?;
        store.list_runs(project_id)?
    };
    Ok(rows
        .iter()
        .map(|r| match load_def_for(&state, &r.pipeline_id) {
            Ok(def) => run_value(&def, r),
            Err(_) => json!({
                "id": r.id, "status": r.status, "title": r.title,
                "requirement": r.requirement, "stages": [], "rounds": {}, "tripped": false
            }),
        })
        .collect())
}

/// 运行详情：`{run, gateResults, commands, events}`，`events` 的 `payload` 已反序列化为 JSON。
/// 运行不存在返回 `RUN_NOT_FOUND`；其流水线定义无法加载时返回对应错误码。
///
/// @author chiangyang
#[tauri::command]
pub fn get_run(run_id: String, state: State<'_, AppState>) -> AppResult<Value> {
    let row = {
        let store = state
            .store
            .lock()
            .map_err(|_| AppError::new(ErrorCode::InternalError, "store lock"))?;
        store.get_run(&run_id)?.ok_or_else(|| {
            AppError::new(ErrorCode::RunNotFound, format!("run not found: {run_id}"))
        })?
    };
    let def = load_def_for(&state, &row.pipeline_id)?;
    let store = state
        .store
        .lock()
        .map_err(|_| AppError::new(ErrorCode::InternalError, "store lock"))?;
    let gates = store.list_gate_results(&run_id)?;
    let cmds = store.list_command_runs(&run_id)?;
    let events = store.list_run_events(&run_id)?;
    let event_values: Vec<Value> = events
        .iter()
        .map(|e| {
            json!({
                "id": e.id, "ts": e.ts, "kind": e.kind,
                "payload": serde_json::from_str::<Value>(&e.payload_json).unwrap_or(json!({}))
            })
        })
        .collect();
    Ok(json!({
        "run": run_value(&def, &row),
        "gateResults": gates.iter().map(gate_value).collect::<Vec<_>>(),
        "commands": cmds.iter().map(command_value).collect::<Vec<_>>(),
        "events": event_values,
    }))
}

/// 列出某次运行的门禁结果（`gate_value` 结构），按记录 id 升序。
///
/// @author chiangyang
#[tauri::command]
pub fn list_gate_results(run_id: String, state: State<'_, AppState>) -> AppResult<Vec<Value>> {
    let store = state
        .store
        .lock()
        .map_err(|_| AppError::new(ErrorCode::InternalError, "store lock"))?;
    let rows = store.list_gate_results(&run_id)?;
    Ok(rows.iter().map(gate_value).collect())
}

/// 列出某次运行的命令执行记录（`command_value` 结构，含完整输出 `output`）。
///
/// @author chiangyang
#[tauri::command]
pub fn list_command_runs(run_id: String, state: State<'_, AppState>) -> AppResult<Vec<Value>> {
    let store = state
        .store
        .lock()
        .map_err(|_| AppError::new(ErrorCode::InternalError, "store lock"))?;
    let rows = store.list_command_runs(&run_id)?;
    Ok(rows.iter().map(command_value).collect())
}

/// 向活跃运行的 actor 发送控制命令。运行未激活（不在 `active_runs` 表中，通常已结束）
/// 或通道已关闭均返回 `RUN_STATE_INVALID`。
///
/// @author chiangyang
fn send_cmd(state: &State<'_, AppState>, run_id: &str, cmd: RunCommand) -> AppResult<()> {
    let map = state
        .active_runs
        .lock()
        .map_err(|_| AppError::new(ErrorCode::InternalError, "runs lock"))?;
    let tx = map.get(run_id).ok_or_else(|| {
        AppError::new(
            ErrorCode::RunStateInvalid,
            format!("run is not active: {run_id}"),
        )
    })?;
    tx.send(cmd)
        .map_err(|_| AppError::new(ErrorCode::RunStateInvalid, "run channel closed"))
}

/// 请求取消运行（`RunCommand::Cancel`，由 actor 完成终态落库）。
///
/// @author chiangyang
#[tauri::command]
pub fn cancel_run(run_id: String, state: State<'_, AppState>) -> AppResult<()> {
    send_cmd(&state, &run_id, RunCommand::Cancel)
}

/// 回答澄清问题：`text` 作为反馈重入当前阶段；回答全为空白返回 `VALIDATION_FAILED`。
///
/// @author chiangyang
#[tauri::command]
pub fn answer_clarification(
    run_id: String,
    text: String,
    state: State<'_, AppState>,
) -> AppResult<()> {
    if text.trim().is_empty() {
        return Err(AppError::new(
            ErrorCode::ValidationFailed,
            "answer is empty",
        ));
    }
    send_cmd(&state, &run_id, RunCommand::Answer(text))
}

/// 处理人工检查点：`action_id` 为 `confirm` / `accept` / `accept_blocked` 或打回目标阶段 id，
/// `text` 为随动作提交的说明。
///
/// @author chiangyang
#[tauri::command]
pub fn resolve_checkpoint(
    run_id: String,
    action_id: String,
    text: String,
    state: State<'_, AppState>,
) -> AppResult<()> {
    send_cmd(&state, &run_id, RunCommand::Checkpoint { action_id, text })
}

/// 恢复 `interrupted` 状态的运行：重建 actor 上下文（新的会话表与命令通道）后在后台续跑。
/// 续跑直接在项目根目录执行，不重建原运行的 worktree。运行不存在返回 `RUN_NOT_FOUND`；
/// 非中断态或已在 `active_runs` 中返回 `RUN_STATE_INVALID`。
///
/// @author chiangyang
#[tauri::command]
pub fn resume_run(run_id: String, app: AppHandle, state: State<'_, AppState>) -> AppResult<()> {
    let row = {
        let store = state
            .store
            .lock()
            .map_err(|_| AppError::new(ErrorCode::InternalError, "store lock"))?;
        store.get_run(&run_id)?.ok_or_else(|| {
            AppError::new(ErrorCode::RunNotFound, format!("run not found: {run_id}"))
        })?
    };
    let run_state: RunState = serde_json::from_str(&row.state_json)
        .map_err(|e| AppError::new(ErrorCode::InternalError, format!("run state parse: {e}")))?;
    if run_state.status != RunStatus::Interrupted {
        return Err(AppError::new(
            ErrorCode::RunStateInvalid,
            "only interrupted runs can be resumed",
        ));
    }
    if state
        .active_runs
        .lock()
        .map(|m| m.contains_key(&run_id))
        .unwrap_or(false)
    {
        return Err(AppError::new(
            ErrorCode::RunStateInvalid,
            "run already active",
        ));
    }
    let def = load_def_for(&state, &row.pipeline_id)?;
    let Some(skill) = crate::cmd::skill::resolve_active_skill_dir(&state) else {
        return Err(AppError::new(ErrorCode::SkillNotReady, "skill not ready"));
    };
    let proj = {
        let store = state
            .store
            .lock()
            .map_err(|_| AppError::new(ErrorCode::InternalError, "store lock"))?;
        store.get_project(row.project_id)?.ok_or_else(|| {
            AppError::new(
                ErrorCode::ProjectNotFound,
                format!("project not found: {}", row.project_id),
            )
        })?
    };
    let project_root = PathBuf::from(&proj.path);
    let (tx, rx) = unbounded_channel::<RunCommand>();
    {
        let mut map = state
            .active_runs
            .lock()
            .map_err(|_| AppError::new(ErrorCode::InternalError, "runs lock"))?;
        map.insert(run_id.clone(), tx.clone());
    }
    let ctx = ActorContext {
        app,
        handle: state.clone_handle(),
        run_id: run_id.clone(),
        project_id: row.project_id,
        project_root,
        main_root: PathBuf::from(&proj.path),
        project_name: proj.name.clone(),
        skill_dir: skill,
        data_dir: state.data_dir.clone(),
        worktree: false,
        agent_id: row.agent_id.clone(),
        model: row.model.clone(),
        permission: row.permission.clone(),
        requirement: row.requirement.clone(),
        sessions: Arc::new(Mutex::new(HashMap::new())),
        cancel_slot: Arc::new(Mutex::new(None)),
        task_fail_counts: Arc::new(Mutex::new(HashMap::new())),
        tx: tx.clone(),
    };
    tauri::async_runtime::spawn(async move {
        let _ = tx.send(RunCommand::Resume);
        run_actor(ctx, def, run_state, rx).await;
    });
    Ok(())
}

/// 需人工介入时的处置：`action` 为 `retry_stage` / `treat_as_clarification` / `treat_as_done` /
/// `skip_gate`，`text` 为可选说明。
///
/// @author chiangyang
#[tauri::command]
pub fn resolve_attention(
    run_id: String,
    action: String,
    text: Option<String>,
    state: State<'_, AppState>,
) -> AppResult<()> {
    send_cmd(&state, &run_id, RunCommand::Attention { action, text })
}

/// 熔断后重置断路器并携带用户新指引 `guidance`；指引全为空白返回 `VALIDATION_FAILED`。
///
/// @author chiangyang
#[tauri::command]
pub fn reset_breaker(
    run_id: String,
    guidance: String,
    state: State<'_, AppState>,
) -> AppResult<()> {
    if guidance.trim().is_empty() {
        return Err(AppError::new(
            ErrorCode::ValidationFailed,
            "guidance is empty",
        ));
    }
    send_cmd(&state, &run_id, RunCommand::ResetBreaker(guidance))
}

/// 文本分片：从 `offset`（字符偏移）起切 `max_chars` 个字符；返回 (chunk, eof)。
/// 按字符而非字节切分，避免把多字节 UTF-8 字符截成乱码。
///
/// @author chiangyang
pub fn slice_chunk(text: &str, offset: usize, max_chars: usize) -> (String, bool) {
    let chars: Vec<char> = text.chars().collect();
    if offset >= chars.len() {
        return (String::new(), true);
    }
    let end = (offset + max_chars).min(chars.len());
    (chars[offset..end].iter().collect(), end >= chars.len())
}

/// 回滚到指定阶段（`RunCommand::Rollback`），其后所有阶段的状态被清空。
///
/// @author chiangyang
#[tauri::command]
pub fn rollback_run(run_id: String, stage_id: String, state: State<'_, AppState>) -> AppResult<()> {
    send_cmd(&state, &run_id, RunCommand::Rollback(stage_id))
}

/// 清理某次运行的 worktree 目录（存在才删除）；`delete_branch` 为真时再删除其
/// `workbench/<run_id>` 分支。运行或所属项目不存在返回相应错误码。
///
/// @author chiangyang
#[tauri::command]
pub fn cleanup_worktree(
    run_id: String,
    delete_branch: bool,
    state: State<'_, AppState>,
) -> AppResult<()> {
    let row = {
        let store = state
            .store
            .lock()
            .map_err(|_| AppError::new(ErrorCode::InternalError, "store lock"))?;
        store.get_run(&run_id)?.ok_or_else(|| {
            AppError::new(ErrorCode::RunNotFound, format!("run not found: {run_id}"))
        })?
    };
    let proj = {
        let store = state
            .store
            .lock()
            .map_err(|_| AppError::new(ErrorCode::InternalError, "store lock"))?;
        store.get_project(row.project_id)?.ok_or_else(|| {
            AppError::new(
                ErrorCode::ProjectNotFound,
                format!("project not found: {}", row.project_id),
            )
        })?
    };
    let root = PathBuf::from(&proj.path);
    let wt = state
        .data_dir
        .join("worktrees")
        .join(format!("proj-{}", row.project_id))
        .join(&run_id);
    if wt.exists() {
        crate::gitx::worktree_remove(&root, &wt)?;
    }
    if delete_branch {
        crate::gitx::branch_delete(&root, &format!("workbench/{run_id}"))?;
    }
    Ok(())
}

/// 分片读取命令执行输出：`offset` 为字符偏移，每片最多 4000 字符，返回 `{chunk, eof}`。
/// 记录不存在返回 `LOG_NOT_FOUND`。
///
/// @author chiangyang
#[tauri::command]
pub fn read_command_output(
    command_id: i64,
    offset: usize,
    state: State<'_, AppState>,
) -> AppResult<Value> {
    let row = {
        let store = state
            .store
            .lock()
            .map_err(|_| AppError::new(ErrorCode::InternalError, "store lock"))?;
        store.get_command_run(command_id)?
    }
    .ok_or_else(|| {
        AppError::new(
            ErrorCode::LogNotFound,
            format!("command run not found: {command_id}"),
        )
    })?;
    let (chunk, eof) = slice_chunk(&row.output, offset, 4000);
    Ok(json!({"chunk": chunk, "eof": eof}))
}

/// 分片读取 agent 进程日志（数据目录 `logs/<process_run_id>.log`）；分片规则同
/// `read_command_output`。日志文件不存在或不可读返回 `LOG_NOT_FOUND`。
///
/// @author chiangyang
#[tauri::command]
pub fn read_agent_log(
    process_run_id: String,
    offset: usize,
    state: State<'_, AppState>,
) -> AppResult<Value> {
    let path = state
        .data_dir
        .join("logs")
        .join(format!("{process_run_id}.log"));
    let Ok(text) = std::fs::read_to_string(&path) else {
        return Err(AppError::new(
            ErrorCode::LogNotFound,
            format!("agent log not found: {process_run_id}"),
        ));
    };
    let (chunk, eof) = slice_chunk(&text, offset, 4000);
    Ok(json!({"chunk": chunk, "eof": eof}))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slice_chunk_handles_offsets_and_unicode() {
        let text = "abcdef中文";
        let (c, eof) = slice_chunk(text, 0, 3);
        assert_eq!(c, "abc");
        assert!(!eof);
        let (c2, eof2) = slice_chunk(text, 6, 10);
        assert_eq!(c2, "中文");
        assert!(eof2);
        let (c3, eof3) = slice_chunk(text, 100, 10);
        assert_eq!(c3, "");
        assert!(eof3);
    }

    #[test]
    fn run_value_builds_from_state_and_row() {
        let def = crate::pipeline::builtin::builtin_specpilot().unwrap();
        let st = RunState::initial(&def, "r-1");
        let row = RunRow {
            id: "r-1".into(),
            project_id: 1,
            requirement: "做一个待办".into(),
            title: "待办".into(),
            pipeline_id: "specpilot".into(),
            agent_id: "claude".into(),
            model: None,
            permission: "workspace_auto".into(),
            status: "queued".into(),
            state_json: serde_json::to_string(&st).unwrap(),
            created_at: 1,
            updated_at: 1,
        };
        let v = run_value(&def, &row);
        assert_eq!(v["id"], "r-1");
        assert_eq!(v["status"], "queued");
        assert_eq!(v["stages"].as_array().unwrap().len(), 19);
        assert_eq!(v["requirement"], "做一个待办");
    }
}
