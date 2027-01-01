import { beforeEach, describe, expect, it } from "vitest";
import { useChatStore, type ChatMessage } from "./chat-store";

function makeMessage(over: Partial<ChatMessage> = {}): ChatMessage {
  return {
    id: 5,
    sessionId: "s-1",
    role: "assistant",
    content: "",
    status: "streaming",
    errorCode: null,
    processRunId: null,
    createdAt: 1,
    events: [],
    streamedText: "",
    ...over,
  };
}

beforeEach(() => {
  useChatStore.getState().reset();
});

describe("chat-store applyEvent", () => {
  it("accumulates text deltas and ignores duplicate seq", () => {
    useChatStore.setState({ messages: [makeMessage()], currentSessionId: "s-1" });
    const apply = useChatStore.getState().applyEvent;

    apply({ sessionKey: "chat:5", seq: 1, event: { type: "text_delta", text: "你", kind: "text" } });
    apply({ sessionKey: "chat:5", seq: 1, event: { type: "text_delta", text: "你", kind: "text" } });
    apply({ sessionKey: "chat:5", seq: 2, event: { type: "text_delta", text: "好", kind: "text" } });

    const m = useChatStore.getState().messages[0];
    expect(m.content).toBe("你好");
    expect(m.streamedText).toBe("你好");
  });

  it("ignores events for other session keys", () => {
    useChatStore.setState({ messages: [makeMessage()] });
    useChatStore.getState().applyEvent({
      sessionKey: "run:r-1:code",
      seq: 1,
      event: { type: "text_delta", text: "x", kind: "text" },
    });
    expect(useChatStore.getState().messages[0].content).toBe("");
  });

  it("records tool cards and finalizes on completed", () => {
    useChatStore.setState({ messages: [makeMessage()] });
    const apply = useChatStore.getState().applyEvent;
    apply({
      sessionKey: "chat:5",
      seq: 1,
      event: { type: "tool_call_start", call_id: "c1", tool: "command", target: "cargo test", detail: null },
    });
    apply({
      sessionKey: "chat:5",
      seq: 2,
      event: { type: "tool_call_end", call_id: "c1", ok: true, exit_code: 0, output: "ok" },
    });
    apply({
      sessionKey: "chat:5",
      seq: 3,
      event: { type: "completed", session_id: null, final_text: null, turns: null, cost_usd: null },
    });

    const m = useChatStore.getState().messages[0];
    expect(m.events).toHaveLength(2);
    expect(m.status).toBe("done");
    expect(useChatStore.getState().streaming).toBe(false);
  });

  it("handles fatal error and stopped terminal events", () => {
    useChatStore.setState({ messages: [makeMessage()] });
    useChatStore.getState().applyEvent({
      sessionKey: "chat:5",
      seq: 1,
      event: { type: "error", code: "AGENT_NOT_LOGGED_IN", message: "no", fatal: true },
    });
    expect(useChatStore.getState().messages[0].status).toBe("error");
    expect(useChatStore.getState().messages[0].errorCode).toBe("AGENT_NOT_LOGGED_IN");

    useChatStore.setState({ messages: [makeMessage()], lastSeq: {} });
    useChatStore.getState().applyEvent({
      sessionKey: "chat:5",
      seq: 1,
      event: { type: "stopped", reason: "cancelled" },
    });
    expect(useChatStore.getState().messages[0].status).toBe("stopped");
  });
});
