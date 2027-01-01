import { create } from "zustand";

export interface TerminalTabMeta {
  id: string;
  /** 递增编号，界面显示为「终端 N」。 */
  index: number;
}

interface TerminalState {
  projectId: number | null;
  tabs: TerminalTabMeta[];
  activeId: string | null;
  nextIndex: number;
  /** 切换项目时重置终端列表（旧项目的 pty 由视图卸载时关闭）。 */
  syncProject: (projectId: number | null) => void;
  create: () => string;
  select: (id: string) => void;
  close: (id: string) => void;
  closeActive: () => void;
  closeAll: () => void;
}

let counter = 0;
function nextId(): string {
  counter += 1;
  return `term-${counter}`;
}

export const useTerminalStore = create<TerminalState>((set, get) => ({
  projectId: null,
  tabs: [],
  activeId: null,
  nextIndex: 1,

  syncProject(projectId) {
    if (get().projectId === projectId) return;
    set({ projectId, tabs: [], activeId: null, nextIndex: 1 });
  },

  create() {
    const id = nextId();
    const index = get().nextIndex;
    set((s) => ({
      tabs: [...s.tabs, { id, index }],
      activeId: id,
      nextIndex: index + 1,
    }));
    return id;
  },

  select(id) {
    if (!get().tabs.some((t) => t.id === id)) return;
    set({ activeId: id });
  },

  close(id) {
    const { tabs, activeId } = get();
    const idx = tabs.findIndex((t) => t.id === id);
    if (idx < 0) return;
    const next = tabs.filter((t) => t.id !== id);
    let nextActive = activeId;
    if (activeId === id) {
      nextActive = (next[Math.min(idx, next.length - 1)] && next[Math.min(idx, next.length - 1)].id) || null;
    }
    set({ tabs: next, activeId: nextActive });
  },

  closeActive() {
    const id = get().activeId;
    if (id) get().close(id);
  },

  closeAll() {
    set({ tabs: [], activeId: null, nextIndex: 1 });
  },
}));

/** 单测复位用。 */
export function resetTerminalStore(): void {
  counter = 0;
  useTerminalStore.setState({ projectId: null, tabs: [], activeId: null, nextIndex: 1 });
}
