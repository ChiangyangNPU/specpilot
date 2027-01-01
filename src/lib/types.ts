/**
 * DTO 定义：与 02-design.md §9.2.1 及 src-tauri 的 serde 结构一一对应。
 *
 * 命名约定：后端 serde 结构（`ProjectDto`、`AgentStatusDto`、`SettingsDto` 等）统一 `rename_all = "camelCase"`，
 * 载荷到前端时字段已是 camelCase，故此处与后端字段同名直用；例外是 `AgentEvent` 各变体内部仍为 snake_case（见该类型注释）。
 *
 * @author chiangyang
 */

/**
 * 与后端 src-tauri/src/events.rs / 02-design §9.3 同步的事件名常量。
 *
 * @author chiangyang
 */
export const EVENT_NAMES = {
  agentEvent: "agent://event",
  runUpdated: "run://updated",
  runStage: "run://stage",
  gateResult: "gate://result",
  commandOutput: "command://output",
  commandFinished: "command://finished",
  checkpointPending: "checkpoint://pending",
  clarifyPending: "clarify://pending",
  skillStatus: "skill://status",
  workspaceChanged: "workspace://changed",
  gitChanged: "git://changed",
  terminalOutput: "terminal://output",
  terminalClosed: "terminal://closed",
  appError: "app://error",
} as const;

/**
 * 支持的 Agent CLI 标识（claude / codex / deepseek），与后端 `start_run` 校验的 agent_id 取值一致。
 *
 * @author chiangyang
 */
export type AgentId = "claude" | "codex" | "deepseek";
/**
 * 权限模式：`workspace_auto` 工作区内自动，`full_auto` 完全自动；对应后端 `AgentSettingsDto.permission`。
 *
 * @author chiangyang
 */
export type PermissionMode = "workspace_auto" | "full_auto";
/**
 * Agent 登录态，对应后端 `agent/login.rs` 的 `LoginState`（序列化为 yes / no / unknown）。
 *
 * @author chiangyang
 */
export type LoginState = "yes" | "no" | "unknown";
/**
 * 当前平台是否提供命令沙箱，对应后端 `platform/sandbox.rs` 的 `SandboxCapability`。
 *
 * @author chiangyang
 */
export type SandboxCapability = "available" | "unavailable";
/**
 * 运行状态机取值，对应后端 `pipeline/engine.rs` 的 `RunStatus`（snake_case 序列化）。
 *
 * @author chiangyang
 */
export type RunStatus =
  | "queued"
  | "running"
  | "waiting_checkpoint"
  | "needs_attention"
  | "tripped"
  | "interrupted"
  | "cancelled"
  | "delivered"
  | "failed";
/**
 * 阶段状态，对应后端 `pipeline/engine.rs` 的 `StageStatus`。
 *
 * @author chiangyang
 */
export type StageStatus =
  | "pending"
  | "executing"
  | "waiting_input"
  | "passed"
  | "failed"
  | "skipped";
/**
 * 阶段类型名（流水线定义中 `stage.kind` 的字面值）。
 *
 * @author chiangyang
 */
export type StageKindName = "agent" | "command" | "gate" | "checkpoint" | "review";
/**
 * 阶段入口：`normal` 正常顺序进入，`on_fail` 仅作为失败后的修复回边进入（不计入进度）。
 *
 * @author chiangyang
 */
export type StageEntry = "normal" | "on_fail";
/**
 * 阶段被跳过的原因码，对应后端 `gate/spec.rs` 的 `SkipReason.code`。
 *
 * @author chiangyang
 */
export type SkipCode =
  | "CONDITION_NOT_MET"
  | "COMMAND_NOT_CONFIGURED"
  | "OUTPUTS_NOT_COMMITTED"
  | "USER_SKIPPED_GATE";
/**
 * 待人工介入的原因种类，供 `RunDto.attention.kind` 使用。
 *
 * @author chiangyang
 */
export type AttentionKind =
  | "on_fail_exhausted"
  | "no_status_block"
  | "task_validation_exhausted"
  | "review_not_resolved"
  | "internal_error";
/**
 * 待人工介入时可供用户选择的动作，对应 `resolve_attention(runId, action, text)` 的 action 参数。
 *
 * @author chiangyang
 */
export type AttentionAction =
  | "retry_stage"
  | "skip_gate"
  | "treat_as_clarification"
  | "treat_as_done";
/**
 * Skill 源状态，对应后端 `SkillStatus.state` 的取值。
 *
 * @author chiangyang
 */
export type SkillState = "not_ready" | "pulling" | "switching" | "ready" | "failed";

/**
 * 项目构建 / 检查 / 测试命令（全空合法），对应后端 `cmd/projects.rs` 的 `ProjectCommandsDto`。
 *
 * @author chiangyang
 */
export interface ProjectCommands {
  build: string | null;
  lint: string | null;
  test: string | null;
}

/**
 * 最近项目 / 已打开项目，对应后端 `cmd/projects.rs` 的 `ProjectDto`（`list_projects` / `open_project` 返回）。
 *
 * @author chiangyang
 */
export interface ProjectDto {
  id: number;
  path: string;
  name: string;
  /** 目录当前是否存在。 */
  exists: boolean;
  lastOpenedAt: number | null;
  isGitRepo: boolean | null;
  commands: ProjectCommands | null;
}

/**
 * 单个 Agent 的用户设置，对应后端 `cmd/agents.rs` 的 `AgentSettingsDto`。
 *
 * @author chiangyang
 */
export interface AgentSettings {
  /** 为 null 时使用 CLI 默认模型。 */
  model: string | null;
  permission: PermissionMode;
  /** 自定义 CLI 可执行文件路径。 */
  path: string | null;
}

/**
 * Agent 探测结果，对应后端 `cmd/agents.rs` 的 `AgentStatusDto`（`list_agents` / `refresh_agents` 返回）。
 *
 * @author chiangyang
 */
export interface AgentStatus {
  id: AgentId;
  installed: boolean;
  path: string | null;
  version: string | null;
  login: LoginState;
  sandbox: SandboxCapability | null;
  settings: AgentSettings;
  /** 探测时间戳（ms）。 */
  checkedAt: number | null;
}

/**
 * 对话会话，对应后端 `cmd/chat.rs` 的 `ChatSessionDto`。
 *
 * @author chiangyang
 */
export interface ChatSessionDto {
  id: string;
  projectId: number;
  agentId: AgentId;
  /** Agent CLI 侧的会话 id，用于续聊。 */
  cliSessionId: string | null;
  title: string;
  model: string | null;
  permission: PermissionMode;
  createdAt: number;
  messageCount: number;
}

/**
 * 工具调用开始事件，对应后端 `agent/event.rs` 的 `AgentEvent::ToolCallStart`。
 * 注意：`AgentEvent` 以 snake_case 的 `type` 作判别字段，变体内字段保持 snake_case（`call_id` 等）。
 *
 * @author chiangyang
 */
export interface ToolCallStartEvent {
  type: "tool_call_start";
  call_id: string;
  tool: "read_file" | "write_file" | "command" | "other";
  target: string;
  detail: string | null;
}
/**
 * 工具调用结束事件，对应后端 `AgentEvent::ToolCallEnd`；`exit_code` 仅命令类工具有值。
 *
 * @author chiangyang
 */
export interface ToolCallEndEvent {
  type: "tool_call_end";
  call_id: string;
  ok: boolean;
  exit_code: number | null;
  output: string | null;
}
/**
 * 文本增量事件，对应后端 `AgentEvent::TextDelta`；`kind` 区分正文与推理（reasoning）。
 *
 * @author chiangyang
 */
export interface TextDeltaEvent {
  type: "text_delta";
  text: string;
  kind: "text" | "reasoning";
}
/**
 * 文件变更事件，对应后端 `AgentEvent::FileChange`。
 *
 * @author chiangyang
 */
export interface FileChangeEvent {
  type: "file_change";
  call_id: string | null;
  path: string;
  op: "add" | "update" | "delete";
  diff: string | null;
}
/**
 * 回合完成事件，对应后端 `AgentEvent::Completed`。
 *
 * @author chiangyang
 */
export interface CompletedEvent {
  type: "completed";
  session_id: string | null;
  final_text: string | null;
  turns: number | null;
  cost_usd: number | null;
}
/**
 * 错误事件，对应后端 `AgentEvent::Error`；`fatal` 为 true 表示本次消息终止。
 *
 * @author chiangyang
 */
export interface ErrorEvent {
  type: "error";
  code: string;
  message: string;
  fatal: boolean;
}
/**
 * 生成被停止事件，对应后端 `AgentEvent::Stopped`。
 *
 * @author chiangyang
 */
export interface StoppedEvent {
  type: "stopped";
  reason: string;
}
/**
 * 无法识别的原始输出行，对应后端 `AgentEvent::Unknown`（原文已脱敏并截断）。
 *
 * @author chiangyang
 */
export interface UnknownEvent {
  type: "unknown";
  raw: string;
}
/**
 * Agent 会话已建立事件，对应后端 `AgentEvent::SessionStarted`。
 *
 * @author chiangyang
 */
export interface SessionStartedEvent {
  type: "session_started";
  session_id: string;
  model: string | null;
}
/**
 * 统一 Agent 事件联合类型，对应后端 `agent/event.rs` 的 `AgentEvent` 枚举（claude / codex 的差异在后端解析器内消化）。
 * 经 `agent://event` 推送，载荷形如 `{ sessionKey, seq, event }`。
 *
 * @author chiangyang
 */
export type AgentEvent =
  | SessionStartedEvent
  | TextDeltaEvent
  | ToolCallStartEvent
  | ToolCallEndEvent
  | FileChangeEvent
  | CompletedEvent
  | ErrorEvent
  | StoppedEvent
  | UnknownEvent;

/**
 * 对话消息，对应后端 `cmd/chat.rs` 的 `ChatMessageDto`（`list_messages` 返回；`events` 为该消息的过程事件）。
 *
 * @author chiangyang
 */
export interface ChatMessageDto {
  id: number;
  sessionId: string;
  role: "user" | "assistant" | "error";
  content: string;
  status: "pending" | "streaming" | "done" | "stopped" | "error";
  errorCode: string | null;
  /** 产生该消息的 Agent 进程运行 id（对应日志文件名）。 */
  processRunId: string | null;
  createdAt: number;
  events: AgentEvent[];
}

/**
 * 镜像拉取失败信息，对应后端 `skill/mod.rs` 的 `MirrorError`。
 *
 * @author chiangyang
 */
export interface MirrorError {
  url: string;
  branch: string;
  code: string;
  params: Record<string, unknown>;
}

/**
 * Skill 源状态，对应后端 `skill/mod.rs` 的 `SkillStatus`（经 `skill://status` 推送）。
 *
 * @author chiangyang
 */
export interface SkillStatus {
  state: SkillState;
  source:
    | { kind: "remote"; url: string; branch: string; mirror: "gitee" | "github" | null }
    | { kind: "local"; dir: string }
    | null;
  commit: string | null;
  commitDate: string | null;
  update: "unknown" | "up_to_date" | "update_available";
  errors: MirrorError[];
}

/**
 * 流水线定义校验错误，对应后端 `pipeline/definition.rs` 的 `ValidationError`。
 *
 * @author chiangyang
 */
export interface ValidationError {
  code: string;
  line: number | null;
  col: number | null;
  fieldPath: string | null;
  params: Record<string, unknown>;
}

/**
 * 流水线摘要（列表项），对应后端 `cmd/pipelines.rs` 的 `PipelineSummary`。
 *
 * @author chiangyang
 */
export interface PipelineSummary {
  id: string;
  name: string;
  version: string;
  enabled: boolean;
  builtin: boolean;
  valid: boolean;
  errors: ValidationError[];
}

/**
 * 启动运行请求，对应后端 `cmd/runs.rs` 的 `StartRunRequest`（`start_run` 的 `req` 参数，camelCase 反序列化）。
 *
 * @author chiangyang
 */
export interface StartRunRequest {
  projectId: number;
  requirement: string;
  pipelineId: string;
  agentId: AgentId;
  model: string | null;
  permission: PermissionMode;
  useWorktree: boolean;
  title: string | null;
  /** 用户已确认在无沙箱平台继续运行时置 true。 */
  confirmSandboxUnavailable: boolean;
}

/**
 * 跳过信息（原因码 + 结构化参数），对应后端 `gate/spec.rs` 的 `SkipReason`。
 *
 * @author chiangyang
 */
export interface SkipInfo {
  code: SkipCode;
  params: Record<string, unknown>;
}

/**
 * 待人工介入说明：原因与可用动作，供 `RunDto.attention` 使用；对应 02-design §9.2.1 `Attention`。
 *
 * @author chiangyang
 */
export interface Attention {
  kind: AttentionKind;
  stageId: string | null;
  taskId: string | null;
  edge: string | null;
  rounds: number | null;
  lastMessage: string | null;
  missing: string[] | null;
  actions: AttentionAction[];
}

/**
 * 阶段 DTO，对应 02-design §9.2.1 `StageDto`；后端由 `pipeline/actor.rs` 的 `run_payload` 构造。
 *
 * @author chiangyang
 */
export interface StageDto {
  stageId: string;
  name: string;
  kind: StageKindName;
  entry: StageEntry;
  status: StageStatus;
  attempt: number;
  endStatus: string | null;
  rounds: number | null;
  maxRounds: number | null;
  gatePassed: boolean | null;
  skipped: SkipInfo | null;
  summary: string | null;
  taskId: string | null;
  cliSessionId: string | null;
}

/**
 * 阶段分组（工作阶段 / 检查点），供 `RunDto.groups` 使用。
 *
 * @author chiangyang
 */
export interface StageGroupDto {
  id: string;
  kind: "work" | "checkpoint";
  stages: StageDto[];
}

/**
 * 运行记录，对应 02-design §9.2.1 `RunDto`；后端由 `pipeline/actor.rs` 的 `run_payload` 构造，
 * 经 `list_runs` / `get_run` / `run://updated` 下发。
 *
 * @author chiangyang
 */
export interface RunDto {
  id: string;
  projectId: number;
  title: string;
  status: RunStatus;
  pipelineId: string;
  pipelineVersion: string;
  agentId: AgentId;
  model: string | null;
  permission: PermissionMode;
  /** 实际生效的权限档位（可能被沙箱不可用等条件降级）。 */
  effectivePermission: PermissionMode | null;
  sandbox: SandboxCapability | null;
  skillCommit: string | null;
  skillSource: "remote" | "local" | null;
  currentStageId: string | null;
  /** 运行级等待原因；澄清等待只挂在阶段上，故仅可能为 clarification。 */
  waitingFor: "clarification" | null;
  rounds: number;
  maxRounds: number;
  tripped: boolean;
  worktreePath: string | null;
  worktreeBranch: string | null;
  /** 活动运行中已通过阶段的产物路径，编辑器只读、后端拒绝写入。 */
  frozenOutputs: string[];
  attention: Attention | null;
  groups: StageGroupDto[];
  createdAt: number;
  updatedAt: number;
  finishedAt: number | null;
}

/**
 * 门禁问题（只带「码 + 结构化参数」，UI 文案在前端 i18n），对应后端 `gate/spec.rs` 的 `Problem`。
 *
 * @author chiangyang
 */
export interface Problem {
  code: string;
  params: Record<string, unknown>;
  file: string | null;
  line: number | null;
}

/**
 * 门禁评估结果，对应 02-design §9.2.1 `GateResultDto`；后端由 `cmd/runs.rs` 的 `gate_value` 构造，`gate://result` 亦推送同形载荷。
 *
 * @author chiangyang
 */
export interface GateResultDto {
  id: number;
  runId: string;
  stageId: string;
  attempt: number;
  gateKind: "gate1" | "gate2" | "gate3" | "gate_final" | "custom";
  passed: boolean;
  problems: Problem[];
  skipped: SkipInfo | null;
  createdAt: number;
  durationMs: number | null;
}

/**
 * 命令执行记录，对应 02-design §9.2.1 `CommandRunDto`；后端由 `cmd/runs.rs` 的 `command_value` 构造。
 *
 * @author chiangyang
 */
export interface CommandRunDto {
  id: number;
  runId: string;
  stageId: string;
  command: string;
  cwd: string;
  startedAt: number;
  finishedAt: number | null;
  exitCode: number | null;
  durationMs: number | null;
  skipped: SkipInfo | null;
  outputPath: string;
}

/**
 * 阶段输入清单中的一个文件（含哈希，用于追溯），对应 02-design §9.2.1 `InputFileDto`。
 *
 * @author chiangyang
 */
export interface InputFileDto {
  origin: "project" | "skill" | "run";
  path: string;
  sha256: string;
  bytes: number;
  /** 允许缺失的输入（未生成时不算错误）。 */
  optionalMissing: boolean;
}

/**
 * 阶段的一次尝试记录，对应 02-design §9.2.1 `AttemptInfo`。
 *
 * @author chiangyang
 */
export interface AttemptInfo {
  attempt: number;
  startedAt: number | null;
  finishedAt: number | null;
  cliSessionId: string | null;
  inputs: InputFileDto[];
  endStatus: string | null;
  /** 原会话失效后是否重建了会话。 */
  sessionRecreated: boolean;
}

/**
 * 阶段追溯信息（全部尝试），对应 02-design §9.2.1 `TraceStage`。
 *
 * @author chiangyang
 */
export interface TraceStage {
  stageId: string;
  name: string;
  attempts: AttemptInfo[];
}

/**
 * 运行事件行（落库的状态变迁记录），对应 02-design §9.2.1 `RunEventDto`；后端由 `get_run` 的 `events` 字段下发。
 *
 * @author chiangyang
 */
export interface RunEventDto {
  id: number;
  ts: number;
  kind: string;
  payload: Record<string, unknown>;
}

/**
 * 运行追溯信息，对应 02-design §9.2.1 `TraceInfo`（流水线快照、skill 版本、agent 配置、各阶段尝试、门禁 / 命令 / 事件）。
 *
 * @author chiangyang
 */
export interface TraceInfo {
  pipeline: { id: string; version: string; snapshotSha256: string };
  skill: { source: string; commit: string | null; date: string | null };
  agent: {
    id: AgentId;
    model: string | null;
    permission: PermissionMode;
    effectivePermission: PermissionMode | null;
    sandbox: SandboxCapability | null;
  };
  stages: TraceStage[];
  gateResults: GateResultDto[];
  commands: CommandRunDto[];
  events: RunEventDto[];
}

/**
 * `get_run` 的返回，对应 02-design §9.2.1 `RunDetailDto`（run、stages 全部尝试、trace）。
 *
 * @author chiangyang
 */
export interface RunDetailDto {
  run: RunDto;
  stages: StageDto[];
  trace: TraceInfo;
}

/**
 * 检查点摘要区块（title 来自流水线定义，是数据而非 UI 文案）；对应 `checkpoint://pending` 载荷的 summaries 项，
 * 后端由 `pipeline/actor.rs` 的 `build_checkpoint_payload` 构造。
 *
 * @author chiangyang
 */
export interface SummaryBlock {
  title: string;
  markdown: string;
  /** 对应来源文件 / 章节未找到。 */
  missing: boolean;
}

/**
 * 检查点可执行动作（确认 / 要求修改 / 接受 BLOCKED），对应 02-design §9.2.1 `CheckpointAction`。
 *
 * @author chiangyang
 */
export interface CheckpointAction {
  id: string;
  label: string;
  kind: "confirm" | "reject" | "accept_blocked";
  /** 需要用户填写修改意见（reject 类动作为 true）。 */
  requiresText: boolean;
  enabled: boolean;
}

/**
 * 测试报告中的 BLOCKED 用例行，供检查点面板「接受该范围未验证」使用；对应 02-design §9.2.1 `BlockedCase`。
 *
 * @author chiangyang
 */
export interface BlockedCase {
  tcId: string;
  affectedReqs: string;
  reason: string;
  unblockCondition: string;
  /** 已在文档中给出处置时为处置文本，否则为 null。 */
  disposition: string | null;
}

/**
 * 检查点等待载荷（`checkpoint://pending`），对应 02-design §9.2.1 `CheckpointPayload`；后端由 `pipeline/actor.rs` 的 `build_checkpoint_payload` 构造。
 *
 * @author chiangyang
 */
export interface CheckpointPayload {
  runId: string;
  stageId: string;
  documentPath: string;
  summaries: SummaryBlock[];
  actions: CheckpointAction[];
  blocked: BlockedCase[];
  rounds: number | null;
  maxRounds: number | null;
}

/**
 * 熔断面板的单轮趋势行，对应 02-design §9.2.1 `TrendRow`（由修复轮次报告解析而来）。
 *
 * @author chiangyang
 */
export interface TrendRow {
  round: number;
  executed: number;
  passed: number;
  failed: number;
  blocked: number;
  newDefects: number;
  closed: number;
}

/**
 * 测试报告中的单条用例结果行，对应 02-design §9.2.1 `CaseRow`（后端 `gate/report.rs` 有同名内部结构）。
 *
 * @author chiangyang
 */
export interface CaseRow {
  tcId: string;
  source: string;
  result: "pass" | "fail" | "blocked" | "unrecognized";
  detail: string;
}

/**
 * 缺陷记录（来自上一份测试报告的缺陷表），对应 02-design §9.2.1 `Defect`。
 *
 * @author chiangyang
 */
export interface Defect {
  id: string;
  sourceTc: string;
  repro: string;
  expected: string;
  actual: string;
  rootCause: string;
  severity: string;
  status: string;
}

/**
 * 熔断面板载荷：各轮趋势、未通过用例、根因分析，对应 02-design §9.2.1 `BreakerPayload`。
 *
 * @author chiangyang
 */
export interface BreakerPayload {
  runId: string;
  rounds: number;
  maxRounds: number;
  trend: TrendRow[];
  failedCases: CaseRow[];
  defects: Defect[];
  lastGuidance: string | null;
}

/**
 * 文件树条目，对应后端 `cmd/workspace.rs` 的 `FileEntryDto`（`list_tree` 返回）。
 *
 * @author chiangyang
 */
export interface FileEntryDto {
  path: string;
  isDir: boolean;
  size: number | null;
  mtimeMs: number | null;
}

/**
 * 文件读取结果，对应后端 `cmd/workspace.rs` 的 `FileContentDto`（`read_file` 返回）。
 *
 * @author chiangyang
 */
export interface FileContentDto {
  path: string;
  content: string;
  eol: "lf" | "crlf" | "mixed";
  /** 修改时间（ms）；`write_file` 原样回传作 `expectedMtime` 以检测磁盘冲突。 */
  mtimeMs: number;
  language: string;
  readOnly: boolean;
}

/**
 * 单个 Git 改动，对应后端 `gitx/mod.rs` 的 `GitChange`（原名 FileChange，与 `AgentEvent::FileChange` 撞名而改名）。
 *
 * @author chiangyang
 */
export interface GitChange {
  path: string;
  status: "added" | "modified" | "deleted" | "untracked" | "renamed";
  staged: boolean;
  /** 仅 renamed 时有值。 */
  oldPath: string | null;
}

/**
 * Git 状态，对应后端 `gitx/mod.rs` 的 `GitStatus`（`git_status` 返回）。
 *
 * @author chiangyang
 */
export interface GitStatusDto {
  isRepo: boolean;
  branch: string | null;
  changes: GitChange[];
  conflicted: string[];
}

/**
 * worktree 分支，对应后端 `cmd/git.rs` 的 `BranchDto`（`git_branches` 返回的 workbench 列表项）。
 *
 * @author chiangyang
 */
export interface BranchDto {
  name: string;
  runId: string | null;
  runStatus: RunStatus | null;
  worktreePath: string | null;
  aheadCount: number;
}

/**
 * fast-forward 合并结果，对应后端 `gitx/mod.rs` 的 `GitMergeResult`（`git_merge_ff` 返回）。
 *
 * @author chiangyang
 */
export interface GitMergeResult {
  result: "merged" | "conflict";
  shortHash: string | null;
  conflictedFiles: string[];
}

/**
 * 应用设置，对应后端 `cmd/settings.rs` 的 `SettingsDto`（`get_settings` / `update_settings` 返回）。
 * 注意：后端未加 `rename_all`，顶层 `skill_source` / `mirror_order` 保持 snake_case。
 *
 * @author chiangyang
 */
export interface SettingsDto {
  agents: Record<AgentId, AgentSettings>;
  skill_source:
    | { kind: "remote"; url: string; branch: string }
    | { kind: "local"; dir: string }
    | null;
  /** 镜像拉取顺序（Gitee → GitHub 等）。 */
  mirror_order: { url: string; branch: string }[];
  appearance: {
    theme: "system" | "light" | "dark";
    themePreset: "default" | "sepia" | "green" | "glass" | "liquid";
    editorFontSize: number;
  };
  general: { maxParallel: number; autoCheckUpdate: boolean };
  language: "zh-CN" | "en-US";
}

/**
 * 统一错误结构，对应后端 `error.rs` 的 `AppError`（code 为 SCREAMING_SNAKE_CASE 错误码，details 可选）。
 *
 * @author chiangyang
 */
export interface AppError {
  code: string;
  message: string;
  details?: Record<string, unknown>;
}
