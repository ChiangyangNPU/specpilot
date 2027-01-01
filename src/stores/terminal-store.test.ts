import { beforeEach, describe, expect, it } from "vitest";
import { resetTerminalStore, useTerminalStore } from "./terminal-store";

beforeEach(() => {
  resetTerminalStore();
});

describe("terminal-store", () => {
  it("creates tabs with incrementing index and activates the newest", () => {
    const a = useTerminalStore.getState().create();
    const b = useTerminalStore.getState().create();
    const s = useTerminalStore.getState();
    expect(s.tabs.map((t) => t.index)).toEqual([1, 2]);
    expect(s.activeId).toBe(b);
    expect(a).not.toBe(b);
  });

  it("closes active tab and selects neighbor", () => {
    const a = useTerminalStore.getState().create();
    const b = useTerminalStore.getState().create();
    useTerminalStore.getState().select(a);
    useTerminalStore.getState().closeActive();
    const s = useTerminalStore.getState();
    expect(s.tabs.map((t) => t.id)).toEqual([b]);
    expect(s.activeId).toBe(b);
  });

  it("closing last tab leaves no active terminal", () => {
    useTerminalStore.getState().create();
    useTerminalStore.getState().closeActive();
    const s = useTerminalStore.getState();
    expect(s.tabs).toEqual([]);
    expect(s.activeId).toBeNull();
  });

  it("closeAll clears tabs and restarts numbering", () => {
    useTerminalStore.getState().create();
    useTerminalStore.getState().create();
    useTerminalStore.getState().closeAll();
    useTerminalStore.getState().create();
    const s = useTerminalStore.getState();
    expect(s.tabs).toHaveLength(1);
    expect(s.tabs[0].index).toBe(1);
  });

  it("syncProject resets sessions only when project changes", () => {
    useTerminalStore.getState().syncProject(1);
    useTerminalStore.getState().create();
    useTerminalStore.getState().syncProject(1);
    expect(useTerminalStore.getState().tabs).toHaveLength(1);
    useTerminalStore.getState().syncProject(2);
    expect(useTerminalStore.getState().tabs).toEqual([]);
    expect(useTerminalStore.getState().activeId).toBeNull();
  });
});
