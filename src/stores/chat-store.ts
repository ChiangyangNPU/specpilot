/**
 * 对话 store（zustand）：会话 CRUD、消息发送与 `agent://event` 流式事件的累积。
 *
 * @author chiangyang
 */
import { create } from "zustand";
import { call } from "../lib/ipc";
import type { AgentEvent, ChatMessageDto, ChatSessionDto } from "../lib/types";

/**
 * 对话消息（视图模型）：在后端 `ChatMessageDto` 上附加流式累积文本与本轮过程事件。
 *
 * @author chiangyang
 */
export interface ChatMessage extends ChatMessageDto {
  /** 过程事件（工具调用、推理增量、错误等），供折叠展示。 */
  events: AgentEvent[];
  /** 流式累积的正文；`content` 与其同步，供 Markdown 渲染。 */
  streamedText: string;
}

/**
 * `agent://event` 的事件载荷：`sessionKey` 定位目标，`seq` 用于去重。
 *
 * @author chiangyang
 */
export interface ChatEventPayload {
  /** 会话键，对话消息形如 `chat:<messageId>`。 */
  sessionKey: string;
  /** 会话内单调递增序号。 */
  seq: number;
  event: AgentEvent;
}

/**
 * 对话 store 状态。
 *
 * @author chiangyang
 */
interface ChatState {
  sessions: ChatSessionDto[];
  currentSessionId: string | null;
  messages: ChatMessage[];
  /** 各 sessionKey 已处理的最大 seq，用于丢弃重复 / 乱序事件。 */
  lastSeq: Record<string, number>;
  /** 是否有 assistant 消息正在流式输出。 */
  streaming: boolean;
  error: string | null;

  loadSessions: (projectId: number) => Promise<void>;
  createSession: (projectId: number, agentId: string) => Promise<void>;
  selectSession: (sessionId: string) => Promise<void>;
  send: (text: string) => Promise<void>;
  stop: () => Promise<void>;
  deleteSession: (sessionId: string) => Promise<void>;
  applyEvent: (payload: ChatEventPayload) => void;
  reset: () => void;
}

/**
 * 对话 store 创建函数。
 *
 * @author chiangyang
 */
export const useChatStore = create<ChatState>((set, get) => ({
  sessions: [],
  currentSessionId: null,
  messages: [],
  lastSeq: {},
  streaming: false,
  error: null,

  /**
   * 加载项目的会话列表。
   *
   * @param projectId 项目 id
   *
   * @author chiangyang
   */
  async loadSessions(projectId) {
    try {
      const sessions = await call<ChatSessionDto[]>("list_sessions", { projectId });
      set({ sessions });
    } catch (e) {
      set({ error: String((e as { message?: string })?.message ?? e) });
    }
  },

  /**
   * 新建会话并设为当前会话（消息清空）。
   *
   * @param projectId 项目 id
   * @param agentId 使用的 Agent
   *
   * @author chiangyang
   */
  async createSession(projectId, agentId) {
    try {
      const session = await call<ChatSessionDto>("create_session", { projectId, agentId });
      set((s) => ({
        sessions: [session, ...s.sessions],
        currentSessionId: session.id,
        messages: [],
      }));
    } catch (e) {
      set({ error: String((e as { message?: string })?.message ?? e) });
    }
  },

  /**
   * 切换到指定会话并加载其历史消息。
   *
   * @param sessionId 会话 id
   *
   * @author chiangyang
   */
  async selectSession(sessionId) {
    try {
      const rows = await call<ChatMessageDto[]>("list_messages", { sessionId });
      // 历史消息的 streamedText 直接取已落库的 content
      set({
        currentSessionId: sessionId,
        messages: rows.map((m) => ({ ...m, events: [], streamedText: m.content })),
        streaming: false,
      });
    } catch (e) {
      set({ error: String((e as { message?: string })?.message ?? e) });
    }
  },

  /**
   * 发送消息：乐观入列用户消息，再追加空的 assistant 占位等待流式事件填充。
   *
   * @param text 消息文本（纯空白忽略）
   *
   * @author chiangyang
   */
  async send(text) {
    const sessionId = get().currentSessionId;
    if (!sessionId || !text.trim()) return;
    const current = get().messages;
    // 乐观入列用户消息
    // 负数临时 id 避免与后端真实 id 冲突
    const tempUserId = -Date.now();
    set({
      messages: [
        ...current,
        {
          id: tempUserId,
          sessionId,
          role: "user",
          content: text,
          status: "done",
          errorCode: null,
          processRunId: null,
          createdAt: Date.now(),
          events: [],
          streamedText: text,
        },
      ],
      streaming: true,
      error: null,
    });
    try {
      const res = await call<{ messageId: number }>("send_message", { sessionId, text });
      // 后端返回 assistant 消息 id 后追加空占位，后续流式事件按该 id 累积
      const placeholder: ChatMessage = {
        id: res.messageId,
        sessionId,
        role: "assistant",
        content: "",
        status: "streaming",
        errorCode: null,
        processRunId: null,
        createdAt: Date.now(),
        events: [],
        streamedText: "",
      };
      set((s) => ({ messages: [...s.messages, placeholder] }));
    } catch (e) {
      const msg = String((e as { message?: string })?.message ?? e);
      set((s) => ({
        streaming: false,
        error: msg,
        messages: s.messages.map((m) =>
          m.id === tempUserId ? { ...m, status: "error", errorCode: "SEND_FAILED" } : m,
        ),
      }));
    }
  },

  /**
   * 停止当前正在流式输出的 assistant 消息。
   *
   * @author chiangyang
   */
  async stop() {
    const { currentSessionId, messages, streaming } = get();
    if (!currentSessionId || !streaming) return;
    // 从末尾找最近一条 streaming 的 assistant 消息
    const assistant = [...messages].reverse().find((m) => m.role === "assistant" && m.status === "streaming");
    if (!assistant) return;
    try {
      await call("stop_message", { sessionId: currentSessionId, messageId: assistant.id });
      set((s) => ({
        streaming: false,
        messages: s.messages.map((m) =>
          m.id === assistant.id ? { ...m, status: "stopped" } : m,
        ),
      }));
    } catch (e) {
      set({ error: String((e as { message?: string })?.message ?? e) });
    }
  },

  /**
   * 删除会话；若删除的是当前会话则清空当前会话与消息。
   *
   * @param sessionId 会话 id
   *
   * @author chiangyang
   */
  async deleteSession(sessionId) {
    try {
      await call("delete_session", { sessionId });
      set((s) => ({
        sessions: s.sessions.filter((x) => x.id !== sessionId),
        currentSessionId: s.currentSessionId === sessionId ? null : s.currentSessionId,
        messages: s.currentSessionId === sessionId ? [] : s.messages,
      }));
    } catch (e) {
      set({ error: String((e as { message?: string })?.message ?? e) });
    }
  },

  /**
   * 应用一条 `agent://event`：按 seq 去重后，把事件累积到对应消息上。
   *
   * @param payload 事件载荷
   *
   * @author chiangyang
   */
  applyEvent(payload) {
    const { sessionKey, seq, event } = payload;
    const prefix = "chat:";
    // 只处理对话消息键（chat:<messageId>）；流水线事件键（run:<runId>）由 runs-store 处理
    if (!sessionKey.startsWith(prefix)) return;
    const messageId = Number(sessionKey.slice(prefix.length));
    if (!Number.isFinite(messageId)) return;
    // 按 sessionKey 记录已处理的最大 seq，重复 / 乱序投递直接丢弃；先更新再处理，避免同一 seq 二次进入
    const seen = get().lastSeq[sessionKey] ?? -1;
    if (seq <= seen) return;
    set((s) => ({ lastSeq: { ...s.lastSeq, [sessionKey]: seq } }));

    /** 对目标消息应用变更，其余消息原样保留。 @author chiangyang */
    const update = (fn: (m: ChatMessage) => ChatMessage) => {
      set((s) => ({ messages: s.messages.map((m) => (m.id === messageId ? fn(m) : m)) }));
    };

    switch (event.type) {
      case "text_delta": {
        // 正文增量累加到 streamedText 并同步 content（完成后的最终文本即 content）；推理增量仅记入 events 供折叠展示
        if (event.kind === "text") {
          update((m) => ({
            ...m,
            streamedText: m.streamedText + event.text,
            content: m.streamedText + event.text,
          }));
        } else {
          update((m) => ({ ...m, events: [...m.events, event] }));
        }
        break;
      }
      case "completed": {
        update((m) => ({ ...m, status: "done" }));
        set({ streaming: false });
        break;
      }
      case "error": {
        // fatal 错误终止消息并结束流式状态；非 fatal 仅记录事件
        if (event.fatal) {
          update((m) => ({ ...m, status: "error", errorCode: event.code, events: [...m.events, event] }));
          set({ streaming: false });
        } else {
          update((m) => ({ ...m, events: [...m.events, event] }));
        }
        break;
      }
      case "stopped": {
        update((m) => ({ ...m, status: "stopped", events: [...m.events, event] }));
        set({ streaming: false });
        break;
      }
      case "tool_call_start":
      case "tool_call_end":
      case "file_change":
      case "unknown": {
        update((m) => ({ ...m, events: [...m.events, event] }));
        break;
      }
      default:
        break;
    }
  },

  /**
   * 清空全部对话状态（切换项目时调用）。
   *
   * @author chiangyang
   */
  reset() {
    set({ sessions: [], currentSessionId: null, messages: [], lastSeq: {}, streaming: false });
  },
}));
