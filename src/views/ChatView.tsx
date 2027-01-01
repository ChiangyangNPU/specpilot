/**
 * 对话视图：会话消息列表与输入区；助手消息按 Markdown 渲染并附工具调用卡片，支持流式输出时停止。
 *
 * @author chiangyang
 */
import { useEffect, useMemo, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import ReactMarkdown from "react-markdown";
import remarkGfm from "remark-gfm";
import rehypeHighlight from "rehype-highlight";
import { t } from "../i18n";
import type { AgentEvent, ToolCallEndEvent, ToolCallStartEvent } from "../lib/types";
import { useChatStore, type ChatMessage } from "../stores/chat-store";
import { useAppStore } from "../stores/app-store";

/**
 * 工具调用卡片列表：把一条消息内的 `tool_call_start` / `tool_call_end` 按 `call_id` 配对，
 * 只有 start 没有 end 的调用视为进行中。
 *
 * @param events 该条消息累积的 agent 事件
 *
 * @author chiangyang
 */
function ToolCards({ events }: { events: AgentEvent[] }) {
  // 同一 call_id 的 start / end 分别入表，order 记录首次出现顺序
  const starts = new Map<string, ToolCallStartEvent>();
  const ends = new Map<string, ToolCallEndEvent>();
  const order: string[] = [];
  for (const ev of events) {
    if (ev.type === "tool_call_start") {
      starts.set(ev.call_id, ev);
      order.push(ev.call_id);
    } else if (ev.type === "tool_call_end") {
      ends.set(ev.call_id, ev);
    }
  }
  if (order.length === 0) return null;
  return (
    <div className="tool-cards">
      {order.map((id) => {
        const start = starts.get(id);
        const end = ends.get(id);
        // 只有 start 没有 end 的调用视为仍在进行
        const status = end ? (end.ok ? "ok" : "fail") : "running";
        return (
          <div key={id} className={`tool-card ${status}`}>
            <span className="tool-kind">{start?.tool ?? "other"}</span>
            <span className="tool-target">{start?.target ?? ""}</span>
            <span className="tool-status">
              {status === "running" ? "…" : status === "ok" ? "✓" : "✗"}
              {end?.exit_code !== null && end?.exit_code !== undefined ? ` (exit ${end.exit_code})` : ""}
            </span>
            {end?.output && (
              <details>
                <summary>{t("chat.toolOutput")}</summary>
                <pre>{end.output}</pre>
              </details>
            )}
          </div>
        );
      })}
    </div>
  );
}

/**
 * 单条消息气泡：用户消息按纯文本展示，助手消息走 Markdown；按状态附带流式 / 已停止 / 错误提示。
 *
 * @param message 消息体
 *
 * @author chiangyang
 */
function MessageBubble({ message }: { message: ChatMessage }) {
  const isUser = message.role === "user";
  return (
    <div className={`chat-message ${isUser ? "user" : "assistant"} status-${message.status}`}>
      <div className="chat-role">{isUser ? t("chat.role.user") : t("chat.role.assistant")}</div>
      {!isUser && <ToolCards events={message.events} />}
      {isUser ? (
        <div className="chat-content">{message.content}</div>
      ) : (
        <div className="chat-content markdown-body">
          <ReactMarkdown remarkPlugins={[remarkGfm]} rehypePlugins={[rehypeHighlight]}>
            {message.content || ""}
          </ReactMarkdown>
        </div>
      )}
      {message.status === "streaming" && <span className="typing">…</span>}
      {message.status === "stopped" && <div className="muted">{t("chat.stopped")}</div>}
      {message.status === "error" && message.errorCode && (
        <div className="error-card">
          {t("chat.error")}: {message.errorCode}
        </div>
      )}
    </div>
  );
}

/**
 * 订阅 agent://event 并分发到 chat store（只订阅一次）。
 * 由工作台挂载时调用一次，视图只从 store 读取累积结果。
 *
 * @author chiangyang
 */
export function useAgentEvents() {
  useEffect(() => {
    let unlisten: (() => void) | undefined;
    /** 注册监听；非 Tauri 环境（无 IPC）时静默跳过。 @author chiangyang */
    const setup = async () => {
      try {
        unlisten = await listen("agent://event", (e) => {
          useChatStore
            .getState()
            .applyEvent(
              e.payload as Parameters<ReturnType<typeof useChatStore.getState>["applyEvent"]>[0],
            );
        });
      } catch {
        /* 非 Tauri 环境忽略 */
      }
    };
    void setup();
    return () => {
      unlisten?.();
    };
  }, []);
}

/**
 * 对话视图组件：按当前会话展示消息线程，支持 Cmd/Ctrl+Enter 发送与流式输出时停止。
 *
 * @author chiangyang
 */
export default function ChatView() {
  const current = useAppStore((s) => s.current);
  const { sessions, currentSessionId, messages, streaming, send, stop, loadSessions } =
    useChatStore();
  const [draft, setDraft] = useState("");
  const listRef = useRef<HTMLDivElement | null>(null);

  useEffect(() => {
    if (current) void loadSessions(current.id);
  }, [current, loadSessions]);

  // 消息变化后贴底，流式输出时持续跟随
  useEffect(() => {
    listRef.current?.scrollTo({ top: listRef.current.scrollHeight });
  }, [messages]);

  const currentSession = useMemo(
    () => sessions.find((s) => s.id === currentSessionId) ?? null,
    [sessions, currentSessionId],
  );

  const canSend = !!currentSessionId && draft.trim().length > 0 && !streaming;

  /**
   * 发送草稿：提交前先清空输入框，避免等待期间重复发送。
   *
   * @author chiangyang
   */
  const onSend = async () => {
    if (!canSend) return;
    const text = draft;
    setDraft("");
    await send(text);
  };

  return (
    <div className="chat-view">
      <div className="chat-messages" ref={listRef}>
        {!currentSession ? (
          <div className="empty-state">{t("chat.empty")}</div>
        ) : messages.length === 0 ? (
          <div className="empty-state">{t("chat.emptySession")}</div>
        ) : (
          <div className="chat-thread">
            {messages.map((m) => (
              <MessageBubble key={m.id} message={m} />
            ))}
          </div>
        )}
      </div>
      <div className="chat-input">
        <textarea
          value={draft}
          placeholder={t("chat.placeholder")}
          onChange={(e) => setDraft(e.target.value)}
          onKeyDown={(e) => {
            if ((e.metaKey || e.ctrlKey) && e.key === "Enter") {
              e.preventDefault();
              void onSend();
            }
          }}
        />
        {streaming ? (
          <button className="btn" onClick={() => void stop()}>
            {t("action.stop")}
          </button>
        ) : (
          <button className="btn primary" disabled={!canSend} onClick={() => void onSend()}>
            {t("action.send")}
          </button>
        )}
      </div>
    </div>
  );
}
