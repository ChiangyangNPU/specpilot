//! 流水线 RunActor：把引擎 Effect 接到真实副作用（Agent 子进程、命令执行、门禁评估、
//! 检查点事件、事件推送与持久化）。每个运行一个 tokio 任务，外部命令经 mpsc 进入。

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::{json, Value};
use tauri::{AppHandle, Emitter};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::Command as TokioCommand;
use tokio::sync::mpsc::UnboundedSender;

use crate::agent::claude::{self, ClaudeParseState};
use crate::agent::codex::{self, CodexParseState};
use crate::agent::event::AgentEvent;
use crate::agent::login::is_auth_error;
use crate::agent::spawn::build_args;
use crate::app_state::AppHandleState;
use crate::gate::evaluate::{blocked_handled, spec_for_preset};
use crate::gate::markdown::{extract_section, normalize_newlines, table_rows};
use crate::gate::report::DOC_BLOCKED_ACCEPTED_PREFIX;
use crate::gate::spec::{GateContext, GateSpec};
use crate::gitx;
use crate::pipeline::definition::{PipelineDefinition, Stage};
use crate::pipeline::engine::{Effect, RunCommand, RunState, RunStatus, StageOutcome};
use crate::pipeline::status_block::{parse_status_block, StatusKind};
use crate::pipeline::template::{render, ProjectCommands, TemplateContext};
use crate::platform::cli_find::find_cli;
use crate::platform::env::{build_agent_env, build_base_env, current_env};

#[derive(Clone)]
pub struct ActorContext {
    pub app: AppHandle,
    pub handle: AppHandleState,
    pub run_id: String,
    pub project_id: i64,
    pub project_root: PathBuf,
    pub project_name: String,
    pub skill_dir: PathBuf,
    pub data_dir: PathBuf,
    pub worktree: bool,
    pub agent_id: String,
    pub model: Option<String>,
    pub permission: String,
    pub requirement: String,
    pub sessions: Arc<Mutex<HashMap<String, String>>>,
    pub cancel_slot: Arc<Mutex<Option<Arc<AtomicBool>>>>,
    pub task_fail_counts: Arc<Mutex<HashMap<String, u32>>>,
    pub tx: UnboundedSender<RunCommand>,
}

fn today() -> String {
    chrono::Local::now().format("%Y-%m-%d").to_string()
}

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

fn persist_state(handle: &AppHandleState, state: &RunState) {
    let json = serde_json::to_string(state).unwrap_or_else(|_| "{}".to_string());
    if let Ok(store) = handle.store.lock() {
        let _ = store.update_run(&state.id, status_str(state.status), &json);
    }
}

fn emit_run(ctx: &ActorContext, def: &PipelineDefinition, state: &RunState) {
    let _ = ctx
        .app
        .emit("run://updated", json!({"run": run_payload(def, state)}));
}

fn send_outcome(ctx: &ActorContext, outcome: StageOutcome) {
    let _ = ctx.tx.send(RunCommand::Outcome(outcome));
}

fn project_row(ctx: &ActorContext) -> Option<crate::store::ProjectRow> {
    ctx.handle
        .store
        .lock()
        .ok()
        .and_then(|s| s.get_project(ctx.project_id).ok().flatten())
}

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

fn tail_text(s: &str, max_chars: usize) -> String {
    let chars: Vec<char> = s.chars().collect();
    if chars.len() <= max_chars {
        return s.to_string();
    }
    chars[chars.len() - max_chars..].iter().collect()
}

async fn run_shell_command(
    cmd: &str,
    cwd: &Path,
    timeout_secs: u64,
) -> Result<(i32, String), String> {
    let mut command = if cfg!(windows) {
        let mut c = TokioCommand::new("cmd");
        c.args(["/C", cmd]);
        c
    } else {
        let mut c = TokioCommand::new("sh");
        c.args(["-c", cmd]);
        c
    };
    command.current_dir(cwd);
    command.stdin(std::process::Stdio::null());
    command.stdout(std::process::Stdio::piped());
    command.stderr(std::process::Stdio::piped());
    command.env_clear();
    for (k, v) in build_base_env(&current_env()) {
        command.env(k, v);
    }
    match tokio::time::timeout(Duration::from_secs(timeout_secs), command.output()).await {
        Err(_) => Err(format!("命令超时（{timeout_secs}s）")),
        Ok(Err(e)) => Err(format!("命令启动失败: {e}")),
        Ok(Ok(o)) => {
            let mut text = String::from_utf8_lossy(&o.stdout).to_string();
            let err = String::from_utf8_lossy(&o.stderr);
            if !err.is_empty() {
                if !text.is_empty() {
                    text.push('\n');
                }
                text.push_str(&err);
            }
            Ok((o.status.code().unwrap_or(-1), text))
        }
    }
}

/// 运行级主循环：收到 RunCommand → 引擎状态转换 → 持久化 → 推送事件 → 执行 Effect。
pub async fn run_actor(
    ctx: ActorContext,
    def: PipelineDefinition,
    initial: RunState,
    mut rx: tokio::sync::mpsc::UnboundedReceiver<RunCommand>,
) {
    let mut state = initial;
    loop {
        let Some(cmd) = rx.recv().await else { break };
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

async fn execute_effects(
    ctx: &ActorContext,
    def: &PipelineDefinition,
    state: &RunState,
    effects: Vec<Effect>,
) {
    for effect in effects {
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
                let _ = ctx.app.emit("checkpoint://pending", payload);
            }
            Effect::Emit { event, payload } => {
                let _ = ctx.app.emit(&event, payload);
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
        "command" => run_command_stage(ctx, stage, attempt).await,
        "agent" | "review" => run_agent_stage(ctx, stage, attempt, feedback).await,
        "checkpoint" => {}
        other => send_outcome(&ctx, StageOutcome::Failed(format!("未知阶段类型：{other}"))),
    }
}

async fn run_gate_stage(ctx: ActorContext, state: RunState, stage: Stage, attempt: u32) {
    let gate_name = stage.gate.clone().unwrap_or_else(|| "gate1".into());
    let mut spec = spec_for_preset(&gate_name).unwrap_or_else(|| GateSpec {
        id: gate_name.clone(),
        ..Default::default()
    });
    if let Some(g) = &stage.gates {
        if let Some(files) = &g.required_files {
            spec.required_files = files
                .iter()
                .map(|f| f.trim_start_matches("docs/").to_string())
                .collect();
        }
    }
    let gctx = GateContext {
        root: ctx.project_root.clone(),
        docs: ctx.project_root.join("docs"),
        tripped: state.tripped,
        require_assumptions: state.require_assumptions,
    };
    let started = Instant::now();
    let report = crate::gate::evaluate(&spec, &gctx);
    let duration_ms = started.elapsed().as_millis() as i64;
    let problems_json = serde_json::to_string(&report.problems).unwrap_or_else(|_| "[]".into());
    if let Ok(store) = ctx.handle.store.lock() {
        let _ = store.insert_gate_result(
            &ctx.run_id,
            &stage.id,
            attempt as i64,
            &gate_name,
            report.passed,
            &problems_json,
            None,
            Some(duration_ms),
        );
    }
    let _ = ctx.app.emit(
        "gate://result",
        json!({
            "runId": ctx.run_id, "stageId": stage.id, "attempt": attempt,
            "gateKind": gate_name, "passed": report.passed,
            "problems": report.problems, "durationMs": duration_ms
        }),
    );
    if report.passed {
        send_outcome(&ctx, StageOutcome::Passed);
    } else {
        let mut msg = String::from("门禁未通过：");
        for p in &report.problems {
            msg.push_str(&format!("\n- {} {}", p.code, p.params));
        }
        send_outcome(&ctx, StageOutcome::Failed(msg));
    }
}

async fn run_command_stage(ctx: ActorContext, stage: Stage, attempt: u32) {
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
    let cwd = ctx.project_root.to_string_lossy().to_string();
    if rendered.is_empty() {
        if let Ok(store) = ctx.handle.store.lock() {
            if let Ok(id) = store.insert_command_run(&ctx.run_id, &stage.id, "", &cwd) {
                let _ = store.finish_command_run(id, None, 0, Some("COMMAND_NOT_CONFIGURED"), "");
            }
        }
        let _ = ctx.app.emit(
            "command://finished",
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
    match run_shell_command(&rendered, &ctx.project_root, timeout).await {
        Ok((exit_code, text)) => {
            let duration = started.elapsed().as_millis() as i64;
            if let Ok(store) = ctx.handle.store.lock() {
                let _ =
                    store.finish_command_run(cmd_id, Some(exit_code as i64), duration, None, &text);
            }
            let _ = ctx.app.emit(
                "command://output",
                json!({"runId": ctx.run_id, "stageId": stage.id, "commandId": cmd_id, "stream": "combined", "chunk": tail_text(&text, 4000)}),
            );
            let _ = ctx.app.emit(
                "command://finished",
                json!({"runId": ctx.run_id, "stageId": stage.id, "commandId": cmd_id, "exitCode": exit_code, "durationMs": duration}),
            );
            if exit_code == 0 {
                send_outcome(&ctx, StageOutcome::Passed);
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
            let _ = ctx.app.emit(
                "command://finished",
                json!({"runId": ctx.run_id, "stageId": stage.id, "commandId": cmd_id, "exitCode": null, "durationMs": duration}),
            );
            send_outcome(&ctx, StageOutcome::Failed(format!("命令执行失败：{e}")));
        }
    }
    let _ = attempt;
}

/// 读取 agent 输出并驱动一次回合；返回 (累积文本, fatal_error, completed, session_id, cancelled)。
struct AgentRunResult {
    text: String,
    fatal_error: Option<(String, String)>,
    completed: bool,
    session_id: Option<String>,
    cancelled: bool,
    exit_ok: bool,
    stderr: String,
}

async fn spawn_and_collect(
    ctx: &ActorContext,
    stage_id: &str,
    prompt: &str,
    resume_sid: Option<&str>,
    cwd: &Path,
) -> Result<AgentRunResult, String> {
    let exe = find_cli(&ctx.agent_id, None)
        .ok_or_else(|| format!("agent CLI 未找到：{}", ctx.agent_id))?;
    let new_sid = uuid::Uuid::new_v4().to_string();
    let args = build_args(
        &ctx.agent_id,
        ctx.model.as_deref(),
        &ctx.permission,
        resume_sid,
        &new_sid,
        Some(&cwd.to_string_lossy()),
    );
    let mut cmd = TokioCommand::new(&exe);
    cmd.args(&args);
    cmd.current_dir(cwd);
    cmd.env_clear();
    for (k, v) in build_agent_env(&ctx.agent_id, &current_env()) {
        cmd.env(k, v);
    }
    cmd.stdin(std::process::Stdio::piped());
    cmd.stdout(std::process::Stdio::piped());
    cmd.stderr(std::process::Stdio::piped());
    cmd.kill_on_drop(true);

    let mut child = cmd.spawn().map_err(|e| format!("spawn 失败：{e}"))?;
    let mut stdin = child.stdin.take();
    let stdout = child.stdout.take();
    let stderr = child.stderr.take();
    let child = Arc::new(tokio::sync::Mutex::new(child));
    let cancel_flag = Arc::new(AtomicBool::new(false));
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

    if let Some(mut sin) = stdin.take() {
        let _ = sin.write_all(prompt.as_bytes()).await;
        let _ = sin.write_all(b"\n").await;
        let _ = sin.shutdown().await;
    }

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
    let mut session_id: Option<String> = None;
    let agent_id = ctx.agent_id.clone();
    let app_handle = ctx.app.clone();
    let session_key = format!("run:{}:{}", ctx.run_id, stage_id);

    if let Some(so) = stdout {
        let mut reader = BufReader::new(so);
        let mut line = String::new();
        loop {
            line.clear();
            match reader.read_line(&mut line).await {
                Ok(0) | Err(_) => break,
                Ok(_) => {}
            }
            if cancel_flag.load(Ordering::SeqCst) {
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
                let _ = app_handle.emit(
                    "agent://event",
                    json!({"sessionKey": session_key, "seq": seq, "event": ev}),
                );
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

async fn run_agent_stage(ctx: ActorContext, stage: Stage, attempt: u32, feedback: Option<String>) {
    let prompt = match build_prompt(&ctx, &stage, attempt, feedback.as_deref()) {
        Ok(p) => p,
        Err(e) => {
            send_outcome(&ctx, StageOutcome::Failed(format!("提示词渲染失败：{e}")));
            return;
        }
    };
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

    // review 阶段：有未处理发现 → 进入 on_fail（回传设计）
    let outcome = if stage.kind == "review" {
        let findings = block.as_ref().and_then(|b| b.findings).unwrap_or(0);
        if findings > 0 {
            StageOutcome::Failed(format!(
                "[评审发现] 未处理发现 {findings} 条，请逐条处理（修订设计并登记变更记录）"
            ))
        } else {
            outcome
        }
    } else {
        outcome
    };

    send_outcome(&ctx, outcome);
}

async fn run_task_check(
    ctx: ActorContext,
    def: PipelineDefinition,
    state: RunState,
    stage_id: String,
    task_id: String,
) {
    let Some(stage) = def.stages.iter().find(|s| s.id == stage_id).cloned() else {
        return;
    };
    let per_task = stage.per_task.clone();
    let mut failures: Vec<String> = Vec::new();
    let keys: Vec<String> = per_task
        .as_ref()
        .map(|p| p.commands.clone())
        .unwrap_or_else(|| vec!["build".into(), "lint".into(), "test".into()]);
    let pcmds = project_commands(&ctx);
    for key in &keys {
        let cmd = pcmds.get(key).trim().to_string();
        if cmd.is_empty() {
            continue;
        }
        match run_shell_command(&cmd, &ctx.project_root, 600).await {
            Ok((0, _)) => {}
            Ok((code, out)) => {
                failures.push(format!("{key} 命令退出码 {code}\n{}", tail_text(&out, 800)))
            }
            Err(e) => failures.push(format!("{key} 命令执行失败：{e}")),
        }
    }

    let max_fix = per_task.as_ref().map(|p| p.max_fix_rounds).unwrap_or(2);
    if failures.is_empty() {
        // 验证通过：让 Agent 继续下一任务（续同一会话）
        let feedback = format!(
            "[任务验证] 任务 {task_id} 已通过项目命令验证（{}）。请继续下一个任务，完成后仍以状态块收尾。",
            if keys.is_empty() { "未配置命令，跳过".to_string() } else { keys.join("、") }
        );
        let prompt = match build_prompt(
            &ctx,
            &stage,
            current_attempt(&state, &stage_id),
            Some(&feedback),
        ) {
            Ok(p) => p,
            Err(e) => {
                send_outcome(&ctx, StageOutcome::Failed(format!("提示词渲染失败：{e}")));
                return;
            }
        };
        let resume_sid = ctx.sessions.lock().unwrap().get(&stage_id).cloned();
        match spawn_and_collect(
            &ctx,
            &stage_id,
            &prompt,
            resume_sid.as_deref(),
            &ctx.project_root,
        )
        .await
        {
            Ok(result) => {
                if result.cancelled {
                    return;
                }
                if let Some(sid) = &result.session_id {
                    if let Ok(mut sessions) = ctx.sessions.lock() {
                        sessions.insert(stage_id.clone(), sid.clone());
                    }
                }
                let outcome = match parse_status_block(&result.text) {
                    Some(b) if b.status == StatusKind::TaskDone => {
                        StageOutcome::TaskDone(b.task.clone().unwrap_or_default())
                    }
                    _ => StageOutcome::Passed,
                };
                send_outcome(&ctx, outcome);
            }
            Err(e) => send_outcome(&ctx, StageOutcome::Failed(e)),
        }
    } else {
        let key = format!("{stage_id}:{task_id}");
        let used = {
            let mut counts = ctx.task_fail_counts.lock().unwrap();
            let c = counts.entry(key.clone()).or_insert(0);
            *c += 1;
            *c
        };
        if used <= max_fix {
            let feedback = format!(
                "[任务验证失败] 任务 {task_id} 的项目命令未通过（第 {used}/{max_fix} 次）：\n{}",
                failures.join("\n")
            );
            let prompt = match build_prompt(
                &ctx,
                &stage,
                current_attempt(&state, &stage_id),
                Some(&feedback),
            ) {
                Ok(p) => p,
                Err(e) => {
                    send_outcome(&ctx, StageOutcome::Failed(format!("提示词渲染失败：{e}")));
                    return;
                }
            };
            let resume_sid = ctx.sessions.lock().unwrap().get(&stage_id).cloned();
            match spawn_and_collect(
                &ctx,
                &stage_id,
                &prompt,
                resume_sid.as_deref(),
                &ctx.project_root,
            )
            .await
            {
                Ok(result) => {
                    if result.cancelled {
                        return;
                    }
                    if let Some(sid) = &result.session_id {
                        if let Ok(mut sessions) = ctx.sessions.lock() {
                            sessions.insert(stage_id.clone(), sid.clone());
                        }
                    }
                    let outcome = match parse_status_block(&result.text) {
                        Some(b) if b.status == StatusKind::TaskDone => {
                            StageOutcome::TaskDone(b.task.clone().unwrap_or_default())
                        }
                        _ => StageOutcome::Passed,
                    };
                    // 修复回合结束后仍需要再验证同一任务：直接递归调用检查
                    if matches!(outcome, StageOutcome::Passed) {
                        Box::pin(run_task_check(
                            ctx.clone(),
                            def.clone(),
                            state.clone(),
                            stage_id.clone(),
                            task_id.clone(),
                        ))
                        .await;
                        return;
                    }
                    send_outcome(&ctx, outcome);
                }
                Err(e) => send_outcome(&ctx, StageOutcome::Failed(e)),
            }
        } else {
            send_outcome(
                &ctx,
                StageOutcome::Failed(format!(
                    "逐任务验证失败上限（{max_fix}）耗尽：{task_id}\n{}",
                    failures.join("\n")
                )),
            );
        }
    }
}

fn current_attempt(state: &RunState, stage_id: &str) -> u32 {
    state
        .stages
        .iter()
        .find(|s| s.stage_id == stage_id)
        .map(|s| s.attempt)
        .unwrap_or(1)
}

/// 解析检查点摘要来源：`doc:<path>#<keyword>`（任意级别）或 `doc:<path>@<level>:<keyword>`（限定标题级别）。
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
}
