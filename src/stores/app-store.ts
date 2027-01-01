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

export interface EditorTab {
  path: string;
  content: string;
  language: string;
  eol: "lf" | "crlf" | "mixed";
  mtimeMs: number;
  readOnly: boolean;
  dirty: boolean;
  preview: boolean;
}

interface AppState {
  projects: ProjectDto[];
  current: ProjectDto | null;
  agents: AgentStatus[];
  settings: SettingsDto | null;
  tree: FileEntryDto[];
  showHidden: boolean;
  tabs: EditorTab[];
  activePath: string | null;
  centerMode: "chat" | "editor" | "pipeline" | "terminal";
  gitStatus: GitStatusDto | null;
  gitDiff: { path: string; diff: string; isUntracked: boolean } | null;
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

  async refreshProjects() {
    const projects = await call<ProjectDto[]>("list_projects");
    set({ projects });
  },

  async openProject(path) {
    try {
      const project = await call<ProjectDto>("open_project", { path });
      set({ current: project, tabs: [], activePath: null, gitDiff: null, error: null });
      await get().refreshProjects();
      await get().loadTree();
      await get().loadGit();
    } catch (e) {
      set({ error: String((e as { message?: string })?.message ?? e) });
    }
  },

  closeProject() {
    set({ current: null, tree: [], tabs: [], activePath: null, gitStatus: null, gitDiff: null });
  },

  async removeRecent(id) {
    try {
      await call("remove_recent_project", { projectId: id });
      await get().refreshProjects();
    } catch (e) {
      set({ error: String((e as { message?: string })?.message ?? e) });
    }
  },

  async refreshAgents() {
    try {
      const agents = await call<AgentStatus[]>("refresh_agents");
      set({ agents });
    } catch (e) {
      set({ error: String((e as { message?: string })?.message ?? e) });
    }
  },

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

  async reloadCleanTabs() {
    const cur = get().current;
    if (!cur) return;
    const clean = get().tabs.filter((t) => !t.dirty && !t.readOnly);
    for (const tab of clean) {
      try {
        const fc = await call<FileContentDto>("read_file", { projectId: cur.id, relPath: tab.path });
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

  async toggleHidden() {
    set({ showHidden: !get().showHidden });
    await get().loadTree();
  },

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

  updateContent(path, content) {
    set((s) => ({
      tabs: s.tabs.map((t) =>
        t.path === path ? { ...t, content, dirty: true, preview: false } : t,
      ),
    }));
  },

  async saveFile(path) {
    const cur = get().current;
    const target = path ?? get().activePath;
    if (!cur || !target) return;
    const tab = get().tabs.find((t) => t.path === target);
    if (!tab || tab.readOnly) return;
    try {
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

  closeTab(path) {
    const tabs = get().tabs.filter((t) => t.path !== path);
    const active = get().activePath === path ? (tabs[tabs.length - 1]?.path ?? null) : get().activePath;
    set({ tabs, activePath: active });
  },

  closeAllTabs() {
    set({ tabs: [], activePath: null });
  },

  setActive(path) {
    set({ activePath: path, centerMode: "editor", tabs: get().tabs.map((t) => (t.path === path ? { ...t, preview: false } : t)) });
  },

  setCenterMode(mode) {
    set({ centerMode: mode });
  },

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

  async loadSettings() {
    try {
      const settings = await call<SettingsDto>("get_settings");
      set({ settings });
    } catch {
      /* ignore */
    }
  },

  async updateSettings(patch) {
    try {
      const settings = await call<SettingsDto>("update_settings", { patch });
      set({ settings });
    } catch (e) {
      set({ error: String((e as { message?: string })?.message ?? e) });
    }
  },

  setError(e) {
    set({ error: e });
  },
}));

/** 检测项目命令配置（供流水线使用；当前界面展示于设置/启动处）。 */
export async function detectCommands(projectId: number): Promise<ProjectCommands> {
  return call<ProjectCommands>("detect_project_commands", { projectId });
}
