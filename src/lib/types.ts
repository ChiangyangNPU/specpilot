// DTO 定义：与 02-design.md §9.2.1 及 src-tauri 的 serde 结构一一对应。

/** 与后端 src-tauri/src/events.rs / 02-design §9.3 同步的事件名常量。 */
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

export type AgentId = "claude" | "codex" | "deepseek";
export type PermissionMode = "workspace_auto" | "full_auto";
export type LoginState = "yes" | "no" | "unknown";
export type SandboxCapability = "available" | "unavailable";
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
export type StageStatus =
  | "pending"
  | "executing"
  | "waiting_input"
  | "passed"
  | "failed"
  | "skipped";
export type StageKindName = "agent" | "command" | "gate" | "checkpoint" | "review";
export type StageEntry = "normal" | "on_fail";
export type SkipCode =
  | "CONDITION_NOT_MET"
  | "COMMAND_NOT_CONFIGURED"
  | "OUTPUTS_NOT_COMMITTED"
  | "USER_SKIPPED_GATE";
export type AttentionKind =
  | "on_fail_exhausted"
  | "no_status_block"
  | "task_validation_exhausted"
  | "review_not_resolved"
  | "internal_error";
export type AttentionAction =
  | "retry_stage"
  | "skip_gate"
  | "treat_as_clarification"
  | "treat_as_done";
export type SkillState = "not_ready" | "pulling" | "switching" | "ready" | "failed";

export interface ProjectCommands {
  build: string | null;
  lint: string | null;
  test: string | null;
}

export interface ProjectDto {
  id: number;
  path: string;
  name: string;
  exists: boolean;
  lastOpenedAt: number | null;
  isGitRepo: boolean | null;
  commands: ProjectCommands | null;
}

export interface AgentSettings {
  model: string | null;
  permission: PermissionMode;
  path: string | null;
}

export interface AgentStatus {
  id: AgentId;
  installed: boolean;
  path: string | null;
  version: string | null;
  login: LoginState;
  sandbox: SandboxCapability | null;
  settings: AgentSettings;
  checkedAt: number | null;
}

export interface ChatSessionDto {
  id: string;
  projectId: number;
  agentId: AgentId;
  cliSessionId: string | null;
  title: string;
  model: string | null;
  permission: PermissionMode;
  createdAt: number;
  messageCount: number;
}

export interface ToolCallStartEvent {
  type: "tool_call_start";
  call_id: string;
  tool: "read_file" | "write_file" | "command" | "other";
  target: string;
  detail: string | null;
}
export interface ToolCallEndEvent {
  type: "tool_call_end";
  call_id: string;
  ok: boolean;
  exit_code: number | null;
  output: string | null;
}
export interface TextDeltaEvent {
  type: "text_delta";
  text: string;
  kind: "text" | "reasoning";
}
export interface FileChangeEvent {
  type: "file_change";
  call_id: string | null;
  path: string;
  op: "add" | "update" | "delete";
  diff: string | null;
}
export interface CompletedEvent {
  type: "completed";
  session_id: string | null;
  final_text: string | null;
  turns: number | null;
  cost_usd: number | null;
}
export interface ErrorEvent {
  type: "error";
  code: string;
  message: string;
  fatal: boolean;
}
export interface StoppedEvent {
  type: "stopped";
  reason: string;
}
export interface UnknownEvent {
  type: "unknown";
  raw: string;
}
export interface SessionStartedEvent {
  type: "session_started";
  session_id: string;
  model: string | null;
}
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

export interface ChatMessageDto {
  id: number;
  sessionId: string;
  role: "user" | "assistant" | "error";
  content: string;
  status: "pending" | "streaming" | "done" | "stopped" | "error";
  errorCode: string | null;
  processRunId: string | null;
  createdAt: number;
  events: AgentEvent[];
}

export interface MirrorError {
  url: string;
  branch: string;
  code: string;
  params: Record<string, unknown>;
}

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

export interface ValidationError {
  code: string;
  line: number | null;
  col: number | null;
  fieldPath: string | null;
  params: Record<string, unknown>;
}

export interface PipelineSummary {
  id: string;
  name: string;
  version: string;
  enabled: boolean;
  builtin: boolean;
  valid: boolean;
  errors: ValidationError[];
}

export interface StartRunRequest {
  projectId: number;
  requirement: string;
  pipelineId: string;
  agentId: AgentId;
  model: string | null;
  permission: PermissionMode;
  useWorktree: boolean;
  title: string | null;
  confirmSandboxUnavailable: boolean;
}

export interface SkipInfo {
  code: SkipCode;
  params: Record<string, unknown>;
}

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

export interface StageGroupDto {
  id: string;
  kind: "work" | "checkpoint";
  stages: StageDto[];
}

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
  effectivePermission: PermissionMode | null;
  sandbox: SandboxCapability | null;
  skillCommit: string | null;
  skillSource: "remote" | "local" | null;
  currentStageId: string | null;
  waitingFor: "clarification" | null;
  rounds: number;
  maxRounds: number;
  tripped: boolean;
  worktreePath: string | null;
  worktreeBranch: string | null;
  frozenOutputs: string[];
  attention: Attention | null;
  groups: StageGroupDto[];
  createdAt: number;
  updatedAt: number;
  finishedAt: number | null;
}

export interface Problem {
  code: string;
  params: Record<string, unknown>;
  file: string | null;
  line: number | null;
}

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

export interface InputFileDto {
  origin: "project" | "skill" | "run";
  path: string;
  sha256: string;
  bytes: number;
  optionalMissing: boolean;
}

export interface AttemptInfo {
  attempt: number;
  startedAt: number | null;
  finishedAt: number | null;
  cliSessionId: string | null;
  inputs: InputFileDto[];
  endStatus: string | null;
  sessionRecreated: boolean;
}

export interface TraceStage {
  stageId: string;
  name: string;
  attempts: AttemptInfo[];
}

export interface RunEventDto {
  id: number;
  ts: number;
  kind: string;
  payload: Record<string, unknown>;
}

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

export interface RunDetailDto {
  run: RunDto;
  stages: StageDto[];
  trace: TraceInfo;
}

export interface SummaryBlock {
  title: string;
  markdown: string;
  missing: boolean;
}

export interface CheckpointAction {
  id: string;
  label: string;
  kind: "confirm" | "reject" | "accept_blocked";
  requiresText: boolean;
  enabled: boolean;
}

export interface BlockedCase {
  tcId: string;
  affectedReqs: string;
  reason: string;
  unblockCondition: string;
  disposition: string | null;
}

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

export interface TrendRow {
  round: number;
  executed: number;
  passed: number;
  failed: number;
  blocked: number;
  newDefects: number;
  closed: number;
}

export interface CaseRow {
  tcId: string;
  source: string;
  result: "pass" | "fail" | "blocked" | "unrecognized";
  detail: string;
}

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

export interface BreakerPayload {
  runId: string;
  rounds: number;
  maxRounds: number;
  trend: TrendRow[];
  failedCases: CaseRow[];
  defects: Defect[];
  lastGuidance: string | null;
}

export interface FileEntryDto {
  path: string;
  isDir: boolean;
  size: number | null;
  mtimeMs: number | null;
}

export interface FileContentDto {
  path: string;
  content: string;
  eol: "lf" | "crlf" | "mixed";
  mtimeMs: number;
  language: string;
  readOnly: boolean;
}

export interface GitChange {
  path: string;
  status: "added" | "modified" | "deleted" | "untracked" | "renamed";
  staged: boolean;
  oldPath: string | null;
}

export interface GitStatusDto {
  isRepo: boolean;
  branch: string | null;
  changes: GitChange[];
  conflicted: string[];
}

export interface BranchDto {
  name: string;
  runId: string | null;
  runStatus: RunStatus | null;
  worktreePath: string | null;
  aheadCount: number;
}

export interface GitMergeResult {
  result: "merged" | "conflict";
  shortHash: string | null;
  conflictedFiles: string[];
}

export interface SettingsDto {
  agents: Record<AgentId, AgentSettings>;
  skill_source:
    | { kind: "remote"; url: string; branch: string }
    | { kind: "local"; dir: string }
    | null;
  mirror_order: { url: string; branch: string }[];
  appearance: {
    theme: "system" | "light" | "dark";
    themePreset: "default" | "sepia" | "green" | "glass" | "liquid";
    editorFontSize: number;
  };
  general: { maxParallel: number; autoCheckUpdate: boolean };
  language: "zh-CN" | "en-US";
}

export interface AppError {
  code: string;
  message: string;
  details?: Record<string, unknown>;
}
