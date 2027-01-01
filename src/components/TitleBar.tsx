/**
 * 自绘窗口标题栏：品牌图标、项目信息、Agent 状态、主题切换、快捷键 / 设置入口，
 * 以及 Windows/Linux 下的窗口控制钮（Mac 使用系统控制钮）。
 *
 * @author chiangyang
 */
import { useEffect, useState } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { t } from "../i18n";
import { call } from "../lib/ipc";
import markUrl from "../assets/mark.svg";
import { useAppStore } from "../stores/app-store";

/** 设置按钮的齿轮图标。 @author chiangyang */
function GearIcon() {
  return (
    <svg
      width="15"
      height="15"
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      strokeWidth="1.8"
      strokeLinecap="round"
      strokeLinejoin="round"
      aria-hidden
    >
      <circle cx="12" cy="12" r="3" />
      <path d="M19.4 15a1.65 1.65 0 0 0 .33 1.82l.06.06a2 2 0 1 1-2.83 2.83l-.06-.06a1.65 1.65 0 0 0-1.82-.33 1.65 1.65 0 0 0-1 1.51V21a2 2 0 1 1-4 0v-.09a1.65 1.65 0 0 0-1-1.51 1.65 1.65 0 0 0-1.82.33l-.06.06a2 2 0 1 1-2.83-2.83l.06-.06a1.65 1.65 0 0 0 .33-1.82 1.65 1.65 0 0 0-1.51-1H3a2 2 0 1 1 0-4h.09a1.65 1.65 0 0 0 1.51-1 1.65 1.65 0 0 0-.33-1.82l-.06-.06a2 2 0 1 1 2.83-2.83l.06.06a1.65 1.65 0 0 0 1.82.33h.01a1.65 1.65 0 0 0 1-1.51V3a2 2 0 1 1 4 0v.09a1.65 1.65 0 0 0 1 1.51 1.65 1.65 0 0 0 1.82-.33l.06-.06a2 2 0 1 1 2.83 2.83l-.06.06a1.65 1.65 0 0 0-.33 1.82v.01a1.65 1.65 0 0 0 1.51 1H21a2 2 0 1 1 0 4h-.09a1.65 1.65 0 0 0-1.51 1z" />
    </svg>
  );
}

/**
 * 主题按钮：浅色显示月亮（点击切深色），深色显示太阳（点击切浅色），与 TMD 一致。
 *
 * @author chiangyang
 */
function MoonIcon() {
  return (
    <svg
      width="16"
      height="16"
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      strokeWidth="1.8"
      strokeLinecap="round"
      strokeLinejoin="round"
      aria-hidden
    >
      <path d="M12 3a6 6 0 0 0 9 9 9 9 0 1 1-9-9Z" />
    </svg>
  );
}

/** 深色模式下主题按钮的太阳图标。 @author chiangyang */
function SunIcon() {
  return (
    <svg
      width="16"
      height="16"
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      strokeWidth="1.8"
      strokeLinecap="round"
      strokeLinejoin="round"
      aria-hidden
    >
      <circle cx="12" cy="12" r="4" />
      <path d="M12 2v2" />
      <path d="M12 20v2" />
      <path d="m4.93 4.93 1.41 1.41" />
      <path d="m17.66 17.66 1.41 1.41" />
      <path d="M2 12h2" />
      <path d="M20 12h2" />
      <path d="m6.34 17.66-1.41 1.41" />
      <path d="m19.07 4.93-1.41 1.41" />
    </svg>
  );
}

/** 快捷键帮助按钮的键盘图标。 @author chiangyang */
function KeyboardIcon() {
  return (
    <svg
      width="16"
      height="16"
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      strokeWidth="1.7"
      strokeLinecap="round"
      strokeLinejoin="round"
      aria-hidden
    >
      <rect x="2.5" y="6" width="19" height="12" rx="2" />
      <path d="M6 10h.01M10 10h.01M14 10h.01M18 10h.01M8 14h8" />
    </svg>
  );
}

/**
 * 判断事件目标是否为按钮 / 链接 / 输入框等交互控件（或标了 `data-no-drag` 的元素），
 * 用于让这些控件不触发标题栏拖拽。
 *
 * @param target 事件目标
 * @returns 是否交互控件
 *
 * @author chiangyang
 */
function isInteractive(target: EventTarget | null): boolean {
  const el = target as HTMLElement | null;
  return !!el?.closest("button, a, input, select, textarea, [data-no-drag]");
}

/**
 * 是否 Mac 平台（根据 `html` 元素上的 `platform-mac` 类判定）。
 *
 * @returns 是否 Mac
 *
 * @author chiangyang
 */
function isMacPlatform(): boolean {
  return typeof document !== "undefined" && document.documentElement.classList.contains("platform-mac");
}

/**
 * 自绘标题栏：整条可拖拽（按钮等交互控件除外），双击切换最大化。
 * 不显示产品名，只画图标；图标与主题按钮放在窗口控制钮的镜像边界处：
 * Mac 右侧为「主题 图标」，Windows/Linux 左侧为「图标 主题」。
 *
 * @author chiangyang
 */
export default function TitleBar({
  onOpenSettings,
  onOpenHelp,
}: {
  onOpenSettings: () => void;
  onOpenHelp: () => void;
}) {
  const { current, agents, closeProject, settings, updateSettings } = useAppStore();
  const claude = agents.find((a) => a.id === "claude");
  const mac = isMacPlatform();
  const [maximized, setMaximized] = useState(false);

  const themeSetting = settings?.appearance.theme ?? "system";
  // system 模式跟随系统深浅色偏好：渲染时读取一次 prefers-color-scheme
  const prefersDark =
    typeof window !== "undefined" &&
    (window.matchMedia?.("(prefers-color-scheme: dark)")?.matches ?? false);
  const isDark = themeSetting === "dark" || (themeSetting === "system" && prefersDark);
  /** 在深色 / 浅色之间切换并持久化到设置。 @author chiangyang */
  const toggleTheme = () => {
    void updateSettings({ appearance: { theme: isDark ? "light" : "dark" } });
  };

  useEffect(() => {
    // 非 Mac 平台自绘窗口控制钮，需跟踪最大化状态以切换「最大化 / 还原」图标；Mac 用系统控制钮无需跟踪
    if (mac) return;
    const win = getCurrentWindow();
    let unlisten: (() => void) | undefined;
    /** 查询窗口是否最大化并更新状态。 @author chiangyang */
    const refresh = () => {
      void win
        .isMaximized()
        .then(setMaximized)
        .catch(() => undefined);
    };
    refresh();
    // 借窗口 resize 时机刷新（最大化 / 还原都会触发 resize）
    win
      .onResized(refresh)
      .then((fn) => {
        unlisten = fn;
      })
      .catch(() => undefined);
    return () => unlisten?.();
  }, [mac]);

  /**
   * 标题栏按下：仅左键单击且目标不是交互控件时开始拖动窗口。
   *
   * @param e 鼠标事件
   *
   * @author chiangyang
   */
  const onMouseDown = (e: React.MouseEvent) => {
    // e.detail !== 1 过滤双击的第二次按下，避免双击切换最大化时又触发拖拽
    if (e.button !== 0 || e.detail !== 1) return;
    if (isInteractive(e.target)) return;
    void getCurrentWindow()
      .startDragging()
      .catch(() => undefined);
  };

  /**
   * 标题栏双击：切换最大化 / 还原。
   *
   * @param e 鼠标事件
   *
   * @author chiangyang
   */
  const onDoubleClick = (e: React.MouseEvent) => {
    if (isInteractive(e.target)) return;
    void call("win_max_toggle").catch(() => undefined);
  };

  // Agent 状态点：未安装 off；已登录 ok；未登录 danger；登录态未知 warn
  const dotClass = claude
    ? claude.installed
      ? claude.login === "yes"
        ? "ok"
        : claude.login === "no"
          ? "danger"
          : "warn"
      : "off"
    : "off";

  // 图标与主题按钮分别单独构造，便于按平台做镜像排列（见组件说明）
  const brandMark = (
    <div className="titlebar-brand" title={t("app.name")}>
      <img className="brand-mark" src={markUrl} alt="" aria-hidden />
    </div>
  );

  const themeToggle = (
    <button
      className="icon-btn theme-toggle"
      title={t("theme.toggle")}
      aria-label={t("theme.toggle")}
      onClick={toggleTheme}
    >
      {isDark ? <SunIcon /> : <MoonIcon />}
    </button>
  );

  const projectInfo = current && (
    <div className="titlebar-project">
      <button className="project-pill" onClick={() => closeProject()} title={current.path}>
        {current.name}
      </button>
      <span className="titlebar-path">{current.path}</span>
    </div>
  );

  const agentAndSettings = (
    <>
      {claude && (
        <span className="agent-chip">
          <span className={`dot ${dotClass}`} />
          {claude.installed ? (claude.version ?? claude.id) : t("agent.notInstalled")}
        </span>
      )}
      <button
        className="icon-btn"
        title={t("shortcuts.title")}
        aria-label={t("shortcuts.title")}
        onClick={onOpenHelp}
      >
        <KeyboardIcon />
      </button>
      <button
        className="icon-btn"
        title={t("action.settings")}
        aria-label={t("action.settings")}
        onClick={onOpenSettings}
      >
        <GearIcon />
      </button>
    </>
  );

  return (
    <header className="titlebar" onMouseDown={onMouseDown} onDoubleClick={onDoubleClick}>
      {mac ? (
        <>
          {projectInfo}
          <span className="spacer" />
          {agentAndSettings}
          <div className="titlebar-mirror">
            {themeToggle}
            {brandMark}
          </div>
        </>
      ) : (
        <>
          <div className="titlebar-mirror">
            {brandMark}
            {themeToggle}
          </div>
          {projectInfo}
          <span className="spacer" />
          {agentAndSettings}
          <div className="win-controls">
            <button
              className="win-btn"
              title={t("window.minimize")}
              aria-label={t("window.minimize")}
              onClick={() => void call("win_minimize").catch(() => undefined)}
            >
              <svg width="10" height="10" viewBox="0 0 10 10" aria-hidden="true">
                <path d="M0 5h10" stroke="currentColor" strokeWidth="1" />
              </svg>
            </button>
            <button
              className="win-btn"
              title={maximized ? t("window.restore") : t("window.maximize")}
              aria-label={maximized ? t("window.restore") : t("window.maximize")}
              onClick={() => void call("win_max_toggle").catch(() => undefined)}
            >
              {maximized ? (
                <svg
                  width="10"
                  height="10"
                  viewBox="0 0 10 10"
                  aria-hidden="true"
                  fill="none"
                  stroke="currentColor"
                  strokeWidth="1"
                >
                  <rect x="0.5" y="2.5" width="7" height="7" />
                  <path d="M2.5 2.5v-2h7v7h-2" />
                </svg>
              ) : (
                <svg
                  width="10"
                  height="10"
                  viewBox="0 0 10 10"
                  aria-hidden="true"
                  fill="none"
                  stroke="currentColor"
                  strokeWidth="1"
                >
                  <rect x="0.5" y="0.5" width="9" height="9" />
                </svg>
              )}
            </button>
            <button
              className="win-btn win-close"
              title={t("window.close")}
              aria-label={t("window.close")}
              onClick={() => void call("win_close").catch(() => undefined)}
            >
              <svg width="10" height="10" viewBox="0 0 10 10" aria-hidden="true">
                <path d="M0 0l10 10M10 0L0 10" stroke="currentColor" strokeWidth="1" />
              </svg>
            </button>
          </div>
        </>
      )}
    </header>
  );
}
