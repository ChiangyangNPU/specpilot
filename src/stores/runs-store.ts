import { create } from "zustand";
import { call } from "../lib/ipc";
import type { AgentEvent } from "../lib/types";

export interface RunStage {
  stageId: string;
  name: string;
  kind: string;
  entry: string;
  uiGroup: string;
  status: string;
  attempt: number;
  endStatus: string | null;
  taskId: string | null;
}

export interface Waiting {
  type: string;
  stage_id?: string;
  questions?: string[];
  round?: number;
  max?: number;
  kind?: string;
}

export interface RunInfo {
  id: string;
  status: string;
  statusText?: string;
  currentStageId: string | null;
  rounds: Record<string, number>;
  tripped: boolean;
  waiting: Waiting | null;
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

export interface CheckpointSummary {
  title: string;
  markdown: string;
  missing: boolean;
}

export interface CheckpointAction {
  id: string;
  label: string;
  kind: string;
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
  runId?: string;
  stageId: string;
  documentPath: string;
  summaries: CheckpointSummary[];
  actions: CheckpointAction[];
  blocked: BlockedCase[];
  maxRounds?: number | null;
}

export interface ClarifyPayload {
  runId?: string;
  stageId: string;
  questions: string[];
  round: number;
  max: number;
}

interface RunsState {
  runs: RunInfo[];
  currentRunId: string | null;
  currentRun: RunInfo | null;
  gateResults: GateResult[];
  commands: CommandRun[];
  liveEvents: { sessionKey: string; seq: number; event: AgentEvent }[];
  clarify: ClarifyPayload | null;
  checkpoint: CheckpointPayload | null;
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

  async loadRuns(projectId) {
    try {
      const runs = await call<RunInfo[]>("list_runs", { projectId });
      set({ runs });
    } catch (e) {
      set({ error: String((e as { message?: string })?.message ?? e) });
    }
  },

  async startRun({
    projectId,
    requirement,
    agentId,
    pipelineId = "specpilot",
    model = null,
    permission = "workspace_auto",
    useWorktree = false,
  }) {
    try {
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
          confirmSandboxUnavailable: true,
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

  async selectRun(runId) {
    set({ currentRunId: runId, liveEvents: [], clarify: null, checkpoint: null });
    await get().refreshDetail(runId);
  },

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

  async cancelRun(runId) {
    try {
      await call("cancel_run", { runId });
    } catch (e) {
      set({ error: String((e as { message?: string })?.message ?? e) });
    }
  },

  async answerClarification(runId, text) {
    try {
      await call("answer_clarification", { runId, text });
      set({ clarify: null });
    } catch (e) {
      set({ error: String((e as { message?: string })?.message ?? e) });
    }
  },

  async resolveCheckpoint(runId, actionId, text) {
    try {
      await call("resolve_checkpoint", { runId, actionId, text });
      set({ checkpoint: null });
    } catch (e) {
      set({ error: String((e as { message?: string })?.message ?? e) });
    }
  },

  async resetBreaker(runId, guidance) {
    try {
      await call("reset_breaker", { runId, guidance });
    } catch (e) {
      set({ error: String((e as { message?: string })?.message ?? e) });
    }
  },

  async resumeRun(runId) {
    try {
      await call("resume_run", { runId });
      await get().refreshDetail(runId);
    } catch (e) {
      set({ error: String((e as { message?: string })?.message ?? e) });
    }
  },

  async resolveAttention(runId, action, text) {
    try {
      await call("resolve_attention", { runId, action, text: text ?? null });
    } catch (e) {
      set({ error: String((e as { message?: string })?.message ?? e) });
    }
  },

  applyRunUpdated(run) {
    set((s) => {
      const exists = s.runs.some((r) => r.id === run.id);
      return {
        runs: exists ? s.runs.map((r) => (r.id === run.id ? { ...r, ...run } : r)) : [run, ...s.runs],
        currentRun: s.currentRunId === run.id ? run : s.currentRun,
        clarify:
          s.currentRunId === run.id && run.waiting?.type !== "clarification" ? null : s.clarify,
      };
    });
  },

  applyAgentEvent(payload) {
    const { sessionKey, seq, event } = payload;
    if (!sessionKey.startsWith("run:")) return;
    const runId = sessionKey.split(":")[1];
    if (runId !== get().currentRunId) return;
    set((s) => ({ liveEvents: [...s.liveEvents, { sessionKey, seq, event }].slice(-400) }));
  },

  applyCheckpoint(payload) {
    const runId = payload.runId;
    if (!runId || runId === get().currentRunId) {
      set({ checkpoint: payload });
    }
  },

  applyClarify(payload) {
    const runId = payload.runId;
    if (!runId || runId === get().currentRunId) {
      set({ clarify: payload });
    }
  },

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
