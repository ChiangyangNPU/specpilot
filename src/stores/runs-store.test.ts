import { beforeEach, describe, expect, it } from "vitest";
import { useRunsStore, type CheckpointPayload, type RunInfo, type RunStage } from "./runs-store";

function makeStage(over: Partial<RunStage> = {}): RunStage {
  return {
    stageId: "requirements",
    name: "Requirements",
    kind: "agent",
    entry: "normal",
    uiGroup: "requirements",
    status: "pending",
    attempt: 0,
    endStatus: null,
    taskId: null,
    ...over,
  };
}

function makeRun(over: Partial<RunInfo> = {}): RunInfo {
  return {
    id: "r-1",
    status: "running",
    currentStageId: "requirements",
    rounds: {},
    tripped: false,
    waiting: null,
    requireAssumptions: false,
    lastGuidance: null,
    pipelineId: "specpilot",
    pipelineVersion: "1.0.0",
    maxFixRounds: 2,
    stages: [makeStage()],
    ...over,
  };
}

function makeCheckpoint(over: Partial<CheckpointPayload> = {}): CheckpointPayload {
  return {
    runId: "r-1",
    stageId: "cp1",
    documentPath: "docs/01-srs.md",
    summaries: [],
    actions: [],
    blocked: [],
    ...over,
  };
}

beforeEach(() => {
  useRunsStore.getState().reset();
});

describe("runs-store state transitions", () => {
  it("upserts run on applyRunUpdated and updates current run", () => {
    const s = useRunsStore.getState();
    s.applyRunUpdated(makeRun());
    expect(useRunsStore.getState().runs).toHaveLength(1);

    useRunsStore.setState({ currentRunId: "r-1", currentRun: makeRun() });
    useRunsStore.getState().applyRunUpdated(makeRun({ status: "delivered" }));
    expect(useRunsStore.getState().runs[0].status).toBe("delivered");
    expect(useRunsStore.getState().currentRun?.status).toBe("delivered");
    expect(useRunsStore.getState().runs).toHaveLength(1);
  });

  it("collects agent events only for the current run and caps the buffer", () => {
    useRunsStore.setState({ currentRunId: "r-1" });
    const s = useRunsStore.getState();
    s.applyAgentEvent({
      sessionKey: "run:r-1:code",
      seq: 1,
      event: { type: "text_delta", text: "hi", kind: "text" },
    });
    s.applyAgentEvent({
      sessionKey: "run:r-2:code",
      seq: 1,
      event: { type: "text_delta", text: "other", kind: "text" },
    });
    expect(useRunsStore.getState().liveEvents).toHaveLength(1);
    expect(useRunsStore.getState().liveEvents[0].event.type).toBe("text_delta");

    for (let i = 0; i < 450; i++) {
      useRunsStore.getState().applyAgentEvent({
        sessionKey: "run:r-1:code",
        seq: i + 2,
        event: { type: "text_delta", text: "x", kind: "text" },
      });
    }
    expect(useRunsStore.getState().liveEvents.length).toBeLessThanOrEqual(400);
  });

  it("accepts checkpoint/clarify payloads only for the current run", () => {
    useRunsStore.setState({ currentRunId: "r-1" });
    const s = useRunsStore.getState();

    s.applyCheckpoint(makeCheckpoint({ runId: "r-2" }));
    expect(useRunsStore.getState().checkpoint).toBeNull();
    s.applyCheckpoint(makeCheckpoint({ runId: "r-1" }));
    expect(useRunsStore.getState().checkpoint?.stageId).toBe("cp1");

    s.applyClarify({ runId: "r-2", stageId: "requirements", questions: ["?"], round: 1, max: 2 });
    expect(useRunsStore.getState().clarify).toBeNull();
    s.applyClarify({ runId: "r-1", stageId: "requirements", questions: ["目标用户？"], round: 1, max: 2 });
    expect(useRunsStore.getState().clarify?.questions[0]).toBe("目标用户？");
  });

  it("clears clarify state when run leaves clarification waiting", () => {
    useRunsStore.setState({
      currentRunId: "r-1",
      clarify: { stageId: "requirements", questions: ["?"], round: 1, max: 2 },
    });
    useRunsStore.getState().applyRunUpdated(makeRun({ waiting: null }));
    expect(useRunsStore.getState().clarify).toBeNull();
  });
});
