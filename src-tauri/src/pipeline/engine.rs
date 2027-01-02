//! 流水线状态机：`transition(state, def, cmd) -> (RunState, Vec<Effect>)` 纯函数。
//! 副作用（spawn agent、执行命令、评估门禁、持久化、发事件）由 actor 执行。
//!
//! @author chiangyang

use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::pipeline::definition::PipelineDefinition;

/// 运行级状态（序列化为 snake_case 供前端与存储使用）；`Cancelled` / `Delivered` / `Failed` 为终态。
///
/// @author chiangyang
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RunStatus {
    /// 已创建未启动。
    Queued,
    /// 某阶段执行中。
    Running,
    /// 停在检查点等待用户动作。
    WaitingCheckpoint,
    /// 需人工介入（失败且无回边 / 轮次耗尽 / 内部错误）。
    NeedsAttention,
    /// 熔断：修复轮次耗尽且策略为 `trip`，需用户重置断路器。
    Tripped,
    /// 应用退出后恢复出的中断态，可 `Resume`。
    Interrupted,
    /// 用户取消，终态。
    Cancelled,
    /// 全部阶段完成，终态。
    Delivered,
    /// 不可恢复错误（无可执行阶段 / 未知阶段种类），终态。
    Failed,
}

/// 阶段级状态。
///
/// @author chiangyang
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StageStatus {
    /// 尚未进入。
    Pending,
    /// 执行中（含逐任务验证进行中）。
    Executing,
    /// 等待用户澄清。
    WaitingInput,
    /// 通过（含澄清耗尽后按默认假设通过）。
    Passed,
    /// 失败。
    Failed,
    /// 跳过（条件不满足 / 命令未配置 / 用户跳过门禁）。
    Skipped,
}

/// 单个阶段的运行时状态（与 `def.stages` 按下标对齐）。
///
/// @author chiangyang
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StageState {
    pub stage_id: String,
    pub status: StageStatus,
    /// 进入次数，每次进入阶段加一（含修复重入）。
    pub attempt: u32,
    /// 结束标记：`DONE` / `FAILED` / 跳过原因码 / 检查点动作 id。
    pub end_status: Option<String>,
    /// 逐任务阶段当前正在处理的任务 ID。
    pub task_id: Option<String>,
    /// 进入阶段时携带的反馈（修复指令 / 用户回答），或本次失败的原因。
    pub feedback: Option<String>,
}

/// 运行处于等待态时的具体原因与载荷（`RunState.waiting`，以 `type` 字段区分）。
///
/// @author chiangyang
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Waiting {
    /// 等待用户回答澄清问题。
    Clarification {
        stage_id: String,
        questions: Vec<String>,
        round: u32,
        max: u32,
    },
    /// 停在检查点等待确认或打回。
    Checkpoint { stage_id: String },
    /// 需人工介入；`kind` 如 `on_fail_exhausted` / `internal_error`。
    Attention {
        kind: String,
        stage_id: Option<String>,
    },
    /// 逐任务机械验证进行中。
    TaskCheck { stage_id: String, task_id: String },
}

/// 一次运行的完整可序列化状态；`transition` 以克隆方式产出新状态，历史状态不被修改。
///
/// @author chiangyang
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RunState {
    pub id: String,
    pub status: RunStatus,
    /// 当前阶段在 `def.stages` 中的下标；未开始或已结束时为 `None`。
    pub current: Option<usize>,
    pub stages: Vec<StageState>,
    /// 轮次计数：键为 `<失败阶段>-><修复目标>` 或 `review:<阶段>`。
    pub rounds: HashMap<String, u32>,
    /// 是否已熔断；重置断路器后清零。
    pub tripped: bool,
    /// 逐任务阶段已通过验证的任务（键 `<阶段 id>#<任务 id>`）；与 `rounds` 中同名键的失败轮次
    /// 一起记录 4.4.12 的逐任务进度。
    #[serde(default)]
    pub task_passed: HashSet<String>,
    /// 各阶段已用的澄清次数。
    pub clarify_count: HashMap<String, u32>,
    /// 澄清耗尽后置位：后续门禁需校验 7.2 假设表。
    pub require_assumptions: bool,
    pub waiting: Option<Waiting>,
    /// 熔断重置时用户给出的新指引。
    pub last_guidance: Option<String>,
    pub summary: Option<String>,
}

impl RunState {
    /// 按定义构造 `Queued` 初始状态，所有阶段置 `Pending`。
    ///
    /// @author chiangyang
    pub fn initial(def: &PipelineDefinition, id: &str) -> Self {
        Self {
            id: id.to_string(),
            status: RunStatus::Queued,
            current: None,
            stages: def
                .stages
                .iter()
                .map(|s| StageState {
                    stage_id: s.id.clone(),
                    status: StageStatus::Pending,
                    attempt: 0,
                    end_status: None,
                    task_id: None,
                    feedback: None,
                })
                .collect(),
            rounds: HashMap::new(),
            tripped: false,
            task_passed: HashSet::new(),
            clarify_count: HashMap::new(),
            require_assumptions: false,
            waiting: None,
            last_guidance: None,
            summary: None,
        }
    }

    /// 当前阶段 id；无当前阶段（未开始 / 已结束）为 `None`。
    ///
    /// @author chiangyang
    pub fn current_stage_id<'a>(&self, def: &'a PipelineDefinition) -> Option<&'a str> {
        self.current.map(|i| def.stages[i].id.as_str())
    }
}

/// actor 回传给引擎的当前阶段结果（作为 `RunCommand::Outcome` 载荷）。
///
/// @author chiangyang
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StageOutcome {
    /// 通过。
    Passed,
    /// 失败，携带反馈文本（进入 on_fail 时作为修复指令）。
    Failed(String),
    /// 跳过，携带原因码（如 `CONDITION_NOT_MET`）。
    Skipped(String),
    /// 需要澄清，携带问题列表。
    NeedInput(Vec<String>),
    /// 逐任务阶段：单个任务完成，携带任务 ID，触发机械验证。
    TaskDone(String),
    /// 请求人工介入，载荷为 attention kind（如逐任务验证失败耗尽 / DONE 缺失任务）。
    Attention(String),
}

/// 驱动状态机的命令（UI 操作、actor 回传结果、应用恢复等）；不适用于当前状态的命令被忽略。
///
/// @author chiangyang
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RunCommand {
    /// 从 `Queued` 启动，进入第一个正常入口阶段。
    Start,
    /// actor 回传当前阶段的结果。
    Outcome(StageOutcome),
    /// 澄清回答，作为反馈重入当前阶段。
    Answer(String),
    /// 检查点动作：`action_id` 为 `confirm` / `accept` / `accept_blocked` 或打回目标的 id，`text` 为说明。
    Checkpoint { action_id: String, text: String },
    /// 熔断后重置断路器，携带用户新指引。
    ResetBreaker(String),
    /// 需人工介入时的处置：`retry_stage` / `treat_as_clarification` / `treat_as_done` / `skip_gate`。
    Attention {
        action: String,
        text: Option<String>,
    },
    /// 回滚到指定阶段，并清空其后所有阶段的状态。
    Rollback(String),
    /// 从 `Interrupted` 恢复。
    Resume,
    /// 取消运行。
    Cancel,
    /// 逐任务验证结果（4.4.12）：`passed = true` 记录该任务通过验证；`false` 把
    /// `rounds[<阶段 id>#<任务 id>]` 加一（独立于 `->` 形式的 on_fail 轮次，不影响熔断）。
    TaskChecked {
        stage_id: String,
        task_id: String,
        passed: bool,
    },
}

/// 状态转换要求 actor 执行的副作用；actor 逐个执行，结果再经 `RunCommand::Outcome` 回传。
///
/// @author chiangyang
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Effect {
    /// actor 按阶段 kind 分派：agent/review → spawn；gate → 评估；command → 执行
    StartStage {
        stage_id: String,
        attempt: u32,
        feedback: Option<String>,
    },
    /// 对刚完成的任务运行项目命令做机械验证。
    RunTaskCheck { stage_id: String, task_id: String },
    /// 打开检查点：组装载荷并推送事件。
    OpenCheckpoint { stage_id: String },
    /// 推送任意事件（如澄清待答）。
    Emit {
        event: String,
        payload: serde_json::Value,
    },
    /// 置位取消标志，终止 agent 子进程。
    StopAgent,
    /// 运行完成；主循环据此退出。
    RunFinished,
}

/// 按 id 查找阶段在 `def.stages` 中的下标。
///
/// @author chiangyang
fn find_index(def: &PipelineDefinition, id: &str) -> Option<usize> {
    def.stages.iter().position(|s| s.id == id)
}

/// 进入某阶段：状态置 Executing、attempt+1，并按阶段种类产出首个 Effect。
///
/// @author chiangyang
fn enter_stage(
    state: &mut RunState,
    def: &PipelineDefinition,
    idx: usize,
    feedback: Option<String>,
    effects: &mut Vec<Effect>,
) {
    let stage = &def.stages[idx];
    state.current = Some(idx);
    state.waiting = None;
    let ss = &mut state.stages[idx];
    ss.status = StageStatus::Executing;
    ss.attempt += 1;
    ss.end_status = None;
    ss.feedback = feedback.clone();
    match stage.kind.as_str() {
        "checkpoint" => {
            state.status = RunStatus::WaitingCheckpoint;
            state.waiting = Some(Waiting::Checkpoint {
                stage_id: stage.id.clone(),
            });
            effects.push(Effect::OpenCheckpoint {
                stage_id: stage.id.clone(),
            });
        }
        "gate" | "command" | "agent" | "review" => {
            state.status = RunStatus::Running;
            effects.push(Effect::StartStage {
                stage_id: stage.id.clone(),
                attempt: ss.attempt,
                feedback,
            });
        }
        _ => {
            state.status = RunStatus::Failed;
            state.waiting = Some(Waiting::Attention {
                kind: "internal_error".into(),
                stage_id: Some(stage.id.clone()),
            });
        }
    }
}

/// 线性推进：从 `from_idx` 的下一阶段继续；没有下一阶段则运行交付完成。
///
/// @author chiangyang
fn advance_linear(
    state: &mut RunState,
    def: &PipelineDefinition,
    from_idx: usize,
    effects: &mut Vec<Effect>,
) {
    // 线性推进：跳过 entry = on_fail 的修复阶段（它们只能经 on_fail 进入）
    let next = (from_idx + 1..def.stages.len()).find(|&i| !def.stages[i].entry_on_fail());
    match next {
        None => {
            state.current = None;
            state.status = RunStatus::Delivered;
            state.waiting = None;
            effects.push(Effect::RunFinished);
        }
        Some(idx) => enter_stage(state, def, idx, None, effects),
    }
}

/// 置为 `NeedsAttention` 并记录介入类型与关联阶段。
///
/// @author chiangyang
fn enter_attention(state: &mut RunState, kind: &str, stage_id: Option<String>) {
    state.status = RunStatus::NeedsAttention;
    state.waiting = Some(Waiting::Attention {
        kind: kind.into(),
        stage_id,
    });
}

/// 纯函数状态转换。
///
/// @author chiangyang
pub fn transition(
    state: &RunState,
    def: &PipelineDefinition,
    cmd: RunCommand,
) -> (RunState, Vec<Effect>) {
    let mut next = state.clone();
    let mut effects: Vec<Effect> = Vec::new();

    match cmd {
        RunCommand::Cancel => {
            if !matches!(next.status, RunStatus::Delivered | RunStatus::Cancelled) {
                next.status = RunStatus::Cancelled;
                next.waiting = None;
                effects.push(Effect::StopAgent);
            }
            return (next, effects);
        }
        RunCommand::Start => {
            if next.status != RunStatus::Queued {
                return (next, effects);
            }
            // 找第一个正常入口阶段（跳过 entry = on_fail 的修复阶段）
            let first = def.stages.iter().position(|s| !s.entry_on_fail());
            match first {
                Some(idx) => {
                    next.status = RunStatus::Running;
                    enter_stage(&mut next, def, idx, None, &mut effects);
                }
                None => {
                    next.status = RunStatus::Failed;
                }
            }
            return (next, effects);
        }
        RunCommand::ResetBreaker(guidance) => {
            if next.status != RunStatus::Tripped && !next.tripped {
                return (next, effects);
            }
            next.tripped = false;
            next.rounds.clear();
            next.last_guidance = Some(guidance.clone());
            // 当前阶段有 on_fail 目标则进入修复阶段，否则重跑当前阶段；两者都携带用户新指引
            if let Some(idx) = next.current {
                let target = def.stages[idx]
                    .on_fail
                    .as_ref()
                    .map(|of| of.resolve(def.meta.max_fix_rounds).target)
                    .and_then(|t| find_index(def, &t));
                match target {
                    Some(tidx) => {
                        next.status = RunStatus::Running;
                        enter_stage(
                            &mut next,
                            def,
                            tidx,
                            Some(format!("[用户新指引] {guidance}")),
                            &mut effects,
                        );
                    }
                    None => {
                        next.status = RunStatus::Running;
                        enter_stage(
                            &mut next,
                            def,
                            idx,
                            Some(format!("[用户新指引] {guidance}")),
                            &mut effects,
                        );
                    }
                }
            }
            return (next, effects);
        }
        RunCommand::Answer(text) => {
            let Some(idx) = next.current else {
                return (next, effects);
            };
            // 仅在等待澄清时生效：以用户回答作为反馈重启同一阶段（attempt 不变）
            let is_clarify = matches!(&next.waiting, Some(Waiting::Clarification { .. }));
            if is_clarify && next.stages[idx].status == StageStatus::WaitingInput {
                next.stages[idx].status = StageStatus::Executing;
                next.waiting = None;
                next.status = RunStatus::Running;
                let stage = &def.stages[idx];
                if let Some(w) = next.stages.get(idx) {
                    effects.push(Effect::StartStage {
                        stage_id: stage.id.clone(),
                        attempt: w.attempt,
                        feedback: Some(text),
                    });
                }
            }
            return (next, effects);
        }
        RunCommand::Checkpoint { action_id, text } => {
            let Some(idx) = next.current else {
                return (next, effects);
            };
            if next.status != RunStatus::WaitingCheckpoint {
                return (next, effects);
            }
            let stage = &def.stages[idx];
            if stage.kind != "checkpoint" {
                return (next, effects);
            }
            // confirm / accept
            if action_id == "confirm" || action_id == "accept" || action_id == "accept_blocked" {
                next.stages[idx].status = StageStatus::Passed;
                next.stages[idx].end_status = Some("DONE".into());
                advance_linear(&mut next, def, idx, &mut effects);
                return (next, effects);
            }
            // reject targets
            if let Some(rt) = stage.reject_targets.iter().find(|r| r.id == action_id) {
                if rt.requires_text && text.trim().is_empty() {
                    return (next, effects);
                }
                if let Some(tidx) = find_index(def, &rt.target) {
                    if rt.reset_rounds {
                        next.rounds.clear();
                    }
                    next.stages[idx].status = StageStatus::Passed; // 离开检查点（记录）
                    next.stages[idx].end_status = Some(action_id.clone());
                    next.status = RunStatus::Running;
                    enter_stage(
                        &mut next,
                        def,
                        tidx,
                        if text.trim().is_empty() {
                            None
                        } else {
                            Some(text)
                        },
                        &mut effects,
                    );
                }
            }
            return (next, effects);
        }
        RunCommand::Rollback(target_stage) => {
            if matches!(next.status, RunStatus::Delivered | RunStatus::Cancelled) {
                return (next, effects);
            }
            let Some(tidx) = find_index(def, &target_stage) else {
                return (next, effects);
            };
            // 回滚到 target 及之后的阶段：清掉这些阶段的逐任务验证进度
            let reset_ids: HashSet<&str> =
                def.stages[tidx..].iter().map(|s| s.id.as_str()).collect();
            next.task_passed.retain(|key| match key.split_once('#') {
                Some((stage, _)) => !reset_ids.contains(stage),
                None => true,
            });
            for stage in next.stages.iter_mut().skip(tidx) {
                stage.status = StageStatus::Pending;
                stage.end_status = None;
                stage.task_id = None;
                stage.feedback = None;
            }
            next.waiting = None;
            next.tripped = false;
            next.status = RunStatus::Running;
            enter_stage(&mut next, def, tidx, None, &mut effects);
            return (next, effects);
        }
        RunCommand::Resume => {
            if next.status != RunStatus::Interrupted {
                return (next, effects);
            }
            next.status = RunStatus::Running;
            match next.current {
                Some(idx) => {
                    if next.stages[idx].status == StageStatus::Passed
                        || next.stages[idx].status == StageStatus::Skipped
                    {
                        advance_linear(&mut next, def, idx, &mut effects);
                    } else {
                        enter_stage(&mut next, def, idx, None, &mut effects);
                    }
                }
                None => {
                    if let Some(first) = def.stages.iter().position(|s| !s.entry_on_fail()) {
                        enter_stage(&mut next, def, first, None, &mut effects);
                    } else {
                        next.status = RunStatus::Failed;
                    }
                }
            }
            return (next, effects);
        }
        RunCommand::TaskChecked {
            stage_id,
            task_id,
            passed,
        } => {
            let key = format!("{stage_id}#{task_id}");
            if passed {
                next.task_passed.insert(key);
            } else {
                *next.rounds.entry(key).or_insert(0) += 1;
            }
            return (next, effects);
        }
        RunCommand::Attention { action, text } => {
            if next.status != RunStatus::NeedsAttention {
                return (next, effects);
            }
            let Some(idx) = next.current else {
                return (next, effects);
            };
            match action.as_str() {
                "retry_stage" | "treat_as_clarification" => {
                    next.status = RunStatus::Running;
                    let fb = text.or_else(|| Some("请重试本阶段".to_string()));
                    enter_stage(&mut next, def, idx, fb, &mut effects);
                }
                "treat_as_done" => {
                    next.stages[idx].status = StageStatus::Passed;
                    next.stages[idx].end_status = Some("DONE".into());
                    advance_linear(&mut next, def, idx, &mut effects);
                }
                "skip_gate" => {
                    next.stages[idx].status = StageStatus::Skipped;
                    next.stages[idx].end_status = Some("USER_SKIPPED_GATE".into());
                    advance_linear(&mut next, def, idx, &mut effects);
                }
                _ => {}
            }
            return (next, effects);
        }
        RunCommand::Outcome(_) => {}
    }

    // ---- Outcome 处理 ----
    if matches!(
        next.status,
        RunStatus::Cancelled | RunStatus::Delivered | RunStatus::Tripped | RunStatus::Failed
    ) {
        // 终态忽略迟到的 Outcome（取消/熔断/已完成后返回的结果）
        return (next, effects);
    }
    let Some(idx) = next.current else {
        return (next, effects);
    };
    let stage = def.stages[idx].clone();
    let RunCommand::Outcome(outcome) = cmd else {
        return (next, effects);
    };
    // 未配置澄清轮次的阶段收到 NEED_INPUT：按失败处理（进入 on_fail/待人工介入）
    let outcome = match outcome {
        StageOutcome::NeedInput(q) if stage.max_clarifications() == 0 => {
            StageOutcome::Failed(format!("阶段需要澄清但未配置澄清轮次：{}", q.join("；")))
        }
        other => other,
    };

    match outcome {
        StageOutcome::Passed => {
            next.stages[idx].status = StageStatus::Passed;
            next.stages[idx].end_status = Some("DONE".into());
            (next, effects) = finish_pass(next, def, idx, effects);
        }
        StageOutcome::Skipped(code) => {
            next.stages[idx].status = StageStatus::Skipped;
            next.stages[idx].end_status = Some(code);
            (next, effects) = finish_pass(next, def, idx, effects);
        }
        StageOutcome::NeedInput(questions) => {
            let max = stage.max_clarifications();
            let used = *next.clarify_count.get(&stage.id).unwrap_or(&0);
            if used < max {
                next.clarify_count.insert(stage.id.clone(), used + 1);
                next.stages[idx].status = StageStatus::WaitingInput;
                next.status = RunStatus::Running;
                let round = used + 1;
                next.waiting = Some(Waiting::Clarification {
                    stage_id: stage.id.clone(),
                    questions: questions.clone(),
                    round,
                    max,
                });
                effects.push(Effect::Emit {
                    event: crate::events::CLARIFY_PENDING.into(),
                    payload: json!({
                        "runId": next.id, "stageId": stage.id, "questions": questions,
                        "round": round, "max": max
                    }),
                });
            } else {
                // 澄清耗尽：按默认假设继续；门禁将校验 7.2 假设表
                next.clarify_count.insert(stage.id.clone(), used + 1);
                next.require_assumptions = true;
                next.stages[idx].status = StageStatus::Passed;
                next.stages[idx].end_status = Some("DONE".into());
                next.waiting = None;
                (next, effects) = finish_pass(next, def, idx, effects);
            }
        }
        StageOutcome::TaskDone(task_id) => {
            // 逐任务机械验证：actor 执行项目命令，随后继续同一会话或回传失败
            next.stages[idx].task_id = Some(task_id.clone());
            next.stages[idx].status = StageStatus::Executing;
            next.waiting = Some(Waiting::TaskCheck {
                stage_id: stage.id.clone(),
                task_id: task_id.clone(),
            });
            effects.push(Effect::RunTaskCheck {
                stage_id: stage.id.clone(),
                task_id,
            });
        }
        StageOutcome::Attention(kind) => {
            next.stages[idx].status = StageStatus::Failed;
            next.stages[idx].end_status = Some("FAILED".into());
            enter_attention(&mut next, &kind, Some(stage.id.clone()));
        }
        StageOutcome::Failed(feedback) => {
            next.stages[idx].status = StageStatus::Failed;
            next.stages[idx].end_status = Some("FAILED".into());
            next.stages[idx].feedback = Some(feedback.clone());
            let Some(of_spec) = &stage.on_fail else {
                if stage.continue_on_fail {
                    (next, effects) = finish_pass(next, def, idx, effects);
                } else {
                    enter_attention(&mut next, "on_fail_exhausted", Some(stage.id.clone()));
                }
                return (next, effects);
            };
            let of = of_spec.resolve(def.meta.max_fix_rounds);
            // 轮次按「失败阶段->修复目标」分别累计；修复通过后重跑本阶段不会重置计数
            let key = format!("{}->{}", stage.id, of.target);
            let used = *next.rounds.get(&key).unwrap_or(&0);
            let max = of.max_rounds.unwrap_or(def.meta.max_fix_rounds);
            if used < max {
                next.rounds.insert(key, used + 1);
                match find_index(def, &of.target) {
                    Some(tidx) => {
                        next.status = RunStatus::Running;
                        enter_stage(&mut next, def, tidx, Some(feedback), &mut effects);
                    }
                    None => enter_attention(&mut next, "internal_error", Some(stage.id.clone())),
                }
            } else if of.on_exhausted == "trip" {
                next.tripped = true;
                next.status = RunStatus::Tripped;
                next.waiting = Some(Waiting::Attention {
                    kind: "on_fail_exhausted".into(),
                    stage_id: Some(stage.id.clone()),
                });
            } else {
                enter_attention(&mut next, "on_fail_exhausted", Some(stage.id.clone()));
            }
        }
    }
    (next, effects)
}

/// 阶段通过后的收尾：review 阶段若反馈中含评审发现信号则回传 `target`（受 `max_rounds` 约束），否则线性推进。
///
/// @author chiangyang
fn finish_pass(
    mut next: RunState,
    def: &PipelineDefinition,
    idx: usize,
    mut effects: Vec<Effect>,
) -> (RunState, Vec<Effect>) {
    let stage = &def.stages[idx];
    // review 阶段：仍有未处理发现（FINDINGS > 0）→ 回传 target，受 max_rounds 约束
    if stage.kind == "review" {
        if let Some(target) = &stage.target {
            let max = stage.max_rounds.unwrap_or(2);
            let key = format!("review:{}", stage.id);
            let used = *next.rounds.get(&key).unwrap_or(&0);
            // 以反馈文本 “[评审发现]” 作为需要回到 target 的信号
            let needs_fix = next.stages[idx]
                .feedback
                .as_deref()
                .map(|f| f.contains("[评审发现]"))
                .unwrap_or(false);
            if needs_fix && used < max {
                next.rounds.insert(key, used + 1);
                if let Some(tidx) = find_index(def, target) {
                    let fb = next.stages[idx].feedback.clone();
                    next.status = RunStatus::Running;
                    enter_stage(&mut next, def, tidx, fb, &mut effects);
                    return (next, effects);
                }
            }
        }
    }
    advance_linear(&mut next, def, idx, &mut effects);
    (next, effects)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pipeline::definition::parse_definition;

    fn def(toml: &str) -> PipelineDefinition {
        parse_definition(toml).unwrap()
    }

    fn mini_def() -> PipelineDefinition {
        def(r#"
[meta]
id = "mini"
name = "Mini"
max_fix_rounds = 2

[[stages]]
id = "req"
name = "需求"
kind = "agent"
max_clarifications = 1
prompt = "p"
outputs = ["docs/01-srs.md"]

[[stages]]
id = "cp1"
name = "确认"
kind = "checkpoint"
document = "docs/01-srs.md"
[[stages.reject_targets]]
id = "revise"
label = "要求修改"
target = "req"
requires_text = true

[[stages]]
id = "fix"
name = "修复"
kind = "agent"
entry = "on_fail"
prompt = "fix"

[[stages]]
id = "test"
name = "测试"
kind = "command"
command = "true"
on_fail = { target = "fix", max_rounds = 2, on_exhausted = "trip" }
"#)
    }

    fn pass(def: &PipelineDefinition, state: &RunState) -> (RunState, Vec<Effect>) {
        transition(state, def, RunCommand::Outcome(StageOutcome::Passed))
    }

    #[test]
    fn start_enters_first_stage_and_linear_pass_delivers() {
        let d = mini_def();
        let s = RunState::initial(&d, "r-1");
        assert_eq!(s.status, RunStatus::Queued);
        let (s, eff) = transition(&s, &d, RunCommand::Start);
        assert_eq!(s.status, RunStatus::Running);
        assert_eq!(s.current_stage_id(&d), Some("req"));
        assert!(
            matches!(eff.as_slice(), [Effect::StartStage { stage_id, .. }] if stage_id == "req")
        );

        // req pass → cp1 checkpoint（WaitingCheckpoint + OpenCheckpoint）
        let (s, eff) = pass(&d, &s);
        assert_eq!(s.status, RunStatus::WaitingCheckpoint);
        assert!(
            matches!(eff.as_slice(), [Effect::OpenCheckpoint { stage_id }] if stage_id == "cp1")
        );

        // confirm → 线性进入 test
        let (s, eff) = transition(
            &s,
            &d,
            RunCommand::Checkpoint {
                action_id: "confirm".into(),
                text: String::new(),
            },
        );
        assert_eq!(s.current_stage_id(&d), Some("test"));
        assert_eq!(s.status, RunStatus::Running);
        assert!(
            matches!(eff.as_slice(), [Effect::StartStage { stage_id, .. }] if stage_id == "test")
        );

        // test pass → 跳过 fix（entry on_fail）→ 结束 → Delivered
        let (s, eff) = pass(&d, &s);
        assert_eq!(s.status, RunStatus::Delivered);
        assert_eq!(s.current, None);
        assert!(matches!(eff.as_slice(), [Effect::RunFinished]));
    }

    #[test]
    fn checkpoint_reject_requires_text_and_returns_to_target() {
        let d = mini_def();
        let s = RunState::initial(&d, "r-1");
        let (s, _) = transition(&s, &d, RunCommand::Start);
        let (s, _) = pass(&d, &s); // cp1
                                   // 空文本被忽略
        let (s2, _) = transition(
            &s,
            &d,
            RunCommand::Checkpoint {
                action_id: "revise".into(),
                text: " ".into(),
            },
        );
        assert_eq!(s2.current_stage_id(&d), Some("cp1"));
        let (s3, eff) = transition(
            &s,
            &d,
            RunCommand::Checkpoint {
                action_id: "revise".into(),
                text: "补充导出需求".into(),
            },
        );
        assert_eq!(s3.current_stage_id(&d), Some("req"));
        assert!(
            matches!(eff.as_slice(), [Effect::StartStage { stage_id, feedback: Some(f), .. }] if stage_id == "req" && f == "补充导出需求")
        );
    }

    #[test]
    fn clarification_rounds_then_exhausted_sets_require_assumptions() {
        let d = mini_def();
        let s = RunState::initial(&d, "r-1");
        let (s, _) = transition(&s, &d, RunCommand::Start);
        let (s, eff) = transition(
            &s,
            &d,
            RunCommand::Outcome(StageOutcome::NeedInput(vec!["目标用户?".into()])),
        );
        assert_eq!(s.stages[0].status, StageStatus::WaitingInput);
        assert!(matches!(
            &s.waiting,
            Some(Waiting::Clarification {
                round: 1,
                max: 1,
                ..
            })
        ));
        assert!(
            matches!(eff.as_slice(), [Effect::Emit { event, .. }] if event == "clarify://pending")
        );

        // Answer → 继续同一阶段
        let (s, eff) = transition(&s, &d, RunCommand::Answer("个人开发者".into()));
        assert_eq!(s.stages[0].status, StageStatus::Executing);
        assert!(
            matches!(eff.as_slice(), [Effect::StartStage { stage_id, feedback: Some(f), .. }] if stage_id == "req" && f == "个人开发者")
        );

        // 第二轮 NeedInput 超过上限（max=1）→ 自动继续并要求 7.2 假设表
        let (s, _) = transition(
            &s,
            &d,
            RunCommand::Outcome(StageOutcome::NeedInput(vec!["还有?".into()])),
        );
        assert!(s.require_assumptions);
        assert_eq!(s.current_stage_id(&d), Some("cp1"));
        assert_eq!(s.status, RunStatus::WaitingCheckpoint);
    }

    #[test]
    fn failed_with_on_fail_rounds_then_trips_and_reset_continues_from_fix() {
        let d = mini_def();
        // 直接构造运行到 test 阶段的状态
        let s = RunState::initial(&d, "r-1");
        let (mut s, _) = transition(&s, &d, RunCommand::Start);
        (s, _) = pass(&d, &s); // cp1
        (s, _) = transition(
            &s,
            &d,
            RunCommand::Checkpoint {
                action_id: "confirm".into(),
                text: String::new(),
            },
        );
        assert_eq!(s.current_stage_id(&d), Some("test"));

        for round in 1..=2 {
            let (s2, eff) = transition(
                &s,
                &d,
                RunCommand::Outcome(StageOutcome::Failed("退出码 1".into())),
            );
            assert_eq!(s2.current_stage_id(&d), Some("fix"));
            assert_eq!(s2.rounds.get("test->fix"), Some(&round));
            assert!(
                matches!(eff.as_slice(), [Effect::StartStage { stage_id, feedback: Some(_), .. }] if stage_id == "fix")
            );
            // fix pass → 线性进入 test
            let (s3, _) = pass(&d, &s2);
            assert_eq!(s3.current_stage_id(&d), Some("test"));
            s = s3;
        }
        // 第 3 次失败：已用 2 轮达上限 → trip
        let (s, _) = transition(
            &s,
            &d,
            RunCommand::Outcome(StageOutcome::Failed("再失败".into())),
        );
        assert_eq!(s.status, RunStatus::Tripped);
        assert!(s.tripped);

        // reset_breaker：轮次清零，进入 fix 携带指引
        let (s, eff) = transition(&s, &d, RunCommand::ResetBreaker("改方案 B".into()));
        assert_eq!(s.status, RunStatus::Running);
        assert!(!s.tripped);
        assert!(s.rounds.is_empty());
        assert_eq!(s.current_stage_id(&d), Some("fix"));
        assert!(
            matches!(eff.as_slice(), [Effect::StartStage { stage_id, feedback: Some(f), .. }] if stage_id == "fix" && f.contains("改方案 B"))
        );
    }

    #[test]
    fn task_done_emits_task_check_and_keeps_stage_executing() {
        let d = mini_def();
        let s = RunState::initial(&d, "r-1");
        let (s, _) = transition(&s, &d, RunCommand::Start);
        let (s, eff) = transition(
            &s,
            &d,
            RunCommand::Outcome(StageOutcome::TaskDone("T1".into())),
        );
        assert_eq!(s.stages[0].task_id.as_deref(), Some("T1"));
        assert_eq!(s.stages[0].status, StageStatus::Executing);
        assert!(
            matches!(eff.as_slice(), [Effect::RunTaskCheck { stage_id, task_id }] if stage_id == "req" && task_id == "T1")
        );
    }

    #[test]
    fn task_checked_records_passed_and_rounds_without_touching_on_fail_rounds() {
        let d = mini_def();
        let s = RunState::initial(&d, "r-1");
        let (s, _) = transition(&s, &d, RunCommand::Start);
        let (s, _) = transition(
            &s,
            &d,
            RunCommand::TaskChecked {
                stage_id: "req".into(),
                task_id: "T1".into(),
                passed: true,
            },
        );
        assert!(s.task_passed.contains("req#T1"));
        let (s, _) = transition(
            &s,
            &d,
            RunCommand::TaskChecked {
                stage_id: "req".into(),
                task_id: "T2".into(),
                passed: false,
            },
        );
        assert_eq!(s.rounds.get("req#T2"), Some(&1));
        // 不影响运行状态，也不产生 `->` 形式的 on_fail 轮次键
        assert_eq!(s.status, RunStatus::Running);
        assert!(!s.rounds.contains_key("test->fix"));
        // 回滚到 req 会清掉该阶段的逐任务进度
        let (s, _) = transition(&s, &d, RunCommand::Rollback("req".into()));
        assert!(!s.task_passed.contains("req#T1"));
        assert!(!s.task_passed.contains("req#T2"));
    }

    #[test]
    fn attention_outcome_sets_needs_attention_kind() {
        let d = mini_def();
        let s = RunState::initial(&d, "r-1");
        let (s, _) = transition(&s, &d, RunCommand::Start);
        let (s, _) = transition(
            &s,
            &d,
            RunCommand::Outcome(StageOutcome::Attention("task_validation_exhausted".into())),
        );
        assert_eq!(s.status, RunStatus::NeedsAttention);
        assert!(matches!(
            &s.waiting,
            Some(Waiting::Attention { kind, stage_id: Some(st) }) if kind == "task_validation_exhausted" && st == "req"
        ));
    }

    #[test]
    fn cancel_and_failure_without_on_fail_needs_attention() {
        let d = mini_def();
        let s = RunState::initial(&d, "r-1");
        let (s, _) = transition(&s, &d, RunCommand::Start);
        let (s, eff) = transition(&s, &d, RunCommand::Cancel);
        assert_eq!(s.status, RunStatus::Cancelled);
        assert!(matches!(eff.as_slice(), [Effect::StopAgent]));

        // 无 on_fail 的阶段失败 → NeedsAttention
        let d2 = def(r#"
[meta]
id = "m"
name = "M"
[[stages]]
id = "a"
name = "A"
kind = "agent"
prompt = "p"
"#);
        let s = RunState::initial(&d2, "r");
        let (s, _) = transition(&s, &d2, RunCommand::Start);
        let (s, _) = transition(
            &s,
            &d2,
            RunCommand::Outcome(StageOutcome::Failed("x".into())),
        );
        assert_eq!(s.status, RunStatus::NeedsAttention);
    }

    #[test]
    fn history_is_immutable_pure_function() {
        let d = mini_def();
        let s = RunState::initial(&d, "r-1");
        let s_before = s.clone();
        let (s2, _) = transition(&s, &d, RunCommand::Start);
        assert_eq!(s, s_before);
        assert_ne!(s2, s_before);
    }

    #[test]
    fn attention_actions_resolve_needs_attention() {
        let d = def(r#"
[meta]
id = "m"
name = "M"
[[stages]]
id = "a"
name = "A"
kind = "agent"
prompt = "p"
[[stages]]
id = "b"
name = "B"
kind = "agent"
prompt = "p"
"#);
        let s = RunState::initial(&d, "r");
        let (s, _) = transition(&s, &d, RunCommand::Start);
        let (s, _) = transition(
            &s,
            &d,
            RunCommand::Outcome(StageOutcome::Failed("x".into())),
        );
        assert_eq!(s.status, RunStatus::NeedsAttention);

        // retry_stage：重入同一阶段
        let (s2, eff) = transition(
            &s,
            &d,
            RunCommand::Attention {
                action: "retry_stage".into(),
                text: Some("请再试".into()),
            },
        );
        assert_eq!(s2.status, RunStatus::Running);
        assert_eq!(s2.current_stage_id(&d), Some("a"));
        assert!(
            matches!(eff.as_slice(), [Effect::StartStage { stage_id, feedback: Some(f), .. }] if stage_id == "a" && f == "请再试")
        );

        // treat_as_done：通过并前进
        let (s3, eff) = transition(
            &s,
            &d,
            RunCommand::Attention {
                action: "treat_as_done".into(),
                text: None,
            },
        );
        assert_eq!(s3.current_stage_id(&d), Some("b"));
        assert!(matches!(eff.as_slice(), [Effect::StartStage { stage_id, .. }] if stage_id == "b"));

        // skip_gate：跳过当前阶段前进
        let (s4, _) = transition(
            &s,
            &d,
            RunCommand::Attention {
                action: "skip_gate".into(),
                text: None,
            },
        );
        assert_eq!(s4.stages[0].status, StageStatus::Skipped);
        assert_eq!(s4.current_stage_id(&d), Some("b"));

        // 非 NeedsAttention 时忽略
        let (s5, eff) = transition(
            &s3,
            &d,
            RunCommand::Attention {
                action: "retry_stage".into(),
                text: None,
            },
        );
        assert_eq!(s5, s3);
        assert!(eff.is_empty());
    }

    #[test]
    fn resume_from_interrupted_reenters_current_stage() {
        let d = mini_def();
        let s = RunState::initial(&d, "r-1");
        let (s, _) = transition(&s, &d, RunCommand::Start);
        let (mut s, _) = pass(&d, &s); // 进入 cp1（WaitingCheckpoint）
        assert_eq!(s.current_stage_id(&d), Some("cp1"));
        // 模拟应用退出后恢复：只把 Running/Waiting 状态标为 Interrupted 的情形不适用于检查点；
        // 这里构造一个执行中的中断：回到 req 阶段执行中
        s.status = RunStatus::Interrupted;
        s.current = Some(0);
        s.stages[0].status = StageStatus::Executing;
        let (s2, eff) = transition(&s, &d, RunCommand::Resume);
        assert_eq!(s2.status, RunStatus::Running);
        assert_eq!(s2.current_stage_id(&d), Some("req"));
        assert!(
            matches!(eff.as_slice(), [Effect::StartStage { stage_id, .. }] if stage_id == "req")
        );

        // 非 Interrupted 状态忽略 Resume
        let (s3, eff) = transition(&s2, &d, RunCommand::Resume);
        assert_eq!(s3, s2);
        assert!(eff.is_empty());
    }

    #[test]
    fn rollback_resets_target_and_later_stages() {
        let d = mini_def();
        let s = RunState::initial(&d, "r-1");
        let (s, _) = transition(&s, &d, RunCommand::Start);
        let (s, _) = pass(&d, &s); // cp1
        let (s, _) = transition(
            &s,
            &d,
            RunCommand::Checkpoint {
                action_id: "confirm".into(),
                text: String::new(),
            },
        );
        assert_eq!(s.current_stage_id(&d), Some("test"));
        let (s2, eff) = transition(&s, &d, RunCommand::Rollback("req".into()));
        assert_eq!(s2.current_stage_id(&d), Some("req"));
        assert_eq!(s2.status, RunStatus::Running);
        assert_eq!(s2.stages[0].status, StageStatus::Executing);
        assert_eq!(s2.stages[1].status, StageStatus::Pending);
        assert_eq!(s2.stages[2].status, StageStatus::Pending);
        assert_eq!(s2.stages[3].status, StageStatus::Pending);
        assert!(
            matches!(eff.as_slice(), [Effect::StartStage { stage_id, .. }] if stage_id == "req")
        );
        // 未知阶段被忽略
        let (s3, eff3) = transition(&s2, &d, RunCommand::Rollback("nope".into()));
        assert_eq!(s3, s2);
        assert!(eff3.is_empty());
    }
}
