//! 流水线状态机：`transition(state, def, cmd) -> (RunState, Vec<Effect>)` 纯函数。
//! 副作用（spawn agent、执行命令、评估门禁、持久化、发事件）由 actor 执行。

use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::pipeline::definition::PipelineDefinition;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RunStatus {
    Queued,
    Running,
    WaitingCheckpoint,
    NeedsAttention,
    Tripped,
    Interrupted,
    Cancelled,
    Delivered,
    Failed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StageStatus {
    Pending,
    Executing,
    WaitingInput,
    Passed,
    Failed,
    Skipped,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StageState {
    pub stage_id: String,
    pub status: StageStatus,
    pub attempt: u32,
    pub end_status: Option<String>,
    pub task_id: Option<String>,
    pub feedback: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Waiting {
    Clarification {
        stage_id: String,
        questions: Vec<String>,
        round: u32,
        max: u32,
    },
    Checkpoint {
        stage_id: String,
    },
    Attention {
        kind: String,
        stage_id: Option<String>,
    },
    TaskCheck {
        stage_id: String,
        task_id: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RunState {
    pub id: String,
    pub status: RunStatus,
    pub current: Option<usize>,
    pub stages: Vec<StageState>,
    pub rounds: HashMap<String, u32>,
    pub tripped: bool,
    pub clarify_count: HashMap<String, u32>,
    pub require_assumptions: bool,
    pub waiting: Option<Waiting>,
    pub last_guidance: Option<String>,
    pub summary: Option<String>,
}

impl RunState {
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
            clarify_count: HashMap::new(),
            require_assumptions: false,
            waiting: None,
            last_guidance: None,
            summary: None,
        }
    }

    pub fn current_stage_id<'a>(&self, def: &'a PipelineDefinition) -> Option<&'a str> {
        self.current.map(|i| def.stages[i].id.as_str())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StageOutcome {
    Passed,
    Failed(String),
    Skipped(String),
    NeedInput(Vec<String>),
    TaskDone(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RunCommand {
    Start,
    Outcome(StageOutcome),
    Answer(String),
    Checkpoint {
        action_id: String,
        text: String,
    },
    ResetBreaker(String),
    Attention {
        action: String,
        text: Option<String>,
    },
    Rollback(String),
    Resume,
    Cancel,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Effect {
    /// actor 按阶段 kind 分派：agent/review → spawn；gate → 评估；command → 执行
    StartStage {
        stage_id: String,
        attempt: u32,
        feedback: Option<String>,
    },
    RunTaskCheck {
        stage_id: String,
        task_id: String,
    },
    OpenCheckpoint {
        stage_id: String,
    },
    Emit {
        event: String,
        payload: serde_json::Value,
    },
    StopAgent,
    RunFinished,
}

fn find_index(def: &PipelineDefinition, id: &str) -> Option<usize> {
    def.stages.iter().position(|s| s.id == id)
}

/// 进入某阶段：状态置 Executing、attempt+1，并按阶段种类产出首个 Effect。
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

fn enter_attention(state: &mut RunState, kind: &str, stage_id: Option<String>) {
    state.status = RunStatus::NeedsAttention;
    state.waiting = Some(Waiting::Attention {
        kind: kind.into(),
        stage_id,
    });
}

/// 纯函数状态转换。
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
            for i in tidx..def.stages.len() {
                next.stages[i].status = StageStatus::Pending;
                next.stages[i].end_status = None;
                next.stages[i].task_id = None;
                next.stages[i].feedback = None;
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
                    event: "clarify://pending".into(),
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
