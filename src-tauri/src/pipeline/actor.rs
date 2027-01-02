//! 流水线 RunActor：把引擎 Effect 接到真实副作用（Agent 子进程、命令执行、门禁评估、
//! 检查点事件、事件推送与持久化）。每个运行一个 tokio 任务，外部命令经 mpsc 进入。
//!
//! @author chiangyang

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::{json, Value};
use tauri::AppHandle;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::sync::mpsc::UnboundedSender;

use crate::agent::event::AgentEvent;
use crate::agent::login::is_auth_error;
use crate::agent::spawn::{build_args, prepare};
use crate::agent::Parser;
use crate::app_state::AppHandleState;
use crate::gate::evaluate::{blocked_handled, spec_for_preset};
use crate::gate::markdown::{extract_section, normalize_newlines, table_rows, task_ids};
use crate::gate::report::DOC_BLOCKED_ACCEPTED_PREFIX;
use crate::gate::spec::{GateContext, GateSpec};
use crate::gitx;
use crate::pipeline::definition::{PipelineDefinition, Stage};
use crate::pipeline::engine::{Effect, RunCommand, RunState, RunStatus, StageOutcome};
use crate::pipeline::status_block::{parse_status_block, StatusKind};
use crate::pipeline::template::{render, ProjectCommands, TemplateContext};
use crate::platform::cli_find::{cli_name, find_cli};
use crate::platform::env::{build_agent_env, build_base_env, current_env};

/// 单次运行的 actor 上下文：应用句柄、项目 / skill / 数据路径、agent 配置，以及跨阶段共享的会话表与取消槽位。
///
/// @author chiangyang
#[derive(Clone)]
pub struct ActorContext {
    pub app: AppHandle,
    /// 共享应用状态（store、活动运行表等）。
    pub handle: AppHandleState,
    pub run_id: String,
    pub project_id: i64,
    pub project_root: PathBuf,
    /// 原始项目根：worktree 运行时 `project_root` 指向 worktree，`Stage.cwd = "project"` 仍用此路径。
    pub main_root: PathBuf,
    pub project_name: String,
    /// skill 目录：`{{skill:<rel>}}` 的根。
    pub skill_dir: PathBuf,
    /// 应用数据目录：agent 准备产物与运行隔离目录的根。
    pub data_dir: PathBuf,
    /// 是否在 git worktree 中运行；为真时阶段产物通过后自动快照提交。
    pub worktree: bool,
    /// agent 标识（`claude` / `codex` / `deepseek`），决定 CLI 名、参数构造与输出解析。
    pub agent_id: String,
    pub model: Option<String>,
    /// agent 权限模式（透传给 CLI，如 `full_auto`）。
    pub permission: String,
    pub requirement: String,
    /// 阶段 id → 上次会话 id，供带反馈重入或 `reuse:<id>` 续接会话。
    pub sessions: Arc<Mutex<HashMap<String, String>>>,
    /// 当前 agent 子进程的取消标志槽位；`Effect::StopAgent` 置位其中的标志。
    pub cancel_slot: Arc<Mutex<Option<Arc<AtomicBool>>>>,
    /// 逐任务验证失败计数：键为 `<阶段 id>:<任务 id>`。
    pub task_fail_counts: Arc<Mutex<HashMap<String, u32>>>,
    /// 向运行主循环回送 `RunCommand` 的通道。
    pub tx: UnboundedSender<RunCommand>,
}

/// 本地日期 `YYYY-MM-DD`，供 `{{run.date}}` 使用。
///
/// @author chiangyang
fn today() -> String {
    chrono::Local::now().format("%Y-%m-%d").to_string()
}

/// 运行状态的 snake_case 文本（与 `RunStatus` 的 serde 表示一致），用于存储与事件载荷。
///
/// @author chiangyang
fn status_str(s: RunStatus) -> &'static str {
    match s {
        RunStatus::Queued => "queued",
        RunStatus::Running => "running",
        RunStatus::WaitingCheckpoint => "waiting_checkpoint",
        RunStatus::NeedsAttention => "needs_attention",
        RunStatus::Tripped => "tripped",
        RunStatus::Interrupted => "interrupted",
        RunStatus::Cancelled => "cancelled",
        RunStatus::Delivered => "delivered",
        RunStatus::Failed => "failed",
    }
}

/// 构造推送给前端的 run 载荷。
///
/// @author chiangyang
pub fn run_payload(def: &PipelineDefinition, state: &RunState) -> Value {
    let stages: Vec<Value> = def
        .stages
        .iter()
        .enumerate()
        .map(|(i, s)| {
            let ss = &state.stages[i];
            json!({
                "stageId": s.id,
                "name": s.name,
                "kind": s.kind,
                "entry": s.entry.clone().unwrap_or_else(|| "normal".into()),
                "uiGroup": s.ui_group.clone().unwrap_or_else(|| s.id.clone()),
                "status": serde_json::to_value(ss.status).unwrap_or(json!("pending")),
                "attempt": ss.attempt,
                "endStatus": ss.end_status,
                "taskId": ss.task_id,
            })
        })
        .collect();
    json!({
        "id": state.id,
        "status": state.status,
        "statusText": status_str(state.status),
        "currentStageId": state.current_stage_id(def),
        "rounds": state.rounds,
        "tripped": state.tripped,
        "waiting": state.waiting,
        "requireAssumptions": state.require_assumptions,
        "lastGuidance": state.last_guidance,
        "pipelineId": def.meta.id,
        "pipelineVersion": def.meta.version,
        "maxFixRounds": def.meta.max_fix_rounds,
        "stages": stages,
    })
}

/// 把完整 `RunState` 序列化后写入 store 的 run 记录（任何失败均静默）。
///
/// @author chiangyang
fn persist_state(handle: &AppHandleState, state: &RunState) {
    let json = serde_json::to_string(state).unwrap_or_else(|_| "{}".to_string());
    if let Ok(store) = handle.store.lock() {
        let _ = store.update_run(&state.id, status_str(state.status), &json);
    }
}

/// 推送 `RUN_UPDATED` 事件，载荷为 `{"run": run_payload}`。
///
/// @author chiangyang
fn emit_run(ctx: &ActorContext, def: &PipelineDefinition, state: &RunState) {
    let _ = crate::events::emit_run(
        &ctx.app,
        crate::events::RUN_UPDATED,
        Some(&ctx.run_id),
        json!({"run": run_payload(def, state)}),
    );
}

/// 把阶段结果包装为 `RunCommand::Outcome` 回送主循环。
///
/// @author chiangyang
fn send_outcome(ctx: &ActorContext, outcome: StageOutcome) {
    let _ = ctx.tx.send(RunCommand::Outcome(outcome));
}

/// 读取当前项目的 store 行；锁失败或项目不存在时为 `None`。
///
/// @author chiangyang
fn project_row(ctx: &ActorContext) -> Option<crate::store::ProjectRow> {
    ctx.handle
        .store
        .lock()
        .ok()
        .and_then(|s| s.get_project(ctx.project_id).ok().flatten())
}

/// 从项目配置取出 build / lint / test 命令；空白字符串视为未配置。
///
/// @author chiangyang
fn project_commands(ctx: &ActorContext) -> ProjectCommands {
    match project_row(ctx) {
        Some(row) => ProjectCommands {
            build: row.commands_build.filter(|s| !s.trim().is_empty()),
            lint: row.commands_lint.filter(|s| !s.trim().is_empty()),
            test: row.commands_test.filter(|s| !s.trim().is_empty()),
        },
        None => ProjectCommands::default(),
    }
}

/// 取字符串末尾至多 `max_chars` 个字符；按字符而非字节截取，避免切坏 UTF-8。
///
/// @author chiangyang
fn tail_text(s: &str, max_chars: usize) -> String {
    let chars: Vec<char> = s.chars().collect();
    if chars.len() <= max_chars {
        return s.to_string();
    }
    chars[chars.len() - max_chars..].iter().collect()
}

/// 在 `cwd` 通过系统 shell 执行命令，返回 `(退出码, stdout 与 stderr 合并的文本)`；
/// 超时或无法执行时返回 `Err`（文本信息）。
///
/// @author chiangyang
async fn run_shell_command(
    cmd: &str,
    cwd: &Path,
    timeout_secs: u64,
) -> Result<(i32, String), String> {
    let env = build_base_env(&current_env());
    let out =
        crate::platform::proc::run_shell(cmd, cwd, &env, Duration::from_secs(timeout_secs)).await?;
    let mut text = out.stdout;
    if !out.stderr.is_empty() {
        if !text.is_empty() {
            text.push('\n');
        }
        text.push_str(&out.stderr);
    }
    Ok((out.exit_code, text))
}

/// 运行级主循环：收到 RunCommand → 引擎状态转换 → 持久化 → 推送事件 → 执行 Effect。
///
/// @author chiangyang
pub async fn run_actor(
    ctx: ActorContext,
    def: PipelineDefinition,
    initial: RunState,
    mut rx: tokio::sync::mpsc::UnboundedReceiver<RunCommand>,
) {
    let mut state = initial;
    loop {
        let Some(cmd) = rx.recv().await else { break };
        // 转换前记下刚通过的阶段：转换后 current 已前移，无法再从状态得知是哪个阶段产出了文件
        let passed_stage: Option<String> =
            if matches!(&cmd, RunCommand::Outcome(StageOutcome::Passed)) {
                state.current.map(|i| def.stages[i].id.clone())
            } else {
                None
            };
        let (next, effects) = crate::pipeline::engine::transition(&state, &def, cmd);
        state = next;
        persist_state(&ctx.handle, &state);
        if let Ok(store) = ctx.handle.store.lock() {
            let _ = store.insert_run_event(
                &ctx.run_id,
                "transition",
                &json!({
                    "status": status_str(state.status),
                    "currentStageId": state.current_stage_id(&def),
                    "tripped": state.tripped,
                    "waiting": state.waiting,
                }),
            );
        }
        emit_run(&ctx, &def, &state);
        // worktree 运行：阶段产物通过后在 worktree 内快照提交（仅 worktree；主工作区不自动提交）
        if ctx.worktree {
            if let Some(stage_id) = &passed_stage {
                if let Some(stage) = def.stages.iter().find(|s| &s.id == stage_id) {
                    if !stage.outputs.is_empty() {
                        let _ = gitx::commit_snapshot(&ctx.project_root, &stage.id, &stage.name);
                    }
                }
            }
        }
        execute_effects(&ctx, &def, &state, effects).await;
        if matches!(state.status, RunStatus::Delivered | RunStatus::Cancelled) {
            break;
        }
    }
    if let Ok(mut map) = ctx.handle.active_runs.lock() {
        map.remove(&ctx.run_id);
    }
}

/// 依次执行引擎产出的 Effect；阶段执行类 Effect 放入独立 tokio 任务，不阻塞主循环。
///
/// @author chiangyang
async fn execute_effects(
    ctx: &ActorContext,
    def: &PipelineDefinition,
    state: &RunState,
    effects: Vec<Effect>,
) {
    for effect in effects {
        // StartStage / RunTaskCheck 可能耗时很久，放入独立任务以便主循环继续接收 Cancel 等命令
        match effect {
            Effect::StartStage {
                stage_id,
                attempt,
                feedback,
            } => {
                let ctx2 = ctx.clone();
                let def2 = def.clone();
                let st = state.clone();
                tokio::spawn(async move {
                    start_stage(ctx2, def2, st, stage_id, attempt, feedback).await;
                });
            }
            Effect::RunTaskCheck { stage_id, task_id } => {
                let ctx2 = ctx.clone();
                let def2 = def.clone();
                let st = state.clone();
                tokio::spawn(async move {
                    run_task_check(ctx2, def2, st, stage_id, task_id).await;
                });
            }
            Effect::OpenCheckpoint { stage_id } => {
                let payload = build_checkpoint_payload(ctx, def, state, &stage_id);
                if let Ok(store) = ctx.handle.store.lock() {
                    let _ = store.insert_run_event(
                        &ctx.run_id,
                        "checkpoint",
                        &json!({"stageId": stage_id}),
                    );
                }
                let _ = crate::events::emit_run(
                    &ctx.app,
                    crate::events::CHECKPOINT_PENDING,
                    Some(&ctx.run_id),
                    payload,
                );
            }
            Effect::Emit { event, payload } => {
                let _ = crate::events::emit_run(&ctx.app, &event, Some(&ctx.run_id), payload);
            }
            Effect::StopAgent => {
                if let Ok(slot) = ctx.cancel_slot.lock() {
                    if let Some(flag) = slot.as_ref() {
                        flag.store(true, Ordering::SeqCst);
                    }
                }
            }
            Effect::RunFinished => {}
        }
    }
}

/// 阶段执行入口：先检查 `when` 条件（不满足则跳过），再按 kind 分派到门禁 / 命令 / agent 执行。
///
/// @author chiangyang
async fn start_stage(
    ctx: ActorContext,
    def: PipelineDefinition,
    state: RunState,
    stage_id: String,
    attempt: u32,
    feedback: Option<String>,
) {
    let Some(stage) = def.stages.iter().find(|s| s.id == stage_id).cloned() else {
        send_outcome(&ctx, StageOutcome::Failed("阶段不存在".into()));
        return;
    };
    // when 条件（v1 支持 git_repo）
    for cond in &stage.when {
        if cond == "git_repo" && !gitx::is_repo(&ctx.project_root) {
            send_outcome(&ctx, StageOutcome::Skipped("CONDITION_NOT_MET".into()));
            return;
        }
    }
    match stage.kind.as_str() {
        "gate" => run_gate_stage(ctx, state, stage, attempt).await,
        "command" => run_command_stage(ctx, state, stage, attempt).await,
        "agent" | "review" => run_agent_stage(ctx, state, stage, attempt, feedback).await,
        "checkpoint" => {}
        other => send_outcome(&ctx, StageOutcome::Failed(format!("未知阶段类型：{other}"))),
    }
}

/// 门禁阶段规格：`gate` 字段给 preset 名（缺省 `gate1`），`[stages.gates]` 的声明式字段可覆盖/补充规则。
///
/// @author chiangyang
fn gate_stage_spec(stage: &Stage) -> (String, GateSpec) {
    let gate_name = stage.gate.clone().unwrap_or_else(|| "gate1".into());
    // 未知 preset 退化为默认空规格（除后续声明式字段覆盖外无任何规则）
    let mut spec = spec_for_preset(&gate_name).unwrap_or_else(|| GateSpec {
        id: gate_name.clone(),
        ..Default::default()
    });
    apply_gate_config(&mut spec, stage);
    (gate_name, spec)
}

/// 后置门禁规格（`[stages.gates]`）：agent / command 阶段通过后评估，无该配置时返回 `None`。
/// `preset` 取预置门禁；缺省时以阶段 id 作为门禁名（纯声明式规则的门禁）。声明式字段可覆盖预置规则。
///
/// @author chiangyang
fn post_gate_spec(stage: &Stage) -> Option<(String, GateSpec)> {
    let cfg = stage.gates.as_ref()?;
    let (gate_name, mut spec) = match cfg.preset.as_deref() {
        Some(p) => (
            p.to_string(),
            spec_for_preset(p).unwrap_or_else(|| GateSpec {
                id: p.to_string(),
                ..Default::default()
            }),
        ),
        None => (
            stage.id.clone(),
            GateSpec {
                id: stage.id.clone(),
                ..Default::default()
            },
        ),
    };
    apply_gate_config(&mut spec, stage);
    Some((gate_name, spec))
}

/// 规范化门禁规则里的文档路径：TOML 中带 `docs/` 前缀书写，而门禁评估以 docs 目录为基准，故去掉前缀。
///
/// @author chiangyang
fn normalize_doc_path(p: &str) -> String {
    p.trim().trim_start_matches("docs/").to_string()
}

/// 把 `[stages.gates]` 的声明式字段（与 `gate::spec::GateSpec` 对应）叠加到门禁规格上；
/// preset 已给出的规则组可被这些字段整组覆盖。
///
/// @author chiangyang
fn apply_gate_config(spec: &mut GateSpec, stage: &Stage) {
    let Some(cfg) = stage.gates.as_ref() else {
        return;
    };
    if let Some(files) = &cfg.required_files {
        spec.required_files = files.iter().map(|f| normalize_doc_path(f)).collect();
    }
    if let Some(rules) = &cfg.required_headings {
        spec.required_headings = rules
            .iter()
            .map(|r| {
                let mut r = r.clone();
                r.file = normalize_doc_path(&r.file);
                r
            })
            .collect();
    }
    if let Some(rules) = &cfg.non_empty_columns {
        spec.non_empty_columns = rules
            .iter()
            .map(|r| {
                let mut r = r.clone();
                r.file = normalize_doc_path(&r.file);
                r
            })
            .collect();
    }
    if let Some(rules) = &cfg.non_empty_sections {
        spec.non_empty_sections = rules
            .iter()
            .map(|r| {
                let mut r = r.clone();
                r.file = normalize_doc_path(&r.file);
                r
            })
            .collect();
    }
    if let Some(rules) = &cfg.mentions {
        spec.mentions = rules
            .iter()
            .map(|r| {
                let mut r = r.clone();
                r.file = normalize_doc_path(&r.file);
                r
            })
            .collect();
    }
    if let Some(cov) = &cfg.coverage {
        let mut c = cov.clone();
        c.matrix_file = normalize_doc_path(&c.matrix_file);
        if let Some(iface) = &mut c.check_interfaces {
            iface.design_file = normalize_doc_path(&iface.design_file);
        }
        if let Some(tm) = &mut c.task_map_file {
            *tm = normalize_doc_path(tm);
        }
        spec.coverage = Some(c);
    }
    if let Some(rep) = &cfg.report {
        let mut r = rep.clone();
        r.file = normalize_doc_path(&r.file);
        spec.report = Some(r);
    }
    if let Some(file) = &cfg.unchecked_tasks_file {
        spec.unchecked_tasks_file = Some(normalize_doc_path(file));
    }
    if let Some(files) = &cfg.self_check_files {
        spec.self_check_files = files.iter().map(|f| normalize_doc_path(f)).collect();
    }
}

/// 评估一道门禁并落库 `gate_results`、推送 `gate://result`；返回 `Passed` 或 `Failed`（附问题列表）。
///
/// @author chiangyang
fn evaluate_gate(
    ctx: &ActorContext,
    state: &RunState,
    stage: &Stage,
    attempt: u32,
    gate_name: &str,
    spec: &GateSpec,
) -> StageOutcome {
    let gctx = GateContext {
        root: ctx.project_root.clone(),
        docs: ctx.project_root.join("docs"),
        tripped: state.tripped,
        require_assumptions: state.require_assumptions,
    };
    let started = Instant::now();
    let report = crate::gate::evaluate(spec, &gctx);
    let duration_ms = started.elapsed().as_millis() as i64;
    let problems_json = serde_json::to_string(&report.problems).unwrap_or_else(|_| "[]".into());
    if let Ok(store) = ctx.handle.store.lock() {
        let _ = store.insert_gate_result(
            &ctx.run_id,
            &stage.id,
            attempt as i64,
            gate_name,
            report.passed,
            &problems_json,
            None,
            Some(duration_ms),
        );
    }
    let _ = crate::events::emit_run(
        &ctx.app,
        crate::events::GATE_RESULT,
        Some(&ctx.run_id),
        json!({
            "runId": ctx.run_id, "stageId": stage.id, "attempt": attempt,
            "gateKind": gate_name, "passed": report.passed,
            "problems": report.problems, "durationMs": duration_ms
        }),
    );
    if report.passed {
        StageOutcome::Passed
    } else {
        let mut msg = String::from("门禁未通过：");
        for p in &report.problems {
            msg.push_str(&format!("\n- {} {}", p.code, p.params));
        }
        StageOutcome::Failed(msg)
    }
}

/// 阶段通过后的后置门禁：仅当原结果为 `Passed` 且阶段声明了 `[stages.gates]` 时评估；
/// 未通过则改为 `Failed`（反馈 = 问题码与参数列表），交由引擎按 `on_fail` 回传。
///
/// @author chiangyang
fn apply_post_gate(
    ctx: &ActorContext,
    state: &RunState,
    stage: &Stage,
    attempt: u32,
    outcome: StageOutcome,
) -> StageOutcome {
    if !matches!(outcome, StageOutcome::Passed) {
        return outcome;
    }
    let Some((gate_name, spec)) = post_gate_spec(stage) else {
        return outcome;
    };
    evaluate_gate(ctx, state, stage, attempt, &gate_name, &spec)
}

/// 门禁阶段：按 preset 取规格（`gates.required_files` 可覆盖必需文件），评估后写入 store、推送事件，
/// 并按结果回传 `Passed` 或 `Failed`（附问题列表）。
///
/// @author chiangyang
async fn run_gate_stage(ctx: ActorContext, state: RunState, stage: Stage, attempt: u32) {
    let (gate_name, spec) = gate_stage_spec(&stage);
    let outcome = evaluate_gate(&ctx, &state, &stage, attempt, &gate_name, &spec);
    send_outcome(&ctx, outcome);
}

/// 命令阶段执行目录解析：`cwd = "project"` 取原始项目根；`"worktree"` 或缺省取运行根。
///
/// @author chiangyang
fn resolve_command_cwd(cwd_cfg: Option<&str>, main_root: &Path, run_root: &Path) -> PathBuf {
    match cwd_cfg.map(str::trim) {
        Some("project") => main_root.to_path_buf(),
        _ => run_root.to_path_buf(),
    }
}

/// 命令阶段：渲染命令模板并在项目根执行，写入命令运行记录、推送输出 / 结束事件；退出码 0 为通过
/// （若阶段声明了 `[stages.gates]` 后置门禁，再评估门禁）。
///
/// @author chiangyang
async fn run_command_stage(ctx: ActorContext, state: RunState, stage: Stage, attempt: u32) {
    let cmd_tpl = stage.command.clone().unwrap_or_default();
    let pcmds = project_commands(&ctx);
    let date = today();
    let tctx = TemplateContext {
        skill_dir: &ctx.skill_dir,
        project_root: &ctx.project_root,
        project_name: &ctx.project_name,
        commands: &pcmds,
        requirement: &ctx.requirement,
        run_id: &ctx.run_id,
        run_date: &date,
        run_summary: "",
        case_ids: "",
    };
    let rendered = match render(&cmd_tpl, &tctx) {
        Ok(s) => s.trim().to_string(),
        Err(e) => {
            send_outcome(
                &ctx,
                StageOutcome::Failed(format!("命令模板渲染失败：{}", e.message)),
            );
            return;
        }
    };
    let cwd_path = resolve_command_cwd(stage.cwd.as_deref(), &ctx.main_root, &ctx.project_root);
    let cwd = cwd_path.to_string_lossy().to_string();
    // 命令未配置（渲染后为空）：仍落一条记录，并按 COMMAND_NOT_CONFIGURED 跳过而非失败
    if rendered.is_empty() {
        if let Ok(store) = ctx.handle.store.lock() {
            if let Ok(id) = store.insert_command_run(&ctx.run_id, &stage.id, "", &cwd) {
                let _ = store.finish_command_run(id, None, 0, Some("COMMAND_NOT_CONFIGURED"), "");
            }
        }
        let _ = crate::events::emit_run(
            &ctx.app,
            crate::events::COMMAND_FINISHED,
            Some(&ctx.run_id),
            json!({"runId": ctx.run_id, "stageId": stage.id, "skipped": "COMMAND_NOT_CONFIGURED", "exitCode": null, "durationMs": 0}),
        );
        send_outcome(&ctx, StageOutcome::Skipped("COMMAND_NOT_CONFIGURED".into()));
        return;
    }
    let cmd_id = ctx
        .handle
        .store
        .lock()
        .ok()
        .and_then(|s| {
            s.insert_command_run(&ctx.run_id, &stage.id, &rendered, &cwd)
                .ok()
        })
        .unwrap_or(0);
    let started = Instant::now();
    let timeout = stage.timeout_secs.unwrap_or(600);
    match run_shell_command(&rendered, &cwd_path, timeout).await {
        Ok((exit_code, text)) => {
            let duration = started.elapsed().as_millis() as i64;
            if let Ok(store) = ctx.handle.store.lock() {
                let _ =
                    store.finish_command_run(cmd_id, Some(exit_code as i64), duration, None, &text);
            }
            let _ = crate::events::emit_run(
                &ctx.app,
                crate::events::COMMAND_OUTPUT,
                Some(&ctx.run_id),
                json!({"runId": ctx.run_id, "stageId": stage.id, "commandId": cmd_id, "stream": "combined", "chunk": tail_text(&text, 4000)}),
            );
            let _ = crate::events::emit_run(
                &ctx.app,
                crate::events::COMMAND_FINISHED,
                Some(&ctx.run_id),
                json!({"runId": ctx.run_id, "stageId": stage.id, "commandId": cmd_id, "exitCode": exit_code, "durationMs": duration}),
            );
            if exit_code == 0 {
                let outcome = apply_post_gate(&ctx, &state, &stage, attempt, StageOutcome::Passed);
                send_outcome(&ctx, outcome);
            } else {
                send_outcome(
                    &ctx,
                    StageOutcome::Failed(format!(
                        "命令 `{rendered}` 退出码 {exit_code}\n{}",
                        tail_text(&text, 1500)
                    )),
                );
            }
        }
        Err(e) => {
            let duration = started.elapsed().as_millis() as i64;
            if let Ok(store) = ctx.handle.store.lock() {
                let _ = store.finish_command_run(cmd_id, None, duration, None, &e);
            }
            let _ = crate::events::emit_run(
                &ctx.app,
                crate::events::COMMAND_FINISHED,
                Some(&ctx.run_id),
                json!({"runId": ctx.run_id, "stageId": stage.id, "commandId": cmd_id, "exitCode": null, "durationMs": duration}),
            );
            send_outcome(&ctx, StageOutcome::Failed(format!("命令执行失败：{e}")));
        }
    }
}

/// 读取 agent 输出并驱动一次回合；返回 (累积文本, fatal_error, completed, session_id, cancelled)。
///
/// @author chiangyang
struct AgentRunResult {
    /// 累积的正文增量（仅 `Text` 种类，不含推理文本）。
    text: String,
    /// 致命错误事件：`(code, message)`。
    fatal_error: Option<(String, String)>,
    /// 是否收到 agent 的 Completed 事件。
    completed: bool,
    /// agent 上报的会话 id，供后续续接。
    session_id: Option<String>,
    /// 是否被取消标志终止。
    cancelled: bool,
    /// 子进程退出状态是否为成功。
    exit_ok: bool,
    /// stderr 文本（仅保留前 8KB）。
    stderr: String,
}

/// 启动 agent 子进程跑完一个回合：定位 CLI、构造参数、经 stdin 送入提示词、逐行解析 stdout 事件并推送给前端，
/// 结束后等待进程退出并汇总为 `AgentRunResult`。CLI 未找到 / 准备失败 / spawn 失败时返回 `Err`。
///
/// @author chiangyang
async fn spawn_and_collect(
    ctx: &ActorContext,
    stage_id: &str,
    prompt: &str,
    resume_sid: Option<&str>,
    cwd: &Path,
) -> Result<AgentRunResult, String> {
    let exe = find_cli(cli_name(&ctx.agent_id), None)
        .ok_or_else(|| format!("agent CLI 未找到：{}", ctx.agent_id))?;
    // 预生成新会话 id（仅 claude 分支的 `--session-id` 使用）；实际会话 id 以 agent 上报的 SessionStarted 为准
    let new_sid = uuid::Uuid::new_v4().to_string();
    let dsh_patch = prepare(&ctx.agent_id, &ctx.data_dir, ctx.model.as_deref())?;
    let args = build_args(
        &ctx.agent_id,
        ctx.model.as_deref(),
        &ctx.permission,
        resume_sid,
        &new_sid,
        Some(&cwd.to_string_lossy()),
        dsh_patch.as_deref(),
    );
    let env = build_agent_env(&ctx.agent_id, &current_env());
    let mut child = crate::platform::proc::spawn_tree(&exe, &args, cwd, &env)
        .map_err(|e| format!("spawn 失败：{e}"))?;
    let mut stdin = child.stdin().take();
    let stdout = child.stdout().take();
    let stderr = child.stderr().take();
    let child = Arc::new(tokio::sync::Mutex::new(child));
    let cancel_flag = Arc::new(AtomicBool::new(false));
    // 登记到取消槽位：引擎的 Effect::StopAgent 会置位该标志
    if let Ok(mut slot) = ctx.cancel_slot.lock() {
        *slot = Some(cancel_flag.clone());
    }
    // 取消看门狗：每 100ms 检查取消标志，命中即杀子进程（保证读循环能因 EOF 结束）
    let killer = {
        let flag = cancel_flag.clone();
        let child_kill = child.clone();
        tokio::spawn(async move {
            loop {
                tokio::time::sleep(Duration::from_millis(100)).await;
                if flag.load(Ordering::SeqCst) {
                    let mut c = child_kill.lock().await;
                    let _ = c.start_kill();
                    break;
                }
            }
        })
    };

    // 提示词经 stdin 写入后关闭，而非作为命令行参数传递
    if let Some(mut sin) = stdin.take() {
        let _ = sin.write_all(prompt.as_bytes()).await;
        let _ = sin.write_all(b"\n").await;
        let _ = sin.shutdown().await;
    }

    // stderr 单独收集并限 8KB：仅用于鉴权失败识别与非零退出诊断，不需完整保留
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
    let mut parser = Parser::new(&ctx.agent_id);
    let mut completed = false;
    let mut fatal_error: Option<(String, String)> = None;
    let mut session_id: Option<String> = None;
    let app_handle = ctx.app.clone();
    // 前端按 `run:<运行 id>:<阶段 id>` 归并 agent 事件流
    let session_key = format!("run:{}:{}", ctx.run_id, stage_id);

    if let Some(so) = stdout {
        let mut reader = BufReader::new(so);
        let mut line = String::new();
        loop {
            line.clear();
            // EOF 或读错误即结束读循环
            match reader.read_line(&mut line).await {
                Ok(0) | Err(_) => break,
                Ok(_) => {}
            }
            // 取消后不再处理剩余输出（进程由看门狗杀掉，随后以 EOF 结束）
            if cancel_flag.load(Ordering::SeqCst) {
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
                            session_id = Some(sid.clone());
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
                let _ = crate::events::emit_agent(&app_handle, &session_key, seq, &ev);
            }
        }
    }

    let status = {
        let mut c = child.lock().await;
        c.wait().await.ok()
    };
    killer.abort();
    let stderr_text = stderr_task.await.unwrap_or_default();
    let cancelled = cancel_flag.load(Ordering::SeqCst);

    Ok(AgentRunResult {
        text: acc,
        fatal_error,
        completed,
        session_id,
        cancelled,
        exit_ok: status.map(|s| s.success()).unwrap_or(false),
        stderr: stderr_text,
    })
}

/// 为 `context_dir` 隔离准备输入目录：把 `stage.inputs` 从项目拷入 `<data_dir>/runs/<run>/ctx/<stage>/`，
/// 并写入 `stage_inputs` 事件（含缺失与可选标记）。返回该目录路径。
///
/// @author chiangyang
fn prepare_context_dir(ctx: &ActorContext, stage: &Stage) -> Result<PathBuf, String> {
    let dir = ctx
        .data_dir
        .join("runs")
        .join(&ctx.run_id)
        .join("ctx")
        .join(&stage.id);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let mut files = Vec::new();
    for inp in &stage.inputs {
        // 输入以 `?` 结尾表示可选：缺失只标记 optionalMissing，不算错误
        let optional = inp.ends_with('?');
        let rel = inp.trim_end_matches('?');
        let src = ctx.project_root.join(rel);
        let dst = dir.join(rel);
        if src.is_file() {
            if let Some(p) = dst.parent() {
                let _ = std::fs::create_dir_all(p);
            }
            std::fs::copy(&src, &dst).map_err(|e| format!("copy {rel}: {e}"))?;
            let bytes = std::fs::metadata(&dst).map(|m| m.len()).unwrap_or(0);
            files.push(
                json!({"path": rel, "origin": "project", "bytes": bytes, "optionalMissing": false}),
            );
        } else {
            files.push(json!({"path": rel, "origin": "project", "optionalMissing": optional, "missing": true}));
        }
    }
    if let Ok(store) = ctx.handle.store.lock() {
        let _ = store.insert_run_event(
            &ctx.run_id,
            "stage_inputs",
            &json!({"stageId": stage.id, "dir": dir.to_string_lossy(), "files": files}),
        );
    }
    Ok(dir)
}

/// 隔离回合结束后，把阶段声明且实际生成的输出从隔离目录拷回项目；返回成功拷回的输出路径。
///
/// @author chiangyang
fn copy_outputs_back(ctx: &ActorContext, stage: &Stage, dir: &Path) -> Vec<String> {
    let mut copied = Vec::new();
    for out in &stage.outputs {
        let src = dir.join(out);
        if src.is_file() {
            let dst = ctx.project_root.join(out);
            if let Some(p) = dst.parent() {
                let _ = std::fs::create_dir_all(p);
            }
            if std::fs::copy(&src, &dst).is_ok() {
                copied.push(out.clone());
            }
        }
    }
    copied
}

/// 渲染阶段提示词模板，并包裹阶段头（名称 / 编号 / 尝试次数）、产出清单与状态块收尾契约；有反馈时追加修复指令段。
///
/// @author chiangyang
fn build_prompt(
    ctx: &ActorContext,
    stage: &Stage,
    attempt: u32,
    feedback: Option<&str>,
) -> Result<String, String> {
    let pcmds = project_commands(ctx);
    let date = today();
    let tctx = TemplateContext {
        skill_dir: &ctx.skill_dir,
        project_root: &ctx.project_root,
        project_name: &ctx.project_name,
        commands: &pcmds,
        requirement: &ctx.requirement,
        run_id: &ctx.run_id,
        run_date: &date,
        run_summary: "",
        case_ids: "",
    };
    let body = render(stage.prompt.as_deref().unwrap_or(""), &tctx).map_err(|e| e.message)?;
    // 提示词 = 阶段头 + 产出清单 + 收尾契约（状态块格式）+ 规则正文（模板渲染结果）
    let mut prompt = format!(
        "[阶段] {}（阶段 {}，第 {} 次尝试）\n[任务] 产出：{}\n[收尾契约] 最后一条消息必须以状态块结束：\n<<<SPECPILOT_STATUS\nSTATUS: DONE\nSUMMARY: 一句话\n>>>\n（如需澄清用 STATUS: NEED_INPUT 加 QUESTIONS 行；逐任务阶段用 STATUS: TASK_DONE 加 TASK: <任务ID>）\n\n[规则]\n{}\n",
        stage.name,
        stage.id,
        attempt,
        if stage.outputs.is_empty() { "（无文件产出）".to_string() } else { stage.outputs.join(", ") },
        body
    );
    if let Some(fb) = feedback {
        prompt.push_str(&format!("\n[修复指令 / 上下文]\n{fb}\n"));
    }
    Ok(prompt)
}

/// agent / review 阶段的一个回合：构造提示词 → 决定续接会话 → 必要时准备隔离目录 → 运行 →
/// 把状态块映射为 `StageOutcome`（无状态块时按完成事件与产物存在性兜底）。
///
/// @author chiangyang
async fn run_agent_stage(
    ctx: ActorContext,
    state: RunState,
    stage: Stage,
    attempt: u32,
    feedback: Option<String>,
) {
    let prompt = match build_prompt(&ctx, &stage, attempt, feedback.as_deref()) {
        Ok(p) => p,
        Err(e) => {
            send_outcome(&ctx, StageOutcome::Failed(format!("提示词渲染失败：{e}")));
            return;
        }
    };
    // 续接会话的来源：带反馈重入时沿用本阶段上次会话；否则按 session = reuse:<id> 复用更早 agent 阶段的会话
    let resume_sid: Option<String> = {
        let sessions = ctx.sessions.lock().unwrap();
        let by_feedback = if feedback.is_some() {
            sessions.get(&stage.id).cloned()
        } else {
            None
        };
        let by_reuse = stage
            .session
            .as_deref()
            .and_then(|s| s.strip_prefix("reuse:"))
            .and_then(|id| sessions.get(id).cloned());
        by_feedback.or(by_reuse)
    };

    // context_dir 隔离（review / freeze）：输入拷入隔离目录、cwd 指向它、结束后输出拷回
    let mut cwd = ctx.project_root.clone();
    let mut ctx_dir: Option<PathBuf> = None;
    if stage.isolation() == "context_dir" {
        match prepare_context_dir(&ctx, &stage) {
            Ok(d) => {
                cwd = d.clone();
                ctx_dir = Some(d);
            }
            Err(e) => {
                send_outcome(&ctx, StageOutcome::Failed(format!("隔离目录准备失败：{e}")));
                return;
            }
        }
    }

    let result =
        match spawn_and_collect(&ctx, &stage.id, &prompt, resume_sid.as_deref(), &cwd).await {
            Ok(r) => r,
            Err(e) => {
                send_outcome(&ctx, StageOutcome::Failed(e));
                return;
            }
        };
    if result.cancelled {
        return; // 运行已取消，迟到的结果由引擎忽略
    }
    if let Some(dir) = &ctx_dir {
        copy_outputs_back(&ctx, &stage, dir);
    }
    if let Some(sid) = &result.session_id {
        if let Ok(mut sessions) = ctx.sessions.lock() {
            sessions.insert(stage.id.clone(), sid.clone());
        }
    }

    if let Some((code, msg)) = &result.fatal_error {
        if code == "AGENT_NOT_LOGGED_IN" || is_auth_error(&result.stderr) {
            send_outcome(
                &ctx,
                StageOutcome::Failed(format!("Agent 未登录或鉴权失败：{msg}")),
            );
            return;
        }
        send_outcome(
            &ctx,
            StageOutcome::Failed(format!("Agent 失败（{code}）：{msg}")),
        );
        return;
    }

    let block = parse_status_block(&result.text);
    let outcome = match &block {
        Some(b) => match b.status {
            StatusKind::Done => StageOutcome::Passed,
            StatusKind::NeedInput => {
                let qs = if b.questions.is_empty() {
                    vec!["请提供更多信息".to_string()]
                } else {
                    b.questions.clone()
                };
                StageOutcome::NeedInput(qs)
            }
            StatusKind::TaskDone => StageOutcome::TaskDone(b.task.clone().unwrap_or_default()),
            StatusKind::Blocked => StageOutcome::Failed(
                b.summary
                    .clone()
                    .unwrap_or_else(|| "Agent 报告 BLOCKED".to_string()),
            ),
        },
        None => {
            // 无状态块兜底：规范收尾且 outputs 全部存在视为 DONE，否则按失败回传
            let all_exist = !stage.outputs.is_empty()
                && stage
                    .outputs
                    .iter()
                    .all(|o| ctx.project_root.join(o).exists());
            if result.completed && all_exist {
                StageOutcome::Passed
            } else if !result.completed && !result.exit_ok {
                StageOutcome::Failed(format!(
                    "Agent 非零退出且无状态块。{}",
                    tail_text(&result.stderr, 500)
                ))
            } else {
                StageOutcome::Failed(
                    "未找到状态块且声明输出缺失；请按契约以状态块收尾（STATUS: DONE）".to_string(),
                )
            }
        }
    };

    // review 阶段：FINDINGS > 0 或正文含 F-n 行 → 持久化发现列表并回传 target（on_fail）
    let outcome = if stage.kind == "review" {
        let declared = block.as_ref().and_then(|b| b.findings).unwrap_or(0) as usize;
        let findings = extract_review_findings(&result.text);
        let total = declared.max(findings.len());
        if total > 0 {
            if let Ok(store) = ctx.handle.store.lock() {
                let _ = store.insert_run_event(
                    &ctx.run_id,
                    "review_findings",
                    &json!({
                        "stageId": stage.id,
                        "attempt": attempt,
                        "count": total,
                        "findings": findings
                    }),
                );
            }
            StageOutcome::Failed(format!(
                "[评审发现] 未处理发现 {total} 条，请逐条处理（修订设计并登记变更记录）"
            ))
        } else {
            outcome
        }
    } else {
        outcome
    };

    // 逐任务阶段以 DONE 收尾：核对任务清单中每个任务都已通过验证，缺失则转为人工介入
    let outcome = if matches!(outcome, StageOutcome::Passed) {
        check_all_tasks_done(&ctx, &state, &stage, &stage.id).unwrap_or(outcome)
    } else {
        outcome
    };
    let outcome = apply_post_gate(&ctx, &state, &stage, attempt, outcome);
    send_outcome(&ctx, outcome);
}

/// 从评审输出正文提取发现表（首列 `F-数字` 的 Markdown 表行），返回 `{id, detail}` 列表；
/// 用于持久化 `run_events{kind: review_findings}`（设计 4.4.4，评审 P2-7）。
///
/// @author chiangyang
fn extract_review_findings(text: &str) -> Vec<Value> {
    let re = regex::Regex::new(r"^F-\d+$").unwrap();
    let mut seen = std::collections::HashSet::new();
    let mut out: Vec<Value> = Vec::new();
    for row in table_rows(text) {
        let Some(id) = row.first().map(|s| s.trim()) else {
            continue;
        };
        if !re.is_match(id) || !seen.insert(id.to_string()) {
            continue;
        }
        let detail = row
            .get(1..)
            .map(|cells| cells.join(" | "))
            .unwrap_or_default();
        out.push(json!({"id": id, "detail": detail}));
    }
    out
}

/// 逐任务验证的命令键：取 `per_task.commands`，为空时默认 build / lint / test 三项。
///
/// @author chiangyang
fn task_command_keys(stage: &Stage) -> Vec<String> {
    stage
        .per_task
        .as_ref()
        .map(|p| p.commands.clone())
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| vec!["build".into(), "lint".into(), "test".into()])
}

/// 读取逐任务阶段的任务清单（`per_task.task_file`，相对项目根）：返回首列为 `T\d+` 的有序任务 ID。
/// 无 `per_task` 或 `task_file` 为空返回 `Ok(None)`；文件不可读或任务集为空返回 `Err`。
///
/// @author chiangyang
fn read_task_list(ctx: &ActorContext, stage: &Stage) -> Result<Option<Vec<String>>, String> {
    let Some(p) = stage.per_task.as_ref() else {
        return Ok(None);
    };
    let file = p.task_file.trim();
    if file.is_empty() {
        return Ok(None);
    }
    let text = std::fs::read_to_string(ctx.project_root.join(file))
        .map_err(|e| format!("读取任务清单失败（{file}）：{e}"))?;
    let ids = task_ids(&text);
    if ids.is_empty() {
        return Err(format!("任务清单为空：{file}"));
    }
    Ok(Some(ids))
}

/// 任务顺序校验（4.4.12）：报告的任务须在任务清单内，且其之前的任务都已通过验证。
/// 返回需要回传给 agent 的反馈文本；顺序合法返回 `None`。
///
/// @author chiangyang
fn task_order_feedback(
    stage_id: &str,
    tasks: &[String],
    task_id: &str,
    passed: &std::collections::HashSet<String>,
) -> Option<String> {
    let Some(pos) = tasks.iter().position(|t| t == task_id) else {
        return Some(format!(
            "任务 {task_id} 不在任务清单中（有效任务：{}）。请按任务清单中的任务 ID 报告。",
            tasks.join("、")
        ));
    };
    for t in &tasks[..pos] {
        if !passed.contains(&format!("{stage_id}#{t}")) {
            return Some(format!("任务 {t} 尚未通过验证，请先完成该任务。"));
        }
    }
    None
}

/// 逐任务机械验证：按 `per_task.commands` 顺序执行项目命令，每条命令写入 `command_runs`
/// （`stage_id = <阶段>#<任务>`）；未配置的命令按 X8 记录 `COMMAND_NOT_CONFIGURED` 跳过。
/// 返回失败描述列表（空表示全部通过）。
///
/// @author chiangyang
async fn run_task_commands(
    ctx: &ActorContext,
    stage_id: &str,
    task_id: &str,
    keys: &[String],
) -> Vec<String> {
    let task_stage = format!("{stage_id}#{task_id}");
    let pcmds = project_commands(ctx);
    let cwd = ctx.project_root.to_string_lossy().to_string();
    let mut failures: Vec<String> = Vec::new();
    for key in keys {
        let cmd = pcmds.get(key).trim().to_string();
        if cmd.is_empty() {
            let mut cmd_id: i64 = 0;
            if let Ok(store) = ctx.handle.store.lock() {
                if let Ok(id) = store.insert_command_run(&ctx.run_id, &task_stage, "", &cwd) {
                    let _ =
                        store.finish_command_run(id, None, 0, Some("COMMAND_NOT_CONFIGURED"), "");
                    cmd_id = id;
                }
            }
            let _ = crate::events::emit_run(
                &ctx.app,
                crate::events::COMMAND_FINISHED,
                Some(&ctx.run_id),
                json!({"runId": ctx.run_id, "stageId": task_stage, "commandId": cmd_id, "skipped": "COMMAND_NOT_CONFIGURED", "exitCode": null, "durationMs": 0}),
            );
            continue;
        }
        let cmd_id = ctx
            .handle
            .store
            .lock()
            .ok()
            .and_then(|s| {
                s.insert_command_run(&ctx.run_id, &task_stage, &cmd, &cwd)
                    .ok()
            })
            .unwrap_or(0);
        let started = Instant::now();
        match run_shell_command(&cmd, &ctx.project_root, 600).await {
            Ok((code, text)) => {
                let duration = started.elapsed().as_millis() as i64;
                if let Ok(store) = ctx.handle.store.lock() {
                    let _ =
                        store.finish_command_run(cmd_id, Some(code as i64), duration, None, &text);
                }
                let _ = crate::events::emit_run(
                    &ctx.app,
                    crate::events::COMMAND_OUTPUT,
                    Some(&ctx.run_id),
                    json!({"runId": ctx.run_id, "stageId": task_stage, "commandId": cmd_id, "stream": "combined", "chunk": tail_text(&text, 4000)}),
                );
                let _ = crate::events::emit_run(
                    &ctx.app,
                    crate::events::COMMAND_FINISHED,
                    Some(&ctx.run_id),
                    json!({"runId": ctx.run_id, "stageId": task_stage, "commandId": cmd_id, "exitCode": code, "durationMs": duration}),
                );
                if code != 0 {
                    failures.push(format!(
                        "{key} 命令退出码 {code}\n{}",
                        tail_text(&text, 800)
                    ));
                }
            }
            Err(e) => {
                let duration = started.elapsed().as_millis() as i64;
                if let Ok(store) = ctx.handle.store.lock() {
                    let _ = store.finish_command_run(cmd_id, None, duration, None, &e);
                }
                let _ = crate::events::emit_run(
                    &ctx.app,
                    crate::events::COMMAND_FINISHED,
                    Some(&ctx.run_id),
                    json!({"runId": ctx.run_id, "stageId": task_stage, "commandId": cmd_id, "exitCode": null, "durationMs": duration}),
                );
                failures.push(format!("{key} 命令执行失败：{e}"));
            }
        }
    }
    failures
}

/// 逐任务阶段以 DONE 收尾时的核对：任务清单中的每个任务都必须已通过验证；
/// 有缺失时记录 `task_validation_exhausted` 审计事件并返回人工介入结果，全部通过返回 `None`。
///
/// @author chiangyang
fn check_all_tasks_done(
    ctx: &ActorContext,
    state: &RunState,
    stage: &Stage,
    stage_id: &str,
) -> Option<StageOutcome> {
    let per_task = stage.per_task.as_ref()?;
    let file = per_task.task_file.trim();
    if file.is_empty() {
        return None;
    }
    let Ok(text) = std::fs::read_to_string(ctx.project_root.join(file)) else {
        return None;
    };
    let tasks = task_ids(&text);
    if tasks.is_empty() {
        return None;
    }
    let missing: Vec<String> = tasks
        .iter()
        .filter(|t| !state.task_passed.contains(&format!("{stage_id}#{t}")))
        .cloned()
        .collect();
    if missing.is_empty() {
        return None;
    }
    if let Ok(store) = ctx.handle.store.lock() {
        let _ = store.insert_run_event(
            &ctx.run_id,
            "task_validation_exhausted",
            &json!({"stageId": stage_id, "taskId": null, "missing": missing}),
        );
    }
    Some(StageOutcome::Attention("task_validation_exhausted".into()))
}

/// 在当前 agent 阶段会话上续发一条反馈并解析回复状态块。
/// 返回 `Ok(None)` 表示运行已取消（调用方直接返回，不发送 Outcome）。
///
/// @author chiangyang
async fn continue_agent_session(
    ctx: &ActorContext,
    stage: &Stage,
    state: &RunState,
    stage_id: &str,
    feedback: &str,
) -> Result<Option<StageOutcome>, String> {
    let prompt = build_prompt(ctx, stage, current_attempt(state, stage_id), Some(feedback))
        .map_err(|e| format!("提示词渲染失败：{e}"))?;
    let resume_sid = ctx.sessions.lock().unwrap().get(stage_id).cloned();
    let result = spawn_and_collect(
        ctx,
        stage_id,
        &prompt,
        resume_sid.as_deref(),
        &ctx.project_root,
    )
    .await?;
    if result.cancelled {
        return Ok(None);
    }
    if let Some(sid) = &result.session_id {
        if let Ok(mut sessions) = ctx.sessions.lock() {
            sessions.insert(stage_id.to_string(), sid.clone());
        }
    }
    if let Some((code, msg)) = &result.fatal_error {
        if code == "AGENT_NOT_LOGGED_IN" || is_auth_error(&result.stderr) {
            return Ok(Some(StageOutcome::Failed(format!(
                "Agent 未登录或鉴权失败：{msg}"
            ))));
        }
        return Ok(Some(StageOutcome::Failed(format!(
            "Agent 失败（{code}）：{msg}"
        ))));
    }
    let outcome = match parse_status_block(&result.text) {
        Some(b) => match b.status {
            StatusKind::Done => StageOutcome::Passed,
            StatusKind::TaskDone => StageOutcome::TaskDone(b.task.clone().unwrap_or_default()),
            StatusKind::NeedInput => {
                let qs = if b.questions.is_empty() {
                    vec!["请提供更多信息".to_string()]
                } else {
                    b.questions.clone()
                };
                StageOutcome::NeedInput(qs)
            }
            StatusKind::Blocked => StageOutcome::Failed(
                b.summary
                    .clone()
                    .unwrap_or_else(|| "Agent 报告 BLOCKED".to_string()),
            ),
        },
        None => StageOutcome::Passed,
    };
    Ok(Some(outcome))
}

/// 收口一次逐任务续聊的结果：`Passed`（agent 报 DONE）需先核对全部任务已通过，再过阶段后置门禁；
/// 其他结果（TaskDone / NeedInput / Failed）原样返回，由引擎处理。
///
/// @author chiangyang
fn finalize_task_outcome(
    ctx: &ActorContext,
    state: &RunState,
    stage: &Stage,
    stage_id: &str,
    outcome: StageOutcome,
) -> StageOutcome {
    match outcome {
        StageOutcome::Passed => {
            if let Some(attention) = check_all_tasks_done(ctx, state, stage, stage_id) {
                attention
            } else {
                apply_post_gate(
                    ctx,
                    state,
                    stage,
                    current_attempt(state, stage_id),
                    StageOutcome::Passed,
                )
            }
        }
        other => other,
    }
}

/// 逐任务机械验证（4.4.12）：任务集来自 `per_task.task_file`；Agent 每次 `STATUS: TASK_DONE`
/// 后校验任务顺序并在项目根执行 `per_task.commands`（记录 `command_runs`，未配置项记跳过码）。
/// 全部通过 → 续同一会话提示继续下一任务；失败在 `max_fix_rounds` 内续聊修复，超限或 `DONE`
/// 时仍有任务未通过 → `NeedsAttention(task_validation_exhausted)`。
///
/// @author chiangyang
async fn run_task_check(
    ctx: ActorContext,
    def: PipelineDefinition,
    mut state: RunState,
    stage_id: String,
    task_id: String,
) {
    let Some(stage) = def.stages.iter().find(|s| s.id == stage_id).cloned() else {
        return;
    };
    // 任务集：task_file 中首列为 T\d+ 的有序任务 ID
    let task_list = match read_task_list(&ctx, &stage) {
        Ok(v) => v,
        Err(e) => {
            send_outcome(&ctx, StageOutcome::Failed(e));
            return;
        }
    };
    // 任务顺序校验：不在任务集或跳过了未通过的任务 → 反馈给 agent 纠正
    if let Some(tasks) = &task_list {
        if let Some(fb) = task_order_feedback(&stage_id, tasks, &task_id, &state.task_passed) {
            match continue_agent_session(&ctx, &stage, &state, &stage_id, &fb).await {
                Ok(Some(outcome)) => {
                    let outcome = finalize_task_outcome(&ctx, &state, &stage, &stage_id, outcome);
                    send_outcome(&ctx, outcome);
                }
                Ok(None) => {}
                Err(e) => send_outcome(&ctx, StageOutcome::Failed(e)),
            }
            return;
        }
    }
    let keys = task_command_keys(&stage);
    let failures = run_task_commands(&ctx, &stage_id, &task_id, &keys).await;
    let max_fix = stage
        .per_task
        .as_ref()
        .map(|p| p.max_fix_rounds)
        .unwrap_or(2);
    let round_key = format!("{stage_id}#{task_id}");
    if failures.is_empty() {
        // 记录任务通过：本地同步更新（供本次 DONE 校验使用），并通知引擎持久化
        state.task_passed.insert(round_key.clone());
        let _ = ctx.tx.send(RunCommand::TaskChecked {
            stage_id: stage_id.clone(),
            task_id: task_id.clone(),
            passed: true,
        });
        let feedback = format!("[继续] 任务 {task_id} 验证通过，继续下一任务");
        match continue_agent_session(&ctx, &stage, &state, &stage_id, &feedback).await {
            Ok(Some(outcome)) => {
                let outcome = finalize_task_outcome(&ctx, &state, &stage, &stage_id, outcome);
                send_outcome(&ctx, outcome);
            }
            Ok(None) => {}
            Err(e) => send_outcome(&ctx, StageOutcome::Failed(e)),
        }
    } else {
        // 失败轮次记在 rounds["<stage>#<task>"]（独立于 on_fail 轮次）；同步本地值供本次判断
        let used = *state.rounds.get(&round_key).unwrap_or(&0) + 1;
        state.rounds.insert(round_key.clone(), used);
        let _ = ctx.tx.send(RunCommand::TaskChecked {
            stage_id: stage_id.clone(),
            task_id: task_id.clone(),
            passed: false,
        });
        if used <= max_fix {
            let feedback = format!(
                "[修复指令] 任务 {task_id} 验证失败（第 {used}/{max_fix} 次）：\n{}",
                failures.join("\n")
            );
            match continue_agent_session(&ctx, &stage, &state, &stage_id, &feedback).await {
                Ok(Some(StageOutcome::Passed)) => {
                    // 修复后声称完成：仍须重新对同一任务执行验证，不得直接通过
                    Box::pin(run_task_check(
                        ctx.clone(),
                        def.clone(),
                        state.clone(),
                        stage_id.clone(),
                        task_id.clone(),
                    ))
                    .await;
                }
                Ok(Some(outcome)) => send_outcome(&ctx, outcome),
                Ok(None) => {}
                Err(e) => send_outcome(&ctx, StageOutcome::Failed(e)),
            }
        } else {
            if let Ok(store) = ctx.handle.store.lock() {
                let _ = store.insert_run_event(
                    &ctx.run_id,
                    "task_validation_exhausted",
                    &json!({
                        "stageId": stage_id, "taskId": task_id,
                        "rounds": used - 1, "maxFixRounds": max_fix,
                        "failures": failures
                    }),
                );
            }
            send_outcome(
                &ctx,
                StageOutcome::Attention("task_validation_exhausted".into()),
            );
        }
    }
}

/// 从状态中取阶段当前的进入次数，缺省 1（用于提示词中的尝试次数）。
///
/// @author chiangyang
fn current_attempt(state: &RunState, stage_id: &str) -> u32 {
    state
        .stages
        .iter()
        .find(|s| s.stage_id == stage_id)
        .map(|s| s.attempt)
        .unwrap_or(1)
}

/// 解析检查点摘要来源：`doc:<path>#<keyword>`（任意级别）或 `doc:<path>@<level>:<keyword>`（限定标题级别）。
/// 返回 `(章节 Markdown, 是否缺失)`；来源不带 `doc:` 前缀、文件不存在或未匹配到章节时为 `(空串, true)`。
///
/// @author chiangyang
pub fn resolve_summary_source(project_root: &Path, from: &str) -> (String, bool) {
    let Some(rest) = from.strip_prefix("doc:") else {
        return (String::new(), true);
    };
    let (path, level, keyword) = if let Some(idx) = rest.rfind('@') {
        let (p, tail) = rest.split_at(idx);
        let tail = &tail[1..];
        match tail.split_once(':') {
            Some((lvl, kw)) if lvl.parse::<u8>().is_ok() => {
                (p.to_string(), lvl.parse::<u8>().ok(), kw.to_string())
            }
            // 带 @ 但不是 @<级别>:<关键字> 的合法形式：整体当作路径且无关键字，随后按缺失处理
            _ => (rest.to_string(), None, String::new()),
        }
    } else if let Some((p, kw)) = rest.split_once('#') {
        (p.to_string(), None, kw.to_string())
    } else {
        (rest.to_string(), None, String::new())
    };
    if keyword.is_empty() {
        return (String::new(), true);
    }
    let file = project_root.join(&path);
    let Ok(text) = std::fs::read_to_string(&file) else {
        return (String::new(), true);
    };
    let text = normalize_newlines(&text);
    let sec = extract_section(&text, &keyword, level);
    if sec.trim().is_empty() {
        (String::new(), true)
    } else {
        (sec.trim().to_string(), false)
    }
}

/// 组装检查点事件载荷：文档路径、摘要块、可用动作（confirm / 打回目标 / 接受 BLOCKED）与 BLOCKED 用例清单。
///
/// @author chiangyang
fn build_checkpoint_payload(
    ctx: &ActorContext,
    def: &PipelineDefinition,
    _state: &RunState,
    stage_id: &str,
) -> Value {
    let stage = def.stages.iter().find(|s| s.id == stage_id);
    let doc_path = stage.and_then(|s| s.document.clone()).unwrap_or_default();
    let mut summaries = Vec::new();
    if let Some(stage) = stage {
        for src in &stage.summary {
            let (markdown, missing) = resolve_summary_source(&ctx.project_root, &src.from);
            summaries.push(json!({"title": src.title, "markdown": markdown, "missing": missing}));
        }
    }

    let mut actions = vec![json!({
        "id": "confirm", "label": "", "kind": "confirm", "requiresText": false, "enabled": true
    })];
    if let Some(stage) = stage {
        for rt in &stage.reject_targets {
            actions.push(json!({
                "id": rt.id, "label": rt.label, "kind": "reject",
                "requiresText": rt.requires_text, "enabled": true
            }));
        }
        if stage.accept_blocked {
            actions.push(json!({
                "id": "accept_blocked", "label": "", "kind": "accept_blocked",
                "requiresText": false, "enabled": true
            }));
        }
    }

    let mut blocked: Vec<Value> = Vec::new();
    // BLOCKED 清单取自测试报告的 BLOCKED 表，列序：用例 ID | 受影响需求 | 阻塞原因 | 解除条件 | 处置
    if stage.map(|s| s.accept_blocked).unwrap_or(false) {
        let file = ctx.project_root.join("docs/06-test-report.md");
        if let Ok(text) = std::fs::read_to_string(&file) {
            let text = normalize_newlines(&text);
            let sec = extract_section(&text, "BLOCKED", None);
            for r in table_rows(&sec) {
                let first = r.first().map(|s| s.trim()).unwrap_or("");
                if first.starts_with("TC-") {
                    let disposition = r.last().cloned().unwrap_or_default();
                    let handled = blocked_handled(&disposition);
                    let reason = r.get(2).cloned().unwrap_or_default();
                    let unblock = r.get(3).cloned().unwrap_or_default();
                    // 去掉受影响需求列末尾残留的左括号
                    let affected = r
                        .get(1)
                        .cloned()
                        .unwrap_or_default()
                        .trim_end_matches('（')
                        .to_string();
                    blocked.push(json!({
                        "tcId": first,
                        "affectedReqs": affected,
                        "reason": reason,
                        "unblockCondition": unblock,
                        "disposition": if handled { Some(disposition) } else { None },
                    }));
                }
            }
        }
    }

    json!({
        "runId": ctx.run_id,
        "stageId": stage_id,
        "documentPath": doc_path,
        "summaries": summaries,
        "actions": actions,
        "blocked": blocked,
        "rounds": null,
        "maxRounds": null,
        "docAcceptedPrefix": DOC_BLOCKED_ACCEPTED_PREFIX,
    })
}

/// 仅测试用的辅助：错误码常量避免 unused 导入警告。
///
/// @author chiangyang
#[allow(dead_code)]
fn _doc_prefix() -> &'static str {
    DOC_BLOCKED_ACCEPTED_PREFIX
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pipeline::builtin::builtin_specpilot;

    #[test]
    fn run_payload_reflects_stage_statuses() {
        let def = builtin_specpilot().unwrap();
        let state = RunState::initial(&def, "r-1");
        let p = run_payload(&def, &state);
        assert_eq!(p["status"], "queued");
        assert_eq!(p["stages"].as_array().unwrap().len(), 19);
        assert_eq!(p["stages"][0]["stageId"], "bootstrap");
        assert_eq!(p["stages"][0]["uiGroup"], "bootstrap");
        assert_eq!(p["stages"][3]["entry"], "normal");
        let fix = p["stages"]
            .as_array()
            .unwrap()
            .iter()
            .find(|s| s["stageId"] == "fix")
            .unwrap();
        assert_eq!(fix["entry"], "on_fail");
    }

    #[test]
    fn tail_text_handles_unicode() {
        assert_eq!(tail_text("abcdef", 3), "def");
        assert_eq!(tail_text("中文测试", 2), "测试");
        assert_eq!(tail_text("abc", 10), "abc");
    }

    #[test]
    fn resolve_summary_source_reads_heading_and_level3() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::create_dir_all(root.join("docs")).unwrap();
        std::fs::write(
            root.join("docs/x.md"),
            "## 功能需求\nFR-1 a\n### 7.2 已按默认值处理的假设\n| 1 | x |\n## 其他\nother",
        )
        .unwrap();
        let (md, missing) = resolve_summary_source(root, "doc:docs/x.md#功能需求");
        assert!(!missing);
        assert!(md.contains("FR-1"));
        let (md3, missing3) = resolve_summary_source(root, "doc:docs/x.md@3:已按默认值处理的假设");
        assert!(!missing3);
        assert!(md3.contains("x"));
        let (m_missing, m_flag) = resolve_summary_source(root, "doc:docs/none.md#功能需求");
        assert!(m_missing.is_empty() && m_flag);
    }

    #[test]
    fn post_gate_spec_maps_builtin_agent_stage_gates() {
        let def = builtin_specpilot().unwrap();
        // requirements 阶段挂了 gate1 preset
        let requirements = def.stages.iter().find(|s| s.id == "requirements").unwrap();
        let (name, spec) = post_gate_spec(requirements).expect("requirements 声明了后置门禁");
        assert_eq!(name, "gate1");
        assert_eq!(spec.id, "gate1");
        assert!(spec.required_files.contains(&"01-srs.md".to_string()));
        // 只声明 required_files 的阶段：门禁名取阶段 id，docs/ 前缀被去掉
        let retro = def.stages.iter().find(|s| s.id == "retro").unwrap();
        let (name, spec) = post_gate_spec(retro).expect("retro 声明了后置门禁");
        assert_eq!(name, "retro");
        assert_eq!(spec.required_files, vec!["lessons.md".to_string()]);
        // tasks 阶段挂 tasks preset：必需文件 03 + 任务与需求对照（G3-9）+ 自检勾选
        let tasks = def.stages.iter().find(|s| s.id == "tasks").unwrap();
        let (name, spec) = post_gate_spec(tasks).expect("tasks 声明了后置门禁");
        assert_eq!(name, "tasks");
        assert_eq!(spec.required_files, vec!["03-tasks.md".to_string()]);
        assert_eq!(
            spec.coverage
                .as_ref()
                .and_then(|c| c.task_map_file.as_deref()),
            Some("03-tasks.md")
        );
        assert_eq!(spec.self_check_files, vec!["03-tasks.md".to_string()]);
        // test 阶段挂 test_report preset：测试报告不得有失败用例
        let test_stage = def.stages.iter().find(|s| s.id == "test").unwrap();
        let (name, spec) = post_gate_spec(test_stage).expect("test 声明了后置门禁");
        assert_eq!(name, "test_report");
        assert!(spec
            .report
            .as_ref()
            .map(|r| r.require_no_failures && !r.require_conclusion)
            .unwrap_or(false));
        // 未声明 [stages.gates] 的阶段没有后置门禁
        let cp1 = def.stages.iter().find(|s| s.id == "cp1").unwrap();
        assert!(post_gate_spec(cp1).is_none());
    }

    #[test]
    fn task_order_feedback_checks_membership_and_order() {
        let tasks: Vec<String> = vec!["T1".into(), "T2".into(), "T3".into()];
        let mut passed = std::collections::HashSet::new();
        // 未知任务：提示不在任务清单
        let fb = task_order_feedback("code", &tasks, "T9", &passed).unwrap();
        assert!(fb.contains("不在任务清单"));
        // 跳过未通过的 T1 直接报 T2 → 提示 T1 尚未通过
        let fb = task_order_feedback("code", &tasks, "T2", &passed).unwrap();
        assert!(fb.contains("T1") && fb.contains("尚未通过验证"));
        // T1 通过后 T2 合法
        passed.insert("code#T1".to_string());
        assert!(task_order_feedback("code", &tasks, "T2", &passed).is_none());
        // 跳过 T2 报 T3 → 提示 T2 尚未通过
        let fb = task_order_feedback("code", &tasks, "T3", &passed).unwrap();
        assert!(fb.contains("T2"));
    }

    #[test]
    fn task_command_keys_uses_per_task_commands_or_defaults() {
        let def = builtin_specpilot().unwrap();
        let code = def.stages.iter().find(|s| s.id == "code").unwrap();
        assert_eq!(
            task_command_keys(code),
            vec!["build".to_string(), "lint".to_string(), "test".to_string()]
        );
        // commands 为空时回退默认三项（4.4.12）
        let mut empty = code.clone();
        empty.per_task.as_mut().unwrap().commands.clear();
        assert_eq!(task_command_keys(&empty).len(), 3);
    }

    #[test]
    fn gate_config_supports_declarative_rule_fields() {
        let def = crate::pipeline::definition::parse_definition(
            r#"
[meta]
id = "m"
name = "M"
[[stages]]
id = "req"
name = "需求"
kind = "agent"
prompt = "p"
outputs = ["docs/01-srs.md"]
[stages.gates]
required_files = ["docs/01-srs.md"]
required_headings = [{ file = "docs/01-srs.md", keywords = ["项目概述"] }]
non_empty_columns = [{ file = "docs/01-srs.md", id_pattern = '^FR-d+$', min_cols = 5, label = "验收标准" }]
coverage = { matrix_file = "docs/04-test-cases.md", task_map_file = "docs/03-tasks.md" }
self_check_files = ["docs/01-srs.md"]
"#,
        )
        .unwrap();
        let stage = &def.stages[0];
        let (name, spec) = post_gate_spec(stage).unwrap();
        assert_eq!(name, "req");
        assert_eq!(spec.required_files, vec!["01-srs.md".to_string()]);
        assert_eq!(spec.required_headings.len(), 1);
        assert_eq!(spec.required_headings[0].file, "01-srs.md");
        assert_eq!(
            spec.required_headings[0].keywords,
            vec!["项目概述".to_string()]
        );
        assert_eq!(spec.non_empty_columns.len(), 1);
        assert_eq!(spec.non_empty_columns[0].file, "01-srs.md");
        assert_eq!(spec.non_empty_columns[0].label, "验收标准");
        let cov = spec.coverage.expect("coverage");
        assert_eq!(cov.matrix_file, "04-test-cases.md");
        assert_eq!(cov.task_map_file.as_deref(), Some("03-tasks.md"));
        assert_eq!(spec.self_check_files, vec!["01-srs.md".to_string()]);
    }

    #[test]
    fn resolve_command_cwd_uses_project_or_run_root() {
        let main = Path::new("/main");
        let run = Path::new("/run");
        assert_eq!(
            resolve_command_cwd(Some("project"), main, run),
            main.to_path_buf()
        );
        assert_eq!(
            resolve_command_cwd(Some("worktree"), main, run),
            run.to_path_buf()
        );
        assert_eq!(resolve_command_cwd(None, main, run), run.to_path_buf());
        assert_eq!(
            resolve_command_cwd(Some("unknown"), main, run),
            run.to_path_buf()
        );
    }

    #[test]
    fn extract_review_findings_reads_f_rows_from_markdown_table() {
        let text = "说明\n| 编号 | 问题 | 建议 |\n|---|---|---|\n| F-1 | 接口矛盾 | 修订 |\n| F-2 | 覆盖缺口 | 补充 |\n| F-1 | 重复行 | 忽略 |\n";
        let rows = extract_review_findings(text);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0]["id"], "F-1");
        assert!(rows[0]["detail"].as_str().unwrap().contains("接口矛盾"));
        assert_eq!(rows[1]["id"], "F-2");
    }

    #[test]
    fn gate_stage_spec_uses_gate_field_and_preset() {
        let def = builtin_specpilot().unwrap();
        let final_stage = def.stages.iter().find(|s| s.id == "final").unwrap();
        let (name, spec) = gate_stage_spec(final_stage);
        assert_eq!(name, "gate_final");
        assert_eq!(spec.id, "gate_final");
        let tasks_check = def.stages.iter().find(|s| s.id == "tasks_check").unwrap();
        let (name, spec) = gate_stage_spec(tasks_check);
        assert_eq!(name, "tasks_check");
        assert!(spec.unchecked_tasks_file.is_some());
    }
}
