/**
 * 流水线视图：发起运行并展示运行头信息、按 `uiGroup` 聚合的阶段条、待人工处理面板
 * （澄清 / 检查点 / 熔断 / 中断 / 需关注）、实时输出流以及门禁与命令结果。
 *
 * @author chiangyang
 */
import { useEffect, useMemo, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { t } from "../i18n";
import { confirmDanger } from "../lib/confirm";
import { call } from "../lib/ipc";
import { useAppStore } from "../stores/app-store";
import {
  useRunsStore,
  type CheckpointPayload,
  type ClarifyPayload,
  type RunInfo,
  type RunStage,
} from "../stores/runs-store";
import type { AgentEvent } from "../lib/types";

/** 运行状态到 i18n 键的映射；未登记的状态直接显示原始字符串。 @author chiangyang */
const STATUS_KEY: Record<string, string> = {
  queued: "pipeline.status.queued",
  running: "pipeline.status.running",
  waiting_checkpoint: "pipeline.status.waiting_checkpoint",
  needs_attention: "pipeline.status.needs_attention",
  tripped: "pipeline.status.tripped",
  interrupted: "pipeline.status.interrupted",
  cancelled: "pipeline.status.cancelled",
  delivered: "pipeline.status.delivered",
  failed: "pipeline.status.failed",
};

/**
 * 把运行状态映射为本地化文案。
 *
 * @param status 后端返回的运行状态字符串
 * @returns 对应的 i18n 文案；未登记的状态原样返回
 *
 * @author chiangyang
 */
function statusLabel(status: string): string {
  const key = STATUS_KEY[status];
  return key ? t(key as Parameters<typeof t>[0]) : status;
}

/** 阶段状态对应的图标字符；阶段条分组节点取该组首阶段的状态查表。 @author chiangyang */
const STAGE_ICON: Record<string, string> = {
  pending: "○",
  executing: "●",
  waiting_input: "…",
  passed: "✓",
  failed: "✗",
  skipped: "⏭",
};

/**
 * 按 uiGroup 聚合阶段（保留首次出现的顺序）。
 * 阶段条上每组渲染为一个节点，节点名取该组首阶段的名称。
 *
 * @param stages 运行的全部阶段
 * @returns 分组列表，每组包含组名与该组下的阶段
 *
 * @author chiangyang
 */
function groupStages(stages: RunStage[]): { group: string; stages: RunStage[] }[] {
  const order: string[] = [];
  const map = new Map<string, RunStage[]>();
  for (const s of stages) {
    if (!map.has(s.uiGroup)) {
      map.set(s.uiGroup, []);
      order.push(s.uiGroup);
    }
    map.get(s.uiGroup)!.push(s);
  }
  return order.map((group) => ({ group, stages: map.get(group)! }));
}

/**
 * 订阅流水线相关事件（只订阅一次）。
 * 由工作台挂载时调用，后端推送统一写入 `useRunsStore`，视图只从 store 读取。
 *
 * @author chiangyang
 */
export function useRunEvents() {
  useEffect(() => {
    const unlisteners: (() => void)[] = [];
    /** 依次注册各事件监听并收集取消函数；非 Tauri 环境（无 IPC）时静默跳过。 @author chiangyang */
    const setup = async () => {
      try {
        unlisteners.push(
          await listen<{ run: RunInfo }>("run://updated", (e) => {
            const store = useRunsStore.getState();
            store.applyRunUpdated(e.payload.run);
            // 进入等待检查点 / 熔断时门禁与命令明细已变，而 updated 只带运行信息，需重拉详情
            if (e.payload.run.status === "waiting_checkpoint" || e.payload.run.status === "tripped") {
              void store.refreshDetail(e.payload.run.id);
            }
          }),
        );
        unlisteners.push(
          await listen<{ sessionKey: string; seq: number; event: AgentEvent }>("agent://event", (e) => {
            useRunsStore.getState().applyAgentEvent(e.payload);
          }),
        );
        unlisteners.push(
          await listen<CheckpointPayload>("checkpoint://pending", (e) => {
            useRunsStore.getState().applyCheckpoint(e.payload);
          }),
        );
        unlisteners.push(
          await listen<ClarifyPayload>("clarify://pending", (e) => {
            useRunsStore.getState().applyClarify(e.payload);
          }),
        );
        // 门禁 / 命令事件不带完整数据，直接重拉当前运行详情
        unlisteners.push(
          await listen("gate://result", () => {
            const s = useRunsStore.getState();
            if (s.currentRunId) void s.refreshDetail(s.currentRunId);
          }),
        );
        unlisteners.push(
          await listen("command://finished", () => {
            const s = useRunsStore.getState();
            if (s.currentRunId) void s.refreshDetail(s.currentRunId);
          }),
        );
      } catch {
        /* 非 Tauri 环境忽略 */
      }
    };
    void setup();
    return () => unlisteners.forEach((fn) => fn());
  }, []);
}

/**
 * 澄清卡片：列出本轮澄清问题并提交回答，提交后由 store 关闭卡片。
 *
 * @param runId 所属运行 id
 * @param payload 澄清载荷（问题列表、当前轮次与上限）
 *
 * @author chiangyang
 */
function ClarifyCard({ runId, payload }: { runId: string; payload: ClarifyPayload }) {
  const [answer, setAnswer] = useState("");
  const { answerClarification } = useRunsStore();
  return (
    <div className="panel-card">
      <div className="panel-card-title">
        {t("pipeline.clarify.title")} ({payload.round}/{payload.max})
      </div>
      <ul>
        {payload.questions.map((q, i) => (
          <li key={i}>{q}</li>
        ))}
      </ul>
      <textarea
        value={answer}
        placeholder={t("pipeline.clarify.placeholder")}
        onChange={(e) => setAnswer(e.target.value)}
      />
      <button
        className="btn primary"
        disabled={!answer.trim()}
        onClick={() => void answerClarification(runId, answer.trim())}
      >
        {t("pipeline.clarify.submit")}
      </button>
    </div>
  );
}

/**
 * 检查点面板：展示各产物文档摘要（可复制；标题 8 字以内视为主文档默认展开）、被 BLOCKED 的用例，
 * 以及可用动作（确认 / 接受阻塞 / 各类驳回，驳回类动作共用一段意见文本）。
 *
 * @param runId 所属运行 id
 * @param payload 检查点载荷
 *
 * @author chiangyang
 */
function CheckpointPanel({ runId, payload }: { runId: string; payload: CheckpointPayload }) {
  const [text, setText] = useState("");
  const { resolveCheckpoint } = useRunsStore();
  // 动作按 kind 分三类：确认走主按钮，接受阻塞单独一个，驳回类共用同一段意见文本
  const confirmAction = payload.actions.find((a) => a.kind === "confirm");
  const rejectActions = payload.actions.filter((a) => a.kind === "reject");
  const acceptAction = payload.actions.find((a) => a.kind === "accept_blocked");
  /** 以指定驳回动作提交检查点，附上意见文本（去首尾空白）。 @author chiangyang */
  const handleReject = (id: string) => {
    void resolveCheckpoint(runId, id, text.trim());
  };
  return (
    <div className="panel-card">
      <div className="panel-card-title">
        {t("pipeline.checkpoint.title")} · {payload.documentPath}
      </div>
      {payload.summaries.map((s) => (
        <details key={s.title} open={s.title.length <= 8}>
          <summary>
            {s.title}
            {s.missing && <span className="badge warn">{t("pipeline.checkpoint.missing")}</span>}
          </summary>
          <pre className="summary-md">{s.markdown || t("pipeline.checkpoint.empty")}</pre>
          {!s.missing && (
            <button
              className="btn ghost small"
              onClick={() => void navigator.clipboard?.writeText(s.markdown)}
            >
              {t("pipeline.checkpoint.copy")}
            </button>
          )}
        </details>
      ))}
      {payload.blocked.length > 0 && (
        <div className="blocked-list">
          <div className="panel-card-title">{t("pipeline.checkpoint.blocked")}</div>
          <ul>
            {payload.blocked.map((b) => (
              <li key={b.tcId}>
                {b.tcId}: {b.reason} — {b.unblockCondition}
              </li>
            ))}
          </ul>
        </div>
      )}
      <div className="checkpoint-actions">
        {confirmAction && (
          <button
            className="btn primary"
            disabled={!confirmAction.enabled}
            onClick={() => void resolveCheckpoint(runId, confirmAction.id, "")}
          >
            {t("pipeline.checkpoint.confirm")}
          </button>
        )}
        {acceptAction && (
          <button
            className="btn"
            onClick={() => void resolveCheckpoint(runId, acceptAction.id, "")}
          >
            {t("pipeline.checkpoint.acceptBlocked")}
          </button>
        )}
      </div>
      {rejectActions.length > 0 && (
        <div className="checkpoint-reject">
          <textarea
            value={text}
            placeholder={t("pipeline.checkpoint.rejectPlaceholder")}
            onChange={(e) => setText(e.target.value)}
          />
          <div className="checkpoint-actions">
            {rejectActions.map((a) => (
              <button
                key={a.id}
                className="btn"
                disabled={a.requiresText && !text.trim()}
                onClick={() => handleReject(a.id)}
              >
                {a.label || a.id}
              </button>
            ))}
          </div>
        </div>
      )}
    </div>
  );
}

/**
 * 熔断面板：列出失败阶段及运行至今的轮次统计，用户填写新指引后清零轮次继续运行。
 *
 * @param run 当前运行信息
 *
 * @author chiangyang
 */
function BreakerPanel({ run }: { run: RunInfo }) {
  const [guidance, setGuidance] = useState("");
  const { resetBreaker } = useRunsStore();
  const failed = run.stages.filter((s) => s.status === "failed");
  return (
    <div className="panel-card danger">
      <div className="panel-card-title">{t("pipeline.breaker.title")}</div>
      <p>{t("pipeline.breaker.desc")}</p>
      <ul>
        {failed.map((s) => (
          <li key={s.stageId}>
            {s.name} ·{" "}
            {Object.entries(run.rounds)
              .filter(([k]) => k.includes("->"))
              .map(([k, v]) => `${k} ×${v}`)
              .join("，")}
          </li>
        ))}
      </ul>
      <textarea
        value={guidance}
        placeholder={t("pipeline.breaker.placeholder")}
        onChange={(e) => setGuidance(e.target.value)}
      />
      <button
        className="btn primary"
        disabled={!guidance.trim()}
        onClick={() => void resetBreaker(run.id, guidance.trim())}
      >
        {t("pipeline.breaker.reset")}
      </button>
    </div>
  );
}

/**
 * 实时输出流：把 store 中累积的 agent 事件拼成纯文本并自动贴底。
 *
 * @author chiangyang
 */
function LiveStream() {
  const { liveEvents } = useRunsStore();
  const ref = useRef<HTMLDivElement | null>(null);
  // 正文增量按原样拼接；工具调用起止与错误各占一行，便于在一块文本里阅读
  const text = useMemo(() => {
    return liveEvents
      .map(({ event }) => {
        if (event.type === "text_delta" && event.kind === "text") return event.text;
        if (event.type === "tool_call_start") return `\n[${event.tool}] ${event.target}\n`;
        if (event.type === "tool_call_end") return `  → ${event.ok ? "ok" : "fail"}${event.exit_code !== null ? ` exit ${event.exit_code}` : ""}\n`;
        if (event.type === "error") return `\n[error] ${event.code}: ${event.message}\n`;
        return "";
      })
      .join("");
  }, [liveEvents]);
  // 文本变化后滚到底部，流式输出时持续跟随
  useEffect(() => {
    ref.current?.scrollTo({ top: ref.current.scrollHeight });
  }, [text]);
  return (
    <div className="live-stream" ref={ref}>
      {text || t("pipeline.live.empty")}
    </div>
  );
}

/**
 * 流水线视图组件：顶部为发起区（需求、流水线、Agent、是否使用 worktree），下方按运行状态渲染对应面板。
 *
 * @author chiangyang
 */
export default function PipelineView() {
  const { current, agents } = useAppStore();
  const {
    currentRun,
    gateResults,
    commands,
    clarify,
    checkpoint,
    error,
    loadRuns,
    startRun,
    cancelRun,
    resolveAttention,
    resumeRun,
  } = useRunsStore();
  const [requirement, setRequirement] = useState("");
  const [agentId, setAgentId] = useState("claude");
  const [bottomTab, setBottomTab] = useState<"gates" | "commands">("gates");
  const [pipelines, setPipelines] = useState<
    { id: string; name: string; enabled: boolean; valid: boolean; builtin: boolean }[]
  >([]);
  const [pipelineId, setPipelineId] = useState("specpilot");
  const [useWorktree, setUseWorktree] = useState(false);

  // 下拉只列已启用且校验通过的流水线；请求失败时保留上次列表
  useEffect(() => {
    call<{ id: string; name: string; enabled: boolean; valid: boolean; builtin: boolean }[]>(
      "list_pipelines",
      {},
    )
      .then((all) => setPipelines(all.filter((p) => p.enabled && p.valid)))
      .catch(() => undefined);
  }, [current?.id]);

  useRunEvents();

  useEffect(() => {
    if (current) void loadRuns(current.id);
  }, [current, loadRuns]);

  const grouped = useMemo(() => (currentRun ? groupStages(currentRun.stages) : []), [currentRun]);
  // 当前所选 Agent 是否缺少命令沙箱（如 Windows 上的 claude / codex）：需横幅提示并在启动前确认
  const sandboxUnavailable =
    agents.find((a) => a.id === agentId)?.sandbox === "unavailable";

  /**
   * 发起运行：提交前先清空输入框，避免等待期间重复提交；启动后刷新运行列表。
   * 所选 Agent 无命令沙箱时先二次确认，确认后才允许启动（对应后端 confirmSandboxUnavailable）。
   *
   * @author chiangyang
   */
  const onStart = async () => {
    if (!current || !requirement.trim()) return;
    const confirmed = !sandboxUnavailable || confirmDanger(t("confirm.sandboxUnavailable"));
    if (!confirmed) return;
    const req = requirement.trim();
    setRequirement("");
    await startRun({
      projectId: current.id,
      requirement: req,
      agentId,
      pipelineId,
      useWorktree,
      confirmSandboxUnavailable: confirmed,
    });
    void loadRuns(current.id);
  };

  return (
    <div className="pipeline-view">
      <div className="pipeline-main">
        <div className="pipeline-new">
          <textarea
            value={requirement}
            placeholder={t("pipeline.placeholder")}
            onChange={(e) => setRequirement(e.target.value)}
          />
          <div className="pipeline-new-row">
            <select
              title={t("pipeline.select")}
              value={pipelineId}
              onChange={(e) => setPipelineId(e.target.value)}
            >
              {pipelines.map((p) => (
                <option key={p.id} value={p.id}>
                  {p.name}
                </option>
              ))}
            </select>
            <select value={agentId} onChange={(e) => setAgentId(e.target.value)}>
              {agents.map((a) => (
                <option key={a.id} value={a.id} disabled={!a.installed}>
                  {a.id}
                </option>
              ))}
            </select>
            <button
              className="btn primary"
              disabled={!current || !requirement.trim()}
              onClick={() => void onStart()}
            >
              {t("pipeline.start")}
            </button>
          </div>
          <label className="tree-toggle">
            <input
              type="checkbox"
              checked={useWorktree}
              onChange={(e) => setUseWorktree(e.target.checked)}
            />
            {t("pipeline.worktree")}
          </label>
          {sandboxUnavailable && <div className="error-banner">{t("agent.sandboxUnavailable")}</div>}
        </div>
        {error && <div className="error-banner">{error}</div>}
        {!currentRun ? (
          <div className="empty-state">{t("pipeline.detail.empty")}</div>
        ) : (
          <>
            <div className="run-header">
              <strong>{currentRun.title ?? currentRun.id}</strong>
              <span className={`badge status-${currentRun.status}`}>{statusLabel(currentRun.status)}</span>
              <span className="muted">
                {t("pipeline.current")}: {currentRun.currentStageId ?? "—"} · {t("pipeline.rounds")}:{" "}
                {/* 仅统计 on_fail 轮次（`from->to` 键）；逐任务失败轮次是 `stage#task` 键，独立计数 */}
                {Object.entries(currentRun.rounds)
                  .filter(([k]) => k.includes("->"))
                  .reduce((a, [, v]) => a + v, 0)}
                /{currentRun.maxFixRounds}
              </span>
              <button className="btn small" onClick={() => void cancelRun(currentRun.id)}>
                {t("pipeline.cancel")}
              </button>
            </div>

            <div className="stage-bar">
              {grouped.map(({ group, stages }) => {
                // 分组节点状态由成员阶段聚合：任一失败即失败，全部通过 / 跳过才算通过
                const active = stages.some((s) => s.stageId === currentRun.currentStageId);
                const passed = stages.every((s) => s.status === "passed" || s.status === "skipped");
                const failed = stages.some((s) => s.status === "failed");
                return (
                  <div
                    key={group}
                    className={`stage-node ${active ? "active" : ""} ${passed ? "passed" : ""} ${failed ? "failed" : ""}`}
                    title={stages.map((s) => `${s.name}: ${s.status}`).join("\n")}
                  >
                    <span className="stage-node-name">{stages[0].name}</span>
                    <span className="stage-node-icon">
                      {failed ? "✗" : passed ? "✓" : active ? "●" : STAGE_ICON[stages[0].status] ?? "○"}
                    </span>
                  </div>
                );
              })}
            </div>

            {clarify && <ClarifyCard runId={currentRun.id} payload={clarify} />}
            {checkpoint && <CheckpointPanel runId={currentRun.id} payload={checkpoint} />}
            {currentRun.status === "tripped" && <BreakerPanel run={currentRun} />}
            {currentRun.status === "interrupted" && (
              <div className="panel-card">
                <div className="panel-card-title">{t("pipeline.interrupted.title")}</div>
                <p className="muted">{t("pipeline.interrupted.hint")}</p>
                <div className="checkpoint-actions">
                  <button className="btn primary small" onClick={() => void resumeRun(currentRun.id)}>
                    {t("pipeline.resume")}
                  </button>
                </div>
              </div>
            )}
            {currentRun.status === "needs_attention" && (
              <div className="panel-card danger">
                <div className="panel-card-title">{t("pipeline.attention.title")}</div>
                <p className="muted">
                  {currentRun.waiting?.kind ?? "needs_attention"} — {t("pipeline.attention.hint")}
                </p>
                <div className="checkpoint-actions">
                  <button
                    className="btn small"
                    onClick={() => void resolveAttention(currentRun.id, "retry_stage")}
                  >
                    {t("attention.retry")}
                  </button>
                  <button
                    className="btn small"
                    onClick={() => void resolveAttention(currentRun.id, "skip_gate")}
                  >
                    {t("attention.skipGate")}
                  </button>
                  <button
                    className="btn small"
                    onClick={() => void resolveAttention(currentRun.id, "treat_as_done")}
                  >
                    {t("attention.treatDone")}
                  </button>
                  <button
                    className="btn small"
                    onClick={() => void resolveAttention(currentRun.id, "treat_as_clarification")}
                  >
                    {t("attention.treatClarify")}
                  </button>
                </div>
              </div>
            )}

            <div className="pipeline-live-section">
              <div className="panel-card-title">{t("pipeline.live.title")}</div>
              <LiveStream />
            </div>

            <div className="pipeline-bottom">
              <div className="center-tabs">
                <button
                  className={`center-tab ${bottomTab === "gates" ? "active" : ""}`}
                  onClick={() => setBottomTab("gates")}
                >
                  {t("pipeline.gates")} ({gateResults.length})
                </button>
                <button
                  className={`center-tab ${bottomTab === "commands" ? "active" : ""}`}
                  onClick={() => setBottomTab("commands")}
                >
                  {t("pipeline.commands")} ({commands.length})
                </button>
              </div>
              {bottomTab === "gates" ? (
                <ul className="gate-list">
                  {gateResults.map((g, i) => (
                    <li key={g.id ?? i} className={g.passed ? "ok" : "fail"}>
                      <span className="badge">{g.gateKind}</span>
                      <span>{g.stageId}</span>
                      <span className={g.passed ? "badge ok" : "badge danger"}>
                        {g.passed ? t("pipeline.gate.passed") : t("pipeline.gate.failed")}
                      </span>
                      {!g.passed && (
                        <ul>
                          {g.problems.map((p, j) => (
                            <li key={j}>
                              {p.code} {JSON.stringify(p.params ?? {})}
                            </li>
                          ))}
                        </ul>
                      )}
                    </li>
                  ))}
                  {gateResults.length === 0 && <li className="muted">{t("pipeline.gates.empty")}</li>}
                </ul>
              ) : (
                <ul className="gate-list">
                  {commands.map((c, i) => (
                    <li key={c.id ?? i} className={c.exitCode === 0 ? "ok" : "fail"}>
                      <span className="badge">{c.stageId}</span>
                      <code>{c.command || t("pipeline.commands.skipped")}</code>
                      <span className="muted">
                        {c.skipped ? c.skipped : c.exitCode !== null ? `exit ${c.exitCode}` : ""}
                      </span>
                    </li>
                  ))}
                  {commands.length === 0 && (
                    <li className="muted">{t("pipeline.commands.empty")}</li>
                  )}
                </ul>
              )}
            </div>
          </>
        )}
      </div>
    </div>
  );
}
