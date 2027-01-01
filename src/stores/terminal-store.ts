/**
 * 终端标签页 store：只管理标签元数据（id、编号、激活态），pty 生命周期由终端视图组件负责。
 *
 * @author chiangyang
 */
import { create } from "zustand";

/**
 * 终端标签元数据。
 *
 * @author chiangyang
 */
export interface TerminalTabMeta {
  id: string;
  /** 递增编号，界面显示为「终端 N」。 */
  index: number;
}

/**
 * 终端 store 状态。
 *
 * @author chiangyang
 */
interface TerminalState {
  /** 当前关联的项目 id，用于切换项目时重置。 */
  projectId: number | null;
  tabs: TerminalTabMeta[];
  activeId: string | null;
  /** 下一个新标签的编号。 */
  nextIndex: number;
  /** 切换项目时重置终端列表（旧项目的 pty 由视图卸载时关闭）。 */
  syncProject: (projectId: number | null) => void;
  create: () => string;
  select: (id: string) => void;
  close: (id: string) => void;
  closeActive: () => void;
  closeAll: () => void;
}

// 自增计数器，仅用于生成不重复的标签 id（模块级，复位见 resetTerminalStore）
let counter = 0;
/**
 * 生成下一个标签 id。
 *
 * @returns 形如 `term-N` 的 id
 *
 * @author chiangyang
 */
function nextId(): string {
  counter += 1;
  return `term-${counter}`;
}

/**
 * 终端 store 创建函数。
 *
 * @author chiangyang
 */
export const useTerminalStore = create<TerminalState>((set, get) => ({
  projectId: null,
  tabs: [],
  activeId: null,
  nextIndex: 1,

  /**
   * 同步当前项目：项目变化时清空标签与编号。
   *
   * @param projectId 项目 id；null 表示未打开项目
   *
   * @author chiangyang
   */
  syncProject(projectId) {
    if (get().projectId === projectId) return;
    set({ projectId, tabs: [], activeId: null, nextIndex: 1 });
  },

  /**
   * 新建终端标签并激活。
   *
   * @returns 新标签 id
   *
   * @author chiangyang
   */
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

  /**
   * 激活指定标签（不存在则忽略）。
   *
   * @param id 标签 id
   *
   * @author chiangyang
   */
  select(id) {
    if (!get().tabs.some((t) => t.id === id)) return;
    set({ activeId: id });
  },

  /**
   * 关闭指定标签；若关闭的是激活标签，优先激活原位置右侧的标签，没有则取末尾。
   *
   * @param id 标签 id
   *
   * @author chiangyang
   */
  close(id) {
    const { tabs, activeId } = get();
    const idx = tabs.findIndex((t) => t.id === id);
    if (idx < 0) return;
    const next = tabs.filter((t) => t.id !== id);
    let nextActive = activeId;
    if (activeId === id) {
      // 删除后原 idx 位置即原右侧邻居；越界时 Math.min 回退到末尾
      nextActive = (next[Math.min(idx, next.length - 1)] && next[Math.min(idx, next.length - 1)].id) || null;
    }
    set({ tabs: next, activeId: nextActive });
  },

  /**
   * 关闭当前激活的标签（无激活标签时忽略）。
   *
   * @author chiangyang
   */
  closeActive() {
    const id = get().activeId;
    if (id) get().close(id);
  },

  /**
   * 关闭全部标签并重置编号。
   *
   * @author chiangyang
   */
  closeAll() {
    set({ tabs: [], activeId: null, nextIndex: 1 });
  },
}));

/**
 * 单测复位用。
 *
 * @author chiangyang
 */
export function resetTerminalStore(): void {
  counter = 0;
  useTerminalStore.setState({ projectId: null, tabs: [], activeId: null, nextIndex: 1 });
}
