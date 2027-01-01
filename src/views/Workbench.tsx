/**
 * 工作台主视图：左侧会话 / 运行 / Agent 导航，中间按模式切换对话 / 流水线 / 编辑器 / 终端，
 * 右侧文件树与 Git 面板；负责三栏宽度拖拽与持久化、快速打开及中央标签的右键菜单。
 *
 * @author chiangyang
 */
import { useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { listen } from "@tauri-apps/api/event";
import Editor from "../components/Editor";
import ChatView, { useAgentEvents } from "./ChatView";
import PipelineView, { useRunEvents } from "./PipelineView";
import TerminalView from "./TerminalView";
import { t } from "../i18n";
import { call } from "../lib/ipc";
import { hotkeyOf } from "../lib/hotkeys";
import { fuzzySearch } from "../lib/fuzzy";
import { confirmDanger } from "../lib/confirm";
import {
  clampLeftWidth,
  clampRightWidth,
  gridColumns,
  loadLayout,
  loadLeftVisible,
  loadTreeVisible,
  normalizeLayout,
  saveLayout,
  saveLeftVisible,
  saveTreeVisible,
  type WorkbenchLayout,
} from "../lib/layout";
import { useTerminalStore } from "../stores/terminal-store";
import {
  buildTree,
  loadCollapsedDirs,
  saveCollapsedDirs,
  type TreeNode,
} from "../lib/tree";
import { useAppStore } from "../stores/app-store";
import { useChatStore } from "../stores/chat-store";
import { useRunsStore } from "../stores/runs-store";


/** 中央「对话」标签图标。 @author chiangyang */
function IconChat() {
  return (
    <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round" aria-hidden>
      <path d="M21 12a8 8 0 0 1-8 8H5l-2 2V12a8 8 0 0 1 8-8h2a8 8 0 0 1 8 8z" />
    </svg>
  );
}
/** 中央「流水线」标签图标。 @author chiangyang */
function IconPipeline() {
  return (
    <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round" aria-hidden>
      <path d="M4 6h16M4 12h9M4 18h6" />
      <circle cx="19" cy="12" r="2" />
      <circle cx="15" cy="18" r="2" />
    </svg>
  );
}
/** 中央「编辑器」标签图标。 @author chiangyang */
function IconEditor() {
  return (
    <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round" aria-hidden>
      <path d="m8 6-6 6 6 6M16 6l6 6-6 6" />
    </svg>
  );
}
/** 中央「终端」标签图标。 @author chiangyang */
function IconTerminal() {
  return (
    <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round" aria-hidden>
      <path d="m4 17 6-6-6-6M12 19h8" />
    </svg>
  );
}
/** 左侧导航栏显隐切换按钮的图标。 @author chiangyang */
function IconSidebarLeft() {
  return (
    <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round" aria-hidden>
      <rect x="3" y="4" width="18" height="16" rx="2" />
      <path d="M9 4v16" />
    </svg>
  );
}
/** 右侧文件树面板显隐切换按钮的图标。 @author chiangyang */
function IconSidebarRight() {
  return (
    <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round" aria-hidden>
      <rect x="3" y="4" width="18" height="16" rx="2" />
      <path d="M15 4v16" />
    </svg>
  );
}

/**
 * 中央标签右键菜单的单个菜单项。
 *
 * @author chiangyang
 */
interface ContextMenuItem {
  label: string;
  onClick: () => void;
  /** 为 true 时置灰不可点。 */
  disabled?: boolean;
}

/**
 * 网格内容区宽度（clientWidth 含 padding，需扣除左右留白才能与列宽口径一致）。
 *
 * @param el 工作台网格容器
 * @returns 扣除左右 padding 后的内容宽度，最小为 0
 *
 * @author chiangyang
 */
function gridContentWidth(el: HTMLElement): number {
  const cs = getComputedStyle(el);
  const pl = Number.parseFloat(cs.paddingLeft) || 0;
  const pr = Number.parseFloat(cs.paddingRight) || 0;
  return Math.max(0, el.clientWidth - pl - pr);
}

/**
 * 右侧文件树：按路径过滤、隐藏文件开关，目录折叠状态持久化到 localStorage。
 *
 * @author chiangyang
 */
function FileTree() {
  const { tree, showHidden, toggleHidden, openFile, activePath } = useAppStore();
  const [filter, setFilter] = useState("");
  const [collapsed, setCollapsed] = useState<Set<string>>(() => loadCollapsedDirs());

  useEffect(() => {
    saveCollapsedDirs(collapsed);
  }, [collapsed]);

  // 过滤时只保留路径命中（大小写不敏感子串）的文件节点再重建树，目录由 buildTree 按路径重新聚合
  const nodes = useMemo(() => {
    const q = filter.trim().toLowerCase();
    const entries = q ? tree.filter((e) => !e.isDir && e.path.toLowerCase().includes(q)) : tree;
    return buildTree(entries);
  }, [tree, filter]);

  const filtering = filter.trim().length > 0;

  /** 切换目录的折叠状态（不可变更新 `Set`）。 @author chiangyang */
  const toggleDir = (path: string) => {
    setCollapsed((prev) => {
      const next = new Set(prev);
      if (next.has(path)) next.delete(path);
      else next.add(path);
      return next;
    });
  };

  /**
   * 递归渲染树节点：目录行可点击折叠，文件行点击打开；缩进随深度递增。
   *
   * @param list 同层节点
   * @param depth 当前深度（根为 0）
   * @returns 该层的 JSX 列表
   *
   * @author chiangyang
   */
  const renderNodes = (list: TreeNode[], depth: number): ReactNode =>
    list.map((node) => {
      if (node.isDir) {
        // 过滤态强制展开所有目录，保证命中项可见
        const isCollapsed = !filtering && collapsed.has(node.path);
        return (
          <li key={node.path}>
            <button
              type="button"
              className="tree-row tree-dir"
              style={{ paddingLeft: 8 + depth * 13 }}
              onClick={() => toggleDir(node.path)}
              title={node.path}
              aria-expanded={!isCollapsed}
            >
              <span className="tree-chevron">{isCollapsed ? "▸" : "▾"}</span>
              <span className="tree-name">{node.name}</span>
            </button>
            {!isCollapsed && node.children.length > 0 && (
              <ul className="tree-children">{renderNodes(node.children, depth + 1)}</ul>
            )}
          </li>
        );
      }
      return (
        <li key={node.path}>
          <button
            type="button"
            className={`tree-row tree-file${activePath === node.path ? " active" : ""}`}
            style={{ paddingLeft: 8 + depth * 13 + 14 }}
            onClick={() => void openFile(node.path)}
            title={node.path}
          >
            <span className="tree-name">{node.name}</span>
          </button>
        </li>
      );
    });

  return (
    <div className="file-tree">
      <div className="tree-toolbar">
        <input
          className="tree-filter"
          placeholder={t("tree.filter")}
          value={filter}
          onChange={(e) => setFilter(e.target.value)}
        />
        <label className="tree-toggle">
          <input type="checkbox" checked={showHidden} onChange={() => void toggleHidden()} />
          {t("tree.showHidden")}
        </label>
      </div>
      {nodes.length === 0 ? (
        <p className="tree-empty muted">{t("tree.empty")}</p>
      ) : (
        <ul className="tree-root">{renderNodes(nodes, 0)}</ul>
      )}
    </div>
  );
}

/**
 * 右侧 Git 面板：变更列表与 diff、提交，以及 workbench 分支的合并 / 清理；非仓库时提供初始化入口。
 *
 * @author chiangyang
 */
function GitPanel() {
  const { current, gitStatus, gitDiff, loadGit, loadDiff, commit, discard, initGit } = useAppStore();
  const [message, setMessage] = useState("");
  const [branches, setBranches] = useState<{ name: string }[]>([]);

  /** 拉取当前项目的 workbench 分支列表；无当前项目或请求失败时忽略。 @author chiangyang */
  const loadBranches = async () => {
    if (!current) return;
    try {
      const res = await call<{ current: string | null; workbench: { name: string }[] }>(
        "git_branches",
        { projectId: current.id },
      );
      setBranches(res.workbench ?? []);
    } catch {
      /* ignore */
    }
  };

  // 进入仓库 / 切换分支 / 切换项目时刷新分支列表
  useEffect(() => {
    if (gitStatus?.isRepo) void loadBranches();
  }, [gitStatus?.isRepo, gitStatus?.branch, current?.id]);

  if (!gitStatus) return null;
  if (!gitStatus.isRepo) {
    return (
      <div className="git-panel">
        <p className="muted">{t("error.GIT_NOT_REPO")}</p>
        <button className="btn small" onClick={() => void initGit()}>
          {t("action.initGit")}
        </button>
      </div>
    );
  }

  /** 把指定 workbench 分支 fast-forward 合并到当前分支（需二次确认），成功后刷新状态与分支列表。 @author chiangyang */
  const onMerge = async (name: string) => {
    if (!current) return;
    if (!confirmDanger(t("confirm.merge", { branch: name }))) return;
    try {
      await call("git_merge_ff", { projectId: current.id, branch: name });
      await loadGit();
      await loadBranches();
    } catch (e) {
      useAppStore.setState({ error: String((e as { message?: string })?.message ?? e) });
    }
  };

  /** 清理 worktree 并删除对应分支（需二次确认）；分支名带 workbench/ 前缀时映射为 runId。 @author chiangyang */
  const onCleanup = async (name: string) => {
    if (!current) return;
    if (!confirmDanger(t("confirm.cleanupWorktree", { branch: name }))) return;
    const runId = name.startsWith("workbench/") ? name.slice("workbench/".length) : name;
    try {
      await call("cleanup_worktree", { runId, deleteBranch: true });
      await loadBranches();
      await loadGit();
    } catch (e) {
      useAppStore.setState({ error: String((e as { message?: string })?.message ?? e) });
    }
  };

  return (
    <div className="git-panel">
      <div className="git-header">
        <span>
          {t("git.changes")} ({gitStatus.changes.length}) · {gitStatus.branch ?? "-"}
        </span>
        <button className="btn ghost small" onClick={() => void loadGit()}>
          {t("action.refresh")}
        </button>
      </div>
      {gitStatus.changes.length === 0 ? (
        <p className="muted">{t("git.empty")}</p>
      ) : (
        <ul className="git-changes">
          {gitStatus.changes.map((c) => (
            <li key={c.path}>
              <button className="link" onClick={() => void loadDiff(c.path)}>
                <span className={`badge status-${c.status}`}>{c.status}</span> {c.path}
              </button>
              <button
                className="btn ghost small"
                onClick={() => {
                  if (confirmDanger(t("confirm.discard"))) void discard(c.path);
                }}
              >
                {t("action.discard")}
              </button>
            </li>
          ))}
        </ul>
      )}
      {gitDiff && (
        <div className="git-diff">
          <div className="git-diff-header">{gitDiff.path}</div>
          <pre>{gitDiff.diff}</pre>
        </div>
      )}
      <div className="git-commit">
        <input
          placeholder={t("git.commitMessage")}
          value={message}
          onChange={(e) => setMessage(e.target.value)}
        />
        <button
          className="btn small"
          disabled={!message.trim() || gitStatus.changes.length === 0}
          onClick={() => {
            if (!message.trim()) return;
            void commit(message.trim()).then(() => setMessage(""));
          }}
        >
          {t("action.commit")}
        </button>
      </div>
      {branches.length > 0 && (
        <div className="git-branches">
          <div className="panel-card-title">{t("git.branches")}</div>
          <ul className="git-changes">
            {branches.map((b) => (
              <li key={b.name}>
                <code>{b.name}</code>
                <span>
                  <button className="btn ghost small" onClick={() => void onMerge(b.name)}>
                    {t("action.merge")}
                  </button>
                  <button className="btn ghost small" onClick={() => void onCleanup(b.name)}>
                    {t("action.cleanup")}
                  </button>
                </span>
              </li>
            ))}
          </ul>
        </div>
      )}
    </div>
  );
}

/**
 * 订阅 `workspace://changed`：事件属于当前项目时刷新文件树，并重载未修改的标签页内容。
 *
 * @author chiangyang
 */
function useWorkspaceEvents() {
  useEffect(() => {
    let unlisten: (() => void) | undefined;
    /** 注册监听；非 Tauri 环境（无 IPC）时静默跳过。 @author chiangyang */
    const setup = async () => {
      try {
        unlisten = await listen<{ projectId: number; changes: string[] }>(
          "workspace://changed",
          (e) => {
            const s = useAppStore.getState();
            if (s.current && e.payload.projectId === s.current.id) {
              void s.loadTree();
              void s.reloadCleanTabs();
            }
          },
        );
      } catch {
        /* 非 Tauri 环境忽略 */
      }
    };
    void setup();
    return () => unlisten?.();
  }, []);
}

/**
 * 工作台组件：三栏 grid 布局，左右栏宽度可拖拽并持久化；中央按 `centerMode` 切换四种视图，
 * 编辑器模式下再渲染标签页与编辑器。同时在此挂载 agent / run / workspace 事件订阅与工作台级快捷键。
 *
 * @author chiangyang
 */
export default function Workbench() {
  const {
    current,
    agents,
    tabs,
    activePath,
    setActive,
    closeTab,
    closeAllTabs,
    updateContent,
    saveFile,
    settings,
    centerMode,
    setCenterMode,
    openFile,
    tree,
  } = useAppStore();
  const [quickOpen, setQuickOpen] = useState(false);
  const [query, setQuery] = useState("");
  const [layout, setLayout] = useState<WorkbenchLayout>(() => loadLayout());
  const [resizing, setResizing] = useState<"left" | "right" | null>(null);
  const workbenchRef = useRef<HTMLDivElement | null>(null);
  const [showTree, setShowTree] = useState<boolean>(() => loadTreeVisible());
  const [showLeft, setShowLeft] = useState<boolean>(() => loadLeftVisible());
  const [menu, setMenu] = useState<{ x: number; y: number; items: ContextMenuItem[] } | null>(null);
  const terminalTabs = useTerminalStore((s) => s.tabs);
  const terminalActiveId = useTerminalStore((s) => s.activeId);
  const createTerminal = useTerminalStore((s) => s.create);
  const closeActiveTerminal = useTerminalStore((s) => s.closeActive);
  const closeAllTerminals = useTerminalStore((s) => s.closeAll);

  // 左栏 / 文件树显隐状态持久化到 localStorage
  useEffect(() => {
    saveTreeVisible(showTree);
  }, [showTree]);

  useEffect(() => {
    saveLeftVisible(showLeft);
  }, [showLeft]);

  // 右键菜单：点击外部或 Esc 关闭
  useEffect(() => {
    if (!menu) return;
    /** 点击菜单外部时关闭菜单。 @author chiangyang */
    const onPointer = (e: PointerEvent) => {
      const target = e.target as Element | null;
      if (target && target.closest(".context-menu")) return;
      setMenu(null);
    };
    /** 按 Esc 关闭菜单。 @author chiangyang */
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") setMenu(null);
    };
    window.addEventListener("pointerdown", onPointer);
    window.addEventListener("keydown", onKey);
    return () => {
      window.removeEventListener("pointerdown", onPointer);
      window.removeEventListener("keydown", onKey);
    };
  }, [menu]);

  /**
   * 构建中央标签的右键菜单项并定位到指针处（限制在视口内）；无可用项时不弹出。
   *
   * @param e 右键事件（会阻止默认菜单）
   * @param mode 标签类型，决定菜单项集合
   *
   * @author chiangyang
   */
  const openTabMenu = (
    e: React.MouseEvent,
    mode: "chat" | "pipeline" | "editor" | "terminal",
  ) => {
    e.preventDefault();
    const items: ContextMenuItem[] = [];
    if (mode === "chat") {
      items.push({
        label: t("ctx.newSession"),
        disabled: !current,
        onClick: () => {
          if (!current) return;
          void createSession(current.id, newAgent);
          setCenterMode("chat");
        },
      });
    } else if (mode === "editor") {
      items.push(
        {
          label: t("ctx.saveFile"),
          disabled: !activePath,
          onClick: () => void saveFile(),
        },
        {
          label: t("ctx.closeEditorTab"),
          disabled: !activePath,
          onClick: () => {
            if (activePath) closeTab(activePath);
          },
        },
        {
          label: t("ctx.closeAllEditorTabs"),
          disabled: tabs.length === 0,
          onClick: () => {
            if (tabs.some((tab) => tab.dirty) && !confirmDanger(t("confirm.closeAllDirty"))) return;
            closeAllTabs();
          },
        },
      );
    } else if (mode === "terminal") {
      items.push(
        {
          label: t("ctx.newTerminal"),
          onClick: () => {
            createTerminal();
            setCenterMode("terminal");
          },
        },
        {
          label: t("ctx.closeTerminal"),
          disabled: !terminalActiveId,
          onClick: () => closeActiveTerminal(),
        },
        {
          label: t("ctx.closeAllTerminals"),
          disabled: terminalTabs.length === 0,
          onClick: () => closeAllTerminals(),
        },
      );
    } else if (mode === "pipeline") {
      items.push({
        label: t("ctx.refreshRuns"),
        disabled: !current,
        onClick: () => {
          if (current) void loadRuns(current.id);
        },
      });
    }
    if (items.length === 0) return;
    // 按菜单宽度（188）与每项高度（32）估算，避免溢出视口
    const x = Math.max(4, Math.min(e.clientX, window.innerWidth - 188));
    const y = Math.max(4, Math.min(e.clientY, window.innerHeight - items.length * 32 - 12));
    setMenu({ x, y, items });
  };

  // 宽度持久化 + 窗口尺寸变化时保证中间区最小宽度
  useEffect(() => {
    saveLayout(layout);
  }, [layout]);

  useEffect(() => {
    const el = workbenchRef.current;
    if (!el) return;
    /** 按当前容器宽度归一化左右栏宽度，保证中间区最小宽度；无变化时沿用原对象避免重渲染。 @author chiangyang */
    const fit = () => {
      const w = gridContentWidth(el);
      if (w <= 0) return;
      setLayout((cur) => {
        const next = normalizeLayout(w, cur);
        return next.left === cur.left && next.right === cur.right ? cur : next;
      });
    };
    fit();
    // 直接盯容器尺寸而非 window.resize；没有 ResizeObserver 的环境只在挂载时适配一次
    if (typeof ResizeObserver === "undefined") return;
    const ro = new ResizeObserver(fit);
    ro.observe(el);
    return () => ro.disconnect();
  }, []);

  /**
   * 开始拖拽分隔条：记录起点宽度，并通过 pointer capture 在分隔条上跟踪移动，松开后解绑临时监听。
   *
   * @param side 拖拽的是左栏还是右栏的分隔条
   * @param e 指针按下事件
   *
   * @author chiangyang
   */
  const startResize = (side: "left" | "right", e: React.PointerEvent<HTMLDivElement>) => {
    e.preventDefault();
    const el = workbenchRef.current;
    if (!el) return;
    const handle = e.currentTarget;
    const containerWidth = gridContentWidth(el);
    const startX = e.clientX;
    const startLeft = layout.left;
    const startRight = layout.right;
    handle.setPointerCapture(e.pointerId);
    setResizing(side);

    /** 指针移动时按位移更新对应栏宽度，并经 clamp 保证中间区最小宽度。 @author chiangyang */
    const onMove = (ev: PointerEvent) => {
      setLayout((cur) => {
        if (side === "left") {
          const next = clampLeftWidth(containerWidth, cur.right, startLeft + ev.clientX - startX);
          return next === cur.left ? cur : { ...cur, left: next };
        }
        // 右分隔条向左拖是右栏变宽，所以位移取负
        const next = clampRightWidth(containerWidth, cur.left, startRight - (ev.clientX - startX));
        return next === cur.right ? cur : { ...cur, right: next };
      });
    };
    /** 拖拽结束：清除拖拽态并解绑临时监听。 @author chiangyang */
    const stop = () => {
      setResizing(null);
      handle.removeEventListener("pointermove", onMove);
      handle.removeEventListener("pointerup", stop);
      handle.removeEventListener("pointercancel", stop);
    };
    handle.addEventListener("pointermove", onMove);
    handle.addEventListener("pointerup", stop);
    handle.addEventListener("pointercancel", stop);
  };
  // 快速打开候选：全部文件路径，模糊匹配最多 20 条
  const files = useMemo(() => tree.filter((e) => !e.isDir).map((e) => e.path), [tree]);
  const quickResults = useMemo(() => fuzzySearch(query, files, 20), [query, files]);
  const { sessions, currentSessionId, selectSession, createSession, deleteSession } = useChatStore();
  const [newAgent, setNewAgent] = useState("claude");
  const { runs, currentRunId, selectRun, loadRuns } = useRunsStore();
  useAgentEvents();
  useWorkspaceEvents();
  useRunEvents();

  // 切换项目时加载其运行列表
  useEffect(() => {
    if (current) void loadRuns(current.id);
  }, [current, loadRuns]);
  const active = tabs.find((tab) => tab.path === activePath) ?? null;
  const fontSize = settings?.appearance.editorFontSize ?? 13;

  useEffect(() => {
    /** 工作台级快捷键：保存 / 关闭标签 / 快速打开 / 停止生成 / 终端与编辑器互切。 @author chiangyang */
    const onKey = (e: KeyboardEvent) => {
      const hk = hotkeyOf({
        key: e.key,
        metaKey: e.metaKey,
        ctrlKey: e.ctrlKey,
        shiftKey: e.shiftKey,
        altKey: e.altKey,
      });
      if (!hk) return;
      if (hk === "save") {
        e.preventDefault();
        void saveFile();
      } else if (hk === "closeTab") {
        e.preventDefault();
        if (activePath) closeTab(activePath);
      } else if (hk === "quickOpen") {
        e.preventDefault();
        setQuickOpen((v) => !v);
      } else if (hk === "stop") {
        e.preventDefault();
        // 直接取 store 实例调用，避免把 chat store 纳入本 effect 的依赖
        void useChatStore.getState().stop();
      } else if (hk === "terminal") {
        e.preventDefault();
        setCenterMode(centerMode === "terminal" ? "editor" : "terminal");
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [saveFile, closeTab, activePath, centerMode, setCenterMode]);

  return (
    <div
      className={`workbench${resizing ? " resizing" : ""}`}
      ref={workbenchRef}
      style={{ gridTemplateColumns: gridColumns(layout, showLeft, showTree) }}
    >
      {showLeft && (
        <>
          <aside className="left-nav">
            <section>
              <h3>{t("nav.sessions")}</h3>
          <div className="new-session-row">
            <select value={newAgent} onChange={(e) => setNewAgent(e.target.value)}>
              {agents.map((a) => (
                <option key={a.id} value={a.id} disabled={!a.installed}>
                  {a.id}
                </option>
              ))}
            </select>
            <button
              className="btn primary small"
              disabled={!current}
              onClick={() => {
                if (!current) return;
                void createSession(current.id, newAgent);
                setCenterMode("chat");
              }}
            >
              {t("chat.new")}
            </button>
          </div>
          {sessions.length === 0 ? (
            <p className="muted">{t("empty.sessions")}</p>
          ) : (
            <ul className="left-sessions">
              {sessions.map((s) => (
                <li key={s.id} className="session-row">
                  <button
                    className={`session-item ${s.id === currentSessionId ? "active" : ""}`}
                    onClick={() => {
                      void selectSession(s.id);
                      setCenterMode("chat");
                    }}
                  >
                    <span>{s.title}</span>
                    <span className="muted">{s.agentId}</span>
                  </button>
                  <button
                    className="tab-close"
                    title={t("action.remove")}
                    onClick={() => {
                      if (confirmDanger(t("confirm.deleteSession"))) void deleteSession(s.id);
                    }}
                  >
                    ×
                  </button>
                </li>
              ))}
            </ul>
          )}
        </section>
        <section>
          <h3>{t("nav.runs")}</h3>
          {runs.length === 0 ? (
            <p className="muted">{t("empty.runs")}</p>
          ) : (
            <ul className="left-sessions">
              {runs.map((r) => (
                <li key={r.id}>
                  <button
                    className={`session-item ${r.id === currentRunId ? "active" : ""}`}
                    onClick={() => {
                      void selectRun(r.id);
                      setCenterMode("pipeline");
                    }}
                  >
                    <span>{r.title ?? r.id}</span>
                    <span className={`badge status-${r.status}`}>{r.status}</span>
                  </button>
                </li>
              ))}
            </ul>
          )}
        </section>
        <section>
          <h3>{t("agent.label")}</h3>
          <ul className="agent-list">
            {agents.map((a) => (
              <li key={a.id}>
                {a.id}: {a.installed ? (a.version ?? "?") : t("agent.notInstalled")}
              </li>
            ))}
          </ul>
        </section>
          </aside>
          <div
            className={`resizer${resizing === "left" ? " dragging" : ""}`}
            role="separator"
            aria-orientation="vertical"
            aria-label={t("layout.resize")}
            title={t("layout.resize")}
            onPointerDown={(e) => startResize("left", e)}
            // 双击分隔条恢复左栏默认宽度（256）
            onDoubleClick={() =>
              setLayout((cur) => ({
                ...cur,
                left: clampLeftWidth(
                  workbenchRef.current ? gridContentWidth(workbenchRef.current) : 1200,
                  cur.right,
                  256,
                ),
              }))
            }
          />
        </>
      )}

      <section className="center">
        <div className="center-tabs">
          <button
            type="button"
            className="icon-btn center-tabs-toggle"
            title={showLeft ? t("sessions.hide") : t("sessions.show")}
            aria-label={showLeft ? t("sessions.hide") : t("sessions.show")}
            onClick={() => setShowLeft((v) => !v)}
          >
            <IconSidebarLeft />
          </button>
          <button
            className={`center-tab tab-chat ${centerMode === "chat" ? "active" : ""}`}
            onClick={() => setCenterMode("chat")}
            onContextMenu={(e) => openTabMenu(e, "chat")}
          >
            <IconChat />
            {t("chat.tab")}
          </button>
          <button
            className={`center-tab tab-pipeline ${centerMode === "pipeline" ? "active" : ""}`}
            onClick={() => setCenterMode("pipeline")}
            onContextMenu={(e) => openTabMenu(e, "pipeline")}
          >
            <IconPipeline />
            {t("pipeline.tab")}
          </button>
          <button
            className={`center-tab tab-editor ${centerMode === "editor" ? "active" : ""}`}
            onClick={() => setCenterMode("editor")}
            onContextMenu={(e) => openTabMenu(e, "editor")}
          >
            <IconEditor />
            {t("editor.tab")}
          </button>
          <button
            className={`center-tab tab-terminal ${centerMode === "terminal" ? "active" : ""}`}
            onClick={() => setCenterMode("terminal")}
            onContextMenu={(e) => openTabMenu(e, "terminal")}
          >
            <IconTerminal />
            {t("terminal.tab")}
          </button>
          <button
            type="button"
            className="icon-btn center-tabs-toggle push-right"
            title={showTree ? t("tree.hide") : t("tree.show")}
            aria-label={showTree ? t("tree.hide") : t("tree.show")}
            onClick={() => setShowTree((v) => !v)}
          >
            <IconSidebarRight />
          </button>
        </div>
        {centerMode === "pipeline" ? <PipelineView /> : centerMode === "terminal" ? <TerminalView /> : centerMode === "chat" ? <ChatView /> : (
        <>
        <div className="editor-tabs">
          {tabs.map((tab) => (
            <div
              key={tab.path}
              className={`editor-tab ${tab.path === activePath ? "active" : ""} ${tab.preview ? "preview" : ""}`}
              onClick={() => setActive(tab.path)}
            >
              {tab.path}
              {tab.dirty && <span className="dirty-dot" />}
              <button
                className="tab-close"
                onClick={(e) => {
                  e.stopPropagation();
                  closeTab(tab.path);
                }}
              >
                ×
              </button>
            </div>
          ))}
        </div>
        {active ? (
          <>
            <div className="editor-meta">
              <span>{active.path}</span>
              <span className="muted">{active.language}</span>
              {active.readOnly && <span className="badge warn">{t("editor.readonly")}</span>}
              {active.dirty && (
                <button className="btn small" onClick={() => void saveFile(active.path)}>
                  {t("action.save")}
                </button>
              )}
            </div>
            <Editor
              key={active.path}
              content={active.content}
              language={active.language}
              readOnly={active.readOnly}
              fontSize={fontSize}
              onChange={(c) => updateContent(active.path, c)}
              onSave={() => void saveFile(active.path)}
            />
          </>
        ) : (
          <div className="empty-state">{t("empty.editor")}</div>
        )}
        </>
        )}
      </section>
      {showTree && (
        <>
          <div
            className={`resizer${resizing === "right" ? " dragging" : ""}`}
            role="separator"
            aria-orientation="vertical"
            aria-label={t("layout.resize")}
            title={t("layout.resize")}
            onPointerDown={(e) => startResize("right", e)}
            // 双击分隔条恢复右栏默认宽度（320）
            onDoubleClick={() =>
              setLayout((cur) => ({
                ...cur,
                right: clampRightWidth(
                  workbenchRef.current ? gridContentWidth(workbenchRef.current) : 1200,
                  cur.left,
                  320,
                ),
              }))
            }
          />

          <aside className="right-panel">
            <div className="project-info" title={current?.path}>
              <strong>{current?.name}</strong>
              <span className="muted">{current?.path}</span>
            </div>
            <FileTree />
            <GitPanel />
          </aside>
        </>
      )}
      {menu && (
        <div
          className="context-menu"
          role="menu"
          style={{ left: menu.x, top: menu.y }}
          onContextMenu={(e) => e.preventDefault()}
        >
          {menu.items.map((item, i) => (
            <button
              key={i}
              type="button"
              role="menuitem"
              className="context-menu-item"
              disabled={item.disabled}
              onClick={() => {
                setMenu(null);
                item.onClick();
              }}
            >
              {item.label}
            </button>
          ))}
        </div>
      )}
      {quickOpen && (
        <div className="settings-overlay" onClick={() => setQuickOpen(false)}>
          <div className="settings-modal quick-open" onClick={(e) => e.stopPropagation()}>
            <input
              autoFocus
              value={query}
              placeholder={t("quickOpen.placeholder")}
              onChange={(e) => setQuery(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === "Enter") {
                  const first = quickResults[0];
                  if (first) {
                    void openFile(first.path);
                    setQuickOpen(false);
                  }
                } else if (e.key === "Escape") {
                  setQuickOpen(false);
                }
              }}
            />
            <ul className="quick-open-list">
              {quickResults.map((r) => (
                <li key={r.path}>
                  <button
                    className="link"
                    onClick={() => {
                      void openFile(r.path);
                      setQuickOpen(false);
                    }}
                  >
                    {r.path}
                  </button>
                </li>
              ))}
              {query.length >= 2 && quickResults.length === 0 && (
                <li className="muted">{t("quickOpen.empty")}</li>
              )}
            </ul>
          </div>
        </div>
      )}
    </div>
  );
}
