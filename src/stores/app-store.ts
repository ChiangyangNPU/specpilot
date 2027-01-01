/**
 * 应用主 store（zustand）：项目列表、Agent 状态、设置、文件树、编辑器标签页与 Git 状态。
 * 每个 action 直接经 `call` 调用后端命令，失败时把错误文本写入 `error`。
 *
 * @author chiangyang
 */
import { create } from "zustand";
import { call } from "../lib/ipc";
import type {
  AgentStatus,
  FileContentDto,
  FileEntryDto,
  GitStatusDto,
  ProjectCommands,
  ProjectDto,
  SettingsDto,
} from "../lib/types";

/**
 * 编辑器标签页（视图模型）：在 `FileContentDto` 基础上附加脏标记与预览态。
 *
 * @author chiangyang
 */
export interface EditorTab {
  path: string;
  content: string;
  language: string;
  /** 行尾风格；后端写回时保持原文件风格。 */
  eol: "lf" | "crlf" | "mixed";
  /** 打开 / 上次保存时的文件 mtime（ms），保存时作为 `expectedMtime` 做冲突检测。 */
  mtimeMs: number;
  readOnly: boolean;
  /** 有未保存的修改。 */
  dirty: boolean;
  /** 预览态（单击打开）；双击或开始编辑后固定为 false。 */
  preview: boolean;
}

/**
 * 应用 store 状态。
 *
 * @author chiangyang
 */
interface AppState {
  projects: ProjectDto[];
  current: ProjectDto | null;
  agents: AgentStatus[];
  settings: SettingsDto | null;
  tree: FileEntryDto[];
  /** 是否显示 node_modules 等隐藏目录。 */
  showHidden: boolean;
  tabs: EditorTab[];
  activePath: string | null;
  /** 中间区当前页签：对话 / 编辑器 / 流水线 / 终端。 */
  centerMode: "chat" | "editor" | "pipeline" | "terminal";
  gitStatus: GitStatusDto | null;
  /** 当前查看 diff 的文件及内容。 */
  gitDiff: { path: string; diff: string; isUntracked: boolean } | null;
  /** 全局错误提示文本。 */
  error: string | null;

  refreshProjects: () => Promise<void>;
  openProject: (path: string) => Promise<void>;
  closeProject: () => void;
  removeRecent: (id: number) => Promise<void>;
  refreshAgents: () => Promise<void>;
  loadTree: () => Promise<void>;
  reloadCleanTabs: () => Promise<void>;
  toggleHidden: () => Promise<void>;
  openFile: (path: string) => Promise<void>;
  updateContent: (path: string, content: string) => void;
  saveFile: (path?: string) => Promise<void>;
  closeTab: (path: string) => void;
  closeAllTabs: () => void;
  setActive: (path: string) => void;
  setCenterMode: (mode: "chat" | "editor" | "pipeline" | "terminal") => void;
  loadGit: () => Promise<void>;
  loadDiff: (path: string) => Promise<void>;
  commit: (message: string) => Promise<void>;
  discard: (path: string) => Promise<void>;
  initGit: () => Promise<void>;
  loadSettings: () => Promise<void>;
  updateSettings: (patch: Record<string, unknown>) => Promise<void>;
  setError: (e: string | null) => void;
}

/**
 * 应用 store 创建函数。
 *
 * @author chiangyang
 */
export const useAppStore = create<AppState>((set, get) => ({
  projects: [],
  current: null,
  agents: [],
  settings: null,
  tree: [],
  showHidden: false,
  tabs: [],
  activePath: null,
  centerMode: "chat",
  gitStatus: null,
  gitDiff: null,
  error: null,

  /**
   * 重新拉取最近项目列表。
   *
   * @author chiangyang
   */
  async refreshProjects() {
    const projects = await call<ProjectDto[]>("list_projects");
    set({ projects });
  },

  /**
   * 打开项目：设为当前项目并清空标签页，随后刷新项目列表 / 文件树 / Git 状态。
   *
   * @param path 项目目录绝对路径
   *
   * @author chiangyang
   */
  async openProject(path) {
    try {
      const project = await call<ProjectDto>("open_project", { path });
      set({ current: project, tabs: [], activePath: null, gitDiff: null, error: null });
      await get().refreshProjects();
      await get().loadTree();
      await get().loadGit();
    } catch (e) {
      // 统一提取错误文本写入 error 供全局提示（下同）
      set({ error: String((e as { message?: string })?.message ?? e) });
    }
  },

  /**
   * 关闭当前项目并清空文件树 / 标签页 / Git 状态。
   *
   * @author chiangyang
   */
  closeProject() {
    set({ current: null, tree: [], tabs: [], activePath: null, gitStatus: null, gitDiff: null });
  },

  /**
   * 从最近列表移除项目并刷新列表。
   *
   * @param id 项目 id
   *
   * @author chiangyang
   */
  async removeRecent(id) {
    try {
      await call("remove_recent_project", { projectId: id });
      await get().refreshProjects();
    } catch (e) {
      set({ error: String((e as { message?: string })?.message ?? e) });
    }
  },

  /**
   * 重新探测 Agent（CLI、版本、登录态、沙箱）。
   *
   * @author chiangyang
   */
  async refreshAgents() {
    try {
      const agents = await call<AgentStatus[]>("refresh_agents");
      set({ agents });
    } catch (e) {
      set({ error: String((e as { message?: string })?.message ?? e) });
    }
  },

  /**
   * 拉取当前项目的文件树（受 `showHidden` 影响）。
   *
   * @author chiangyang
   */
  async loadTree() {
    const cur = get().current;
    if (!cur) return;
    try {
      const tree = await call<FileEntryDto[]>("list_tree", {
        projectId: cur.id,
        showHidden: get().showHidden,
      });
      set({ tree });
    } catch (e) {
      set({ error: String((e as { message?: string })?.message ?? e) });
    }
  },

  /**
   * 重新读取所有未修改且非只读标签页的内容（工作区变更后同步磁盘内容）。
   *
   * @author chiangyang
   */
  async reloadCleanTabs() {
    const cur = get().current;
    if (!cur) return;
    // 只重载干净且可写的标签，避免覆盖用户未保存的编辑；逐个串行读取
    const clean = get().tabs.filter((t) => !t.dirty && !t.readOnly);
    for (const tab of clean) {
      try {
        const fc = await call<FileContentDto>("read_file", { projectId: cur.id, relPath: tab.path });
        // 读取期间若该标签已被改脏，则保留编辑器内容不覆盖
        set((s) => ({
          tabs: s.tabs.map((x) =>
            x.path === tab.path && !x.dirty
              ? { ...x, content: fc.content, mtimeMs: fc.mtimeMs, eol: fc.eol, language: fc.language }
              : x,
          ),
        }));
      } catch {
        /* 文件被删除等情况忽略 */
      }
    }
  },

  /**
   * 切换是否显示隐藏目录并刷新文件树。
   *
   * @author chiangyang
   */
  async toggleHidden() {
    set({ showHidden: !get().showHidden });
    await get().loadTree();
  },

  /**
   * 打开文件为新标签页（已存在则仅激活）并切到编辑器视图。
   *
   * @param path 相对项目根的路径
   *
   * @author chiangyang
   */
  async openFile(path) {
    const cur = get().current;
    if (!cur) return;
    const existing = get().tabs.find((t) => t.path === path);
    if (existing) {
      // 从文件树/快速打开再次点击已有标签时也要切回编辑器视图
      set({ activePath: path, centerMode: "editor" });
      return;
    }
    try {
      const fc = await call<FileContentDto>("read_file", { projectId: cur.id, relPath: path });
      const tab: EditorTab = {
        path: fc.path,
        content: fc.content,
        language: fc.language,
        eol: fc.eol,
        mtimeMs: fc.mtimeMs,
        readOnly: fc.readOnly,
        dirty: false,
        preview: true,
      };
      // 打开文件后自动切到编辑器视图（否则停留在聊天/流水线页签看不到内容）
      set((s) => ({ tabs: [...s.tabs, tab], activePath: path, centerMode: "editor" }));
    } catch (e) {
      set({ error: String((e as { message?: string })?.message ?? e) });
    }
  },

  /**
   * 更新标签页内容并标记为脏（退出预览态）。
   *
   * @param path 标签页路径
   * @param content 新内容
   *
   * @author chiangyang
   */
  updateContent(path, content) {
    set((s) => ({
      tabs: s.tabs.map((t) =>
        t.path === path ? { ...t, content, dirty: true, preview: false } : t,
      ),
    }));
  },

  /**
   * 保存标签页：带上打开时的 mtime 做冲突检测，成功后更新 mtime 并刷新 Git 状态。
   *
   * @param path 要保存的标签页路径；缺省为当前激活标签
   *
   * @author chiangyang
   */
  async saveFile(path) {
    const cur = get().current;
    const target = path ?? get().activePath;
    if (!cur || !target) return;
    const tab = get().tabs.find((t) => t.path === target);
    if (!tab || tab.readOnly) return;
    try {
      // expectedMtime 为打开时的 mtime，磁盘已被外部修改时后端返回 FILE_MODIFIED_ON_DISK
      const res = await call<{ mtimeMs: number }>("write_file", {
        projectId: cur.id,
        relPath: tab.path,
        content: tab.content,
        expectedMtime: tab.mtimeMs,
      });
      set((s) => ({
        tabs: s.tabs.map((t) =>
          t.path === target ? { ...t, dirty: false, mtimeMs: res.mtimeMs } : t,
        ),
      }));
      await get().loadGit();
    } catch (e) {
      set({ error: String((e as { message?: string })?.message ?? e) });
    }
  },

  /**
   * 关闭标签页；关闭的是激活标签时切到剩余列表的最后一个。
   *
   * @param path 标签页路径
   *
   * @author chiangyang
   */
  closeTab(path) {
    const tabs = get().tabs.filter((t) => t.path !== path);
    // 关闭的是当前标签时，切到剩余列表的最后一个
    const active = get().activePath === path ? (tabs[tabs.length - 1]?.path ?? null) : get().activePath;
    set({ tabs, activePath: active });
  },

  /**
   * 关闭全部标签页。
   *
   * @author chiangyang
   */
  closeAllTabs() {
    set({ tabs: [], activePath: null });
  },

  /**
   * 激活标签页，切到编辑器视图并退出预览态。
   *
   * @param path 标签页路径
   *
   * @author chiangyang
   */
  setActive(path) {
    set({ activePath: path, centerMode: "editor", tabs: get().tabs.map((t) => (t.path === path ? { ...t, preview: false } : t)) });
  },

  /**
   * 切换中间区页签。
   *
   * @param mode 目标页签
   *
   * @author chiangyang
   */
  setCenterMode(mode) {
    set({ centerMode: mode });
  },

  /**
   * 拉取当前项目的 Git 状态。
   *
   * @author chiangyang
   */
  async loadGit() {
    const cur = get().current;
    if (!cur) return;
    try {
      const st = await call<GitStatusDto>("git_status", { projectId: cur.id });
      set({ gitStatus: st });
    } catch (e) {
      set({ error: String((e as { message?: string })?.message ?? e) });
    }
  },

  /**
   * 加载指定文件的 diff（未跟踪文件标记 isUntracked）。
   *
   * @param path 文件路径
   *
   * @author chiangyang
   */
  async loadDiff(path) {
    const cur = get().current;
    if (!cur) return;
    try {
      const res = await call<{ diff: string; isUntracked: boolean }>("git_diff", {
        projectId: cur.id,
        path,
      });
      set({ gitDiff: { path, diff: res.diff, isUntracked: res.isUntracked } });
    } catch (e) {
      set({ error: String((e as { message?: string })?.message ?? e) });
    }
  },

  /**
   * 提交改动并刷新 Git 状态。
   *
   * @param message 提交信息
   *
   * @author chiangyang
   */
  async commit(message) {
    const cur = get().current;
    if (!cur) return;
    try {
      await call("git_commit", { projectId: cur.id, message });
      set({ gitDiff: null });
      await get().loadGit();
    } catch (e) {
      set({ error: String((e as { message?: string })?.message ?? e) });
    }
  },

  /**
   * 丢弃指定文件的改动，并刷新 Git 状态与文件树。
   *
   * @param path 文件路径
   *
   * @author chiangyang
   */
  async discard(path) {
    const cur = get().current;
    if (!cur) return;
    try {
      await call("git_discard", { projectId: cur.id, path });
      set({ gitDiff: null });
      await get().loadGit();
      await get().loadTree();
    } catch (e) {
      set({ error: String((e as { message?: string })?.message ?? e) });
    }
  },

  /**
   * 在当前项目初始化 Git 仓库并刷新状态。
   *
   * @author chiangyang
   */
  async initGit() {
    const cur = get().current;
    if (!cur) return;
    try {
      await call("git_init", { projectId: cur.id });
      await get().loadGit();
    } catch (e) {
      set({ error: String((e as { message?: string })?.message ?? e) });
    }
  },

  /**
   * 加载应用设置；失败时静默忽略。
   *
   * @author chiangyang
   */
  async loadSettings() {
    try {
      const settings = await call<SettingsDto>("get_settings");
      set({ settings });
    } catch {
      /* ignore */
    }
  },

  /**
   * 局部更新设置，并以后端返回的完整设置写回。
   *
   * @param patch 设置补丁
   *
   * @author chiangyang
   */
  async updateSettings(patch) {
    try {
      const settings = await call<SettingsDto>("update_settings", { patch });
      set({ settings });
    } catch (e) {
      set({ error: String((e as { message?: string })?.message ?? e) });
    }
  },

  /**
   * 设置 / 清除全局错误提示。
   *
   * @param e 错误文本；null 表示清除
   *
   * @author chiangyang
   */
  setError(e) {
    set({ error: e });
  },
}));

/**
 * 检测项目命令配置（供流水线使用；当前界面展示于设置/启动处）。
 *
 * @param projectId 项目 id
 * @returns 探测到的 build / lint / test 命令
 *
 * @author chiangyang
 */
export async function detectCommands(projectId: number): Promise<ProjectCommands> {
  return call<ProjectCommands>("detect_project_commands", { projectId });
}
