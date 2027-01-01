import { create } from "zustand";
import { call } from "../lib/ipc";
import type { AgentEvent, ChatMessageDto, ChatSessionDto } from "../lib/types";

export interface ChatMessage extends ChatMessageDto {
  events: AgentEvent[];
  streamedText: string;
}

export interface ChatEventPayload {
  sessionKey: string;
  seq: number;
  event: AgentEvent;
}

interface ChatState {
  sessions: ChatSessionDto[];
  currentSessionId: string | null;
  messages: ChatMessage[];
  lastSeq: Record<string, number>;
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

export const useChatStore = create<ChatState>((set, get) => ({
  sessions: [],
  currentSessionId: null,
  messages: [],
  lastSeq: {},
  streaming: false,
  error: null,

  async loadSessions(projectId) {
    try {
      const sessions = await call<ChatSessionDto[]>("list_sessions", { projectId });
      set({ sessions });
    } catch (e) {
      set({ error: String((e as { message?: string })?.message ?? e) });
    }
  },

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

  async selectSession(sessionId) {
    try {
      const rows = await call<ChatMessageDto[]>("list_messages", { sessionId });
      set({
        currentSessionId: sessionId,
        messages: rows.map((m) => ({ ...m, events: [], streamedText: m.content })),
        streaming: false,
      });
    } catch (e) {
      set({ error: String((e as { message?: string })?.message ?? e) });
    }
  },

  async send(text) {
    const sessionId = get().currentSessionId;
    if (!sessionId || !text.trim()) return;
    const current = get().messages;
    // 乐观入列用户消息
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

  async stop() {
    const { currentSessionId, messages, streaming } = get();
    if (!currentSessionId || !streaming) return;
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

  applyEvent(payload) {
    const { sessionKey, seq, event } = payload;
    const prefix = "chat:";
    if (!sessionKey.startsWith(prefix)) return;
    const messageId = Number(sessionKey.slice(prefix.length));
    if (!Number.isFinite(messageId)) return;
    const seen = get().lastSeq[sessionKey] ?? -1;
    if (seq <= seen) return;
    set((s) => ({ lastSeq: { ...s.lastSeq, [sessionKey]: seq } }));

    const update = (fn: (m: ChatMessage) => ChatMessage) => {
      set((s) => ({ messages: s.messages.map((m) => (m.id === messageId ? fn(m) : m)) }));
    };

    switch (event.type) {
      case "text_delta": {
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

  reset() {
    set({ sessions: [], currentSessionId: null, messages: [], lastSeq: {}, streaming: false });
  },
}));
