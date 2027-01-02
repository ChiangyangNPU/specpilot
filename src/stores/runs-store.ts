/**
 * 流水线运行 store（zustand）：运行列表、当前运行详情（门禁 / 命令 / 事件）、实况事件流
 * 以及检查点 / 澄清等待载荷。状态主要由后端事件（run://updated、agent://event、
 * checkpoint://pending、clarify://pending）驱动。
 *
 * @author chiangyang
 */
import { create } from "zustand";
import { call } from "../lib/ipc";
import type { AgentEvent } from "../lib/types";

/**
 * 运行中的单个阶段（对应 `run://updated` 载荷的 stages 项，后端 `run_payload` 构造）。
 *
 * @author chiangyang
 */
export interface RunStage {
  stageId: string;
  name: string;
  kind: string;
  entry: string;
  /** UI 分组键，阶段条按它聚合显示。 */
  uiGroup: string;
  status: string;
  attempt: number;
  endStatus: string | null;
  taskId: string | null;
}

/**
 * 运行当前的等待原因（对应后端 `pipeline/engine.rs` 的 `Waiting` 枚举，snake_case 的 `type` 判别）。
 *
 * @author chiangyang
 */
export interface Waiting {
  type: string;
  stage_id?: string;
  questions?: string[];
  round?: number;
  max?: number;
  kind?: string;
}

/**
 * 运行记录（视图模型，对应 `run://updated` 的 `run` 字段，后端 `run_payload` 加行字段构造）。
 *
 * @author chiangyang
 */
export interface RunInfo {
  id: string;
  status: string;
  /** 后端给出的 snake_case 状态文本。 */
  statusText?: string;
  currentStageId: string | null;
  /** 各阶段已用轮次。 */
  rounds: Record<string, number>;
  tripped: boolean;
  waiting: Waiting | null;
  /** 澄清耗尽后按默认假设继续的标记。 */
  requireAssumptions: boolean;
  lastGuidance: string | null;
  pipelineId: string;
  pipelineVersion: string;
  maxFixRounds: number;
  stages: RunStage[];
  requirement?: string;
  title?: string;
  agentId?: string;
  createdAt?: number;
  updatedAt?: number;
}

/**
 * 门禁评估结果（对应 `gate://result` 载荷与 `get_run` 的 gateResults 项）。
 *
 * @author chiangyang
 */
export interface GateResult {
  id?: number;
  runId?: string;
  stageId: string;
  attempt: number;
  gateKind: string;
  passed: boolean;
  problems: { code: string; params?: Record<string, unknown>; file?: string }[];
  createdAt?: number;
  durationMs?: number | null;
}

/**
 * 命令执行记录（对应 `get_run` 的 commands 项，后端 `command_value` 构造）。
 *
 * @author chiangyang
 */
export interface CommandRun {
  id?: number;
  stageId: string;
  command: string;
  cwd?: string;
  exitCode: number | null;
  durationMs?: number | null;
  skipped?: string | null;
  output?: string;
}

/**
 * 检查点摘要区块（对应 `CheckpointPayload.summaries` 项）。
 *
 * @author chiangyang
 */
export interface CheckpointSummary {
  title: string;
  markdown: string;
  missing: boolean;
}

/**
 * 检查点可执行动作。
 *
 * @author chiangyang
 */
export interface CheckpointAction {
  id: string;
  label: string;
  kind: string;
  requiresText: boolean;
  enabled: boolean;
}

/**
 * 测试报告中的 BLOCKED 用例行。
 *
 * @author chiangyang
 */
export interface BlockedCase {
  tcId: string;
  affectedReqs: string;
  reason: string;
  unblockCondition: string;
  disposition: string | null;
}

/**
 * `checkpoint://pending` 事件载荷。
 *
 * @author chiangyang
 */
export interface CheckpointPayload {
  runId?: string;
  stageId: string;
  documentPath: string;
  summaries: CheckpointSummary[];
  actions: CheckpointAction[];
  blocked: BlockedCase[];
  maxRounds?: number | null;
}

/**
 * `clarify://pending` 事件载荷。
 *
 * @author chiangyang
 */
export interface ClarifyPayload {
  runId?: string;
  stageId: string;
  questions: string[];
  round: number;
  max: number;
}

/**
 * 运行 store 状态。
 *
 * @author chiangyang
 */
interface RunsState {
  runs: RunInfo[];
  currentRunId: string | null;
  currentRun: RunInfo | null;
  gateResults: GateResult[];
  commands: CommandRun[];
  /** 当前运行的实况事件环（仅保留最近 400 条）。 */
  liveEvents: { sessionKey: string; seq: number; event: AgentEvent }[];
  clarify: ClarifyPayload | null;
  checkpoint: CheckpointPayload | null;
  /** 落库的运行事件（状态变迁记录）。 */
  events: { id: number; ts: number; kind: string; payload: Record<string, unknown> }[];
  error: string | null;

  loadRuns: (projectId: number) => Promise<void>;
  startRun: (opts: {
    projectId: number;
    requirement: string;
    agentId: string;
    pipelineId?: string;
    model?: string | null;
    permission?: string;
    useWorktree?: boolean;
    confirmSandboxUnavailable?: boolean;
  }) => Promise<void>;
  selectRun: (runId: string) => Promise<void>;
  cancelRun: (runId: string) => Promise<void>;
  answerClarification: (runId: string, text: string) => Promise<void>;
  resolveCheckpoint: (runId: string, actionId: string, text: string) => Promise<void>;
  resetBreaker: (runId: string, guidance: string) => Promise<void>;
  resolveAttention: (runId: string, action: string, text?: string) => Promise<void>;
  resumeRun: (runId: string) => Promise<void>;
  applyRunUpdated: (run: RunInfo) => void;
  applyAgentEvent: (payload: { sessionKey: string; seq: number; event: AgentEvent }) => void;
  applyCheckpoint: (payload: CheckpointPayload) => void;
  applyClarify: (payload: ClarifyPayload) => void;
  refreshDetail: (runId: string) => Promise<void>;
  reset: () => void;
}

/**
 * 运行 store 创建函数。
 *
 * @author chiangyang
 */
export const useRunsStore = create<RunsState>((set, get) => ({
  runs: [],
  currentRunId: null,
  currentRun: null,
  gateResults: [],
  commands: [],
  liveEvents: [],
  clarify: null,
  checkpoint: null,
  events: [],
  error: null,

  /**
   * 加载项目的运行列表。
   *
   * @param projectId 项目 id
   *
   * @author chiangyang
   */
  async loadRuns(projectId) {
    try {
      const runs = await call<RunInfo[]>("list_runs", { projectId });
      set({ runs });
    } catch (e) {
      set({ error: String((e as { message?: string })?.message ?? e) });
    }
  },

  /**
   * 启动一次运行并选为当前运行，随后拉取详情。
   *
   * @param opts 启动参数（默认 specpilot 流水线、workspace_auto 权限、不使用 worktree）
   *
   * @author chiangyang
   */
  async startRun({
    projectId,
    requirement,
    agentId,
    pipelineId = "specpilot",
    model = null,
    permission = "workspace_auto",
    useWorktree = false,
    confirmSandboxUnavailable = false,
  }) {
    try {
      // title 为 null 时后端取需求前 24 字作标题；无沙箱平台须由调用方确认后传 confirmSandboxUnavailable=true
      const res = await call<{ runId: string }>("start_run", {
        req: {
          projectId,
          requirement,
          pipelineId,
          agentId,
          model,
          permission,
          useWorktree,
          title: null,
          confirmSandboxUnavailable,
        },
      });
      set({
        error: null,
        currentRunId: res.runId,
        gateResults: [],
        commands: [],
        liveEvents: [],
        clarify: null,
        checkpoint: null,
      });
      await get().refreshDetail(res.runId);
    } catch (e) {
      set({ error: String((e as { message?: string })?.message ?? e) });
    }
  },

  /**
   * 切换当前运行（清空实况事件与等待载荷）并拉取详情。
   *
   * @param runId 运行 id
   *
   * @author chiangyang
   */
  async selectRun(runId) {
    set({ currentRunId: runId, liveEvents: [], clarify: null, checkpoint: null });
    await get().refreshDetail(runId);
  },

  /**
   * 拉取运行详情（run、门禁结果、命令记录、事件），并同步到列表中的对应项。
   *
   * @param runId 运行 id
   *
   * @author chiangyang
   */
  async refreshDetail(runId) {
    try {
      const detail = await call<{
        run: RunInfo;
        gateResults: GateResult[];
        commands: CommandRun[];
        events?: { id: number; ts: number; kind: string; payload: Record<string, unknown> }[];
      }>("get_run", { runId });
      set((s) => ({
        currentRun: detail.run,
        runs: s.runs.map((r) => (r.id === runId ? detail.run : r)),
        gateResults: detail.gateResults,
        commands: detail.commands,
        events: detail.events ?? [],
      }));
    } catch (e) {
      set({ error: String((e as { message?: string })?.message ?? e) });
    }
  },

  /**
   * 取消运行。
   *
   * @param runId 运行 id
   *
   * @author chiangyang
   */
  async cancelRun(runId) {
    try {
      await call("cancel_run", { runId });
    } catch (e) {
      set({ error: String((e as { message?: string })?.message ?? e) });
    }
  },

  /**
   * 回答澄清问题；成功后关闭澄清卡片。
   *
   * @param runId 运行 id
   * @param text 回答文本
   *
   * @author chiangyang
   */
  async answerClarification(runId, text) {
    try {
      await call("answer_clarification", { runId, text });
      set({ clarify: null });
    } catch (e) {
      set({ error: String((e as { message?: string })?.message ?? e) });
    }
  },

  /**
   * 处理检查点：确认 / 要求修改 / 接受 BLOCKED；成功后关闭检查点面板。
   *
   * @param runId 运行 id
   * @param actionId 动作 id
   * @param text 修改意见（reject 类动作必填）
   *
   * @author chiangyang
   */
  async resolveCheckpoint(runId, actionId, text) {
    try {
      await call("resolve_checkpoint", { runId, actionId, text });
      set({ checkpoint: null });
    } catch (e) {
      set({ error: String((e as { message?: string })?.message ?? e) });
    }
  },

  /**
   * 熔断后清零轮次并给出新指引继续运行。
   *
   * @param runId 运行 id
   * @param guidance 新指引
   *
   * @author chiangyang
   */
  async resetBreaker(runId, guidance) {
    try {
      await call("reset_breaker", { runId, guidance });
    } catch (e) {
      set({ error: String((e as { message?: string })?.message ?? e) });
    }
  },

  /**
   * 从断点续跑已中断的运行并刷新详情。
   *
   * @param runId 运行 id
   *
   * @author chiangyang
   */
  async resumeRun(runId) {
    try {
      await call("resume_run", { runId });
      await get().refreshDetail(runId);
    } catch (e) {
      set({ error: String((e as { message?: string })?.message ?? e) });
    }
  },

  /**
   * 处理待人工介入：按动作重试 / 跳过 / 转澄清 / 视为完成。
   *
   * @param runId 运行 id
   * @param action 动作（对应 `AttentionAction`）
   * @param text 附加文本（转澄清时的回答），缺省传 null
   *
   * @author chiangyang
   */
  async resolveAttention(runId, action, text) {
    try {
      await call("resolve_attention", { runId, action, text: text ?? null });
    } catch (e) {
      set({ error: String((e as { message?: string })?.message ?? e) });
    }
  },

  /**
   * 应用 `run://updated`：合并运行信息到列表，并在当前运行不再等待澄清时清掉澄清卡片。
   *
   * @param run 最新运行信息
   *
   * @author chiangyang
   */
  applyRunUpdated(run) {
    set((s) => {
      const exists = s.runs.some((r) => r.id === run.id);
      return {
        runs: exists ? s.runs.map((r) => (r.id === run.id ? { ...r, ...run } : r)) : [run, ...s.runs],
        currentRun: s.currentRunId === run.id ? run : s.currentRun,
        // 仅当前运行且已不再等待澄清时清卡片，否则保留正在展示的澄清
        clarify:
          s.currentRunId === run.id && run.waiting?.type !== "clarification" ? null : s.clarify,
      };
    });
  },

  /**
   * 应用 `agent://event`：仅当前运行的实况事件入列（最多保留 400 条）。
   *
   * @param payload 事件载荷，sessionKey 形如 `run:<runId>`
   *
   * @author chiangyang
   */
  applyAgentEvent(payload) {
    const { sessionKey, seq, event } = payload;
    // 只处理流水线事件键（run:<runId>）；对话消息键（chat:<messageId>）由 chat-store 处理
    if (!sessionKey.startsWith("run:")) return;
    const runId = sessionKey.split(":")[1];
    // 非当前运行的事件直接丢弃，避免切换运行后实况流串台
    if (runId !== get().currentRunId) return;
    // 环形截断：只保留最近 400 条，防止长运行下内存无限增长
    set((s) => ({ liveEvents: [...s.liveEvents, { sessionKey, seq, event }].slice(-400) }));
  },

  /**
   * 应用 `checkpoint://pending`：仅当前运行（或未带 runId 的载荷）显示检查点面板。
   *
   * @param payload 检查点载荷
   *
   * @author chiangyang
   */
  applyCheckpoint(payload) {
    const runId = payload.runId;
    if (!runId || runId === get().currentRunId) {
      set({ checkpoint: payload });
    }
  },

  /**
   * 应用 `clarify://pending`：仅当前运行（或未带 runId 的载荷）显示澄清卡片。
   *
   * @param payload 澄清载荷
   *
   * @author chiangyang
   */
  applyClarify(payload) {
    const runId = payload.runId;
    if (!runId || runId === get().currentRunId) {
      set({ clarify: payload });
    }
  },

  /**
   * 清空全部运行状态（切换项目时调用）。
   *
   * @author chiangyang
   */
  reset() {
    set({
      runs: [],
      currentRunId: null,
      currentRun: null,
      gateResults: [],
      commands: [],
      liveEvents: [],
      clarify: null,
      checkpoint: null,
      events: [],
      error: null,
    });
  },
}));
