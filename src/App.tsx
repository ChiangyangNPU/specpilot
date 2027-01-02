/**
 * 应用根组件：组装标题栏、错误横幅、主视图（工作台 / 欢迎页）以及设置、快捷键帮助弹层，
 * 并在根上统一处理语言同步、深浅模式与主题预设、冷启动打点、更新前保存握手和全局快捷键。
 *
 * @author chiangyang
 */
import { useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import TitleBar from "./components/TitleBar";
import ShortcutHelp from "./components/ShortcutHelp";
import { getLanguage, normalizeLanguage, setLanguage } from "./i18n";
import { hotkeyOf } from "./lib/hotkeys";
import { call } from "./lib/ipc";
import { applyThemePreset } from "./lib/theme-presets";
import { useAppStore } from "./stores/app-store";
import { subscribeUpdateEvents } from "./stores/update-store";
import SettingsView from "./views/SettingsView";
import WelcomeView from "./views/WelcomeView";
import Workbench from "./views/Workbench";

/**
 * 应用根组件：有当前项目时渲染工作台，否则渲染欢迎页；设置与帮助弹层二者互斥。
 *
 * @author chiangyang
 */
export default function App() {
  const { current, settings, error, setError, refreshAgents, loadSettings } = useAppStore();
  const [showSettings, setShowSettings] = useState(false);
  const [showHelp, setShowHelp] = useState(false);

  // 语言：settings.language 是持久化来源；在渲染子树前同步到 i18n 模块，切语言立即生效
  // 放在渲染期而非 useEffect：i18n 语言是模块级变量，setLanguage 不会触发重渲染，必须赶在子树渲染前切换
  const language = normalizeLanguage(settings?.language);
  if (getLanguage() !== language) setLanguage(language);

  useEffect(() => {
    void refreshAgents();
    void loadSettings();
  }, [refreshAgents, loadSettings]);

  // 深浅模式：system 跟随系统并监听系统切换，dark/light 显式设置 data-theme
  useEffect(() => {
    const theme = settings?.appearance.theme ?? "system";
    const root = document.documentElement;
    if (theme === "system") {
      const mq = window.matchMedia?.("(prefers-color-scheme: dark)");
      const apply = () =>
        root.setAttribute("data-theme", mq?.matches ? "dark" : "light");
      apply();
      if (!mq?.addEventListener) return;
      mq.addEventListener("change", apply);
      return () => mq.removeEventListener("change", apply);
    }
    root.setAttribute("data-theme", theme);
  }, [settings]);

  // 主题预设（7 套配色）：挂在 html[data-preset]，与深浅模式正交
  useEffect(() => {
    applyThemePreset(settings?.appearance.themePreset ?? "default");
  }, [settings]);

  // 冷启动打点：首帧渲染完成后通知后端记录耗时（TC-84 / perf-smoke）
  useEffect(() => {
    const raf = requestAnimationFrame(() => {
      void call("report_ready").catch(() => undefined);
    });
    // 清理时取消尚未触发的帧：StrictMode 开发期双挂载也只会真正上报一次
    return () => cancelAnimationFrame(raf);
  }, []);

  // 更新状态订阅 + 更新重启前的「保存并重启」握手（保存全部未保存标签后回执）
  useEffect(() => {
    const unsubscribe = subscribeUpdateEvents();
    let unlistenSave: (() => void) | undefined;
    let cancelled = false;
    /** 注册「保存并重启」监听：逐个保存脏标签，再按是否仍有脏标签回执后端。 @author chiangyang */
    const setupSave = async () => {
      try {
        const fn = await listen("update://save-request", async () => {
          const s = useAppStore.getState();
          for (const tab of s.tabs.filter((tab) => tab.dirty)) {
            await s.saveFile(tab.path);
          }
          // 回执按保存后的实际状态判定：仍有脏标签即视为保存失败
          const ok = !useAppStore.getState().tabs.some((tab) => tab.dirty);
          void call("update_save_result", { ok }).catch(() => undefined);
        });
        // listen 是异步注册：若组件在注册完成前已卸载，立刻注销以免泄漏监听
        if (cancelled) fn();
        else unlistenSave = fn;
      } catch {
        /* 非 Tauri 环境忽略 */
      }
    };
    void setupSave();
    return () => {
      unsubscribe();
      cancelled = true;
      unlistenSave?.();
    };
  }, []);

  useEffect(() => {
    /** 全局快捷键分发：`settings` 与 `help` 互斥切换，`escape` 两者都关。 @author chiangyang */
    const onKey = (e: KeyboardEvent) => {
      const hk = hotkeyOf({
        key: e.key,
        metaKey: e.metaKey,
        ctrlKey: e.ctrlKey,
        shiftKey: e.shiftKey,
        altKey: e.altKey,
      });
      if (hk === "settings") {
        e.preventDefault();
        setShowHelp(false);
        setShowSettings((v) => !v);
      } else if (hk === "help") {
        e.preventDefault();
        setShowSettings(false);
        setShowHelp((v) => !v);
      } else if (hk === "escape") {
        setShowSettings(false);
        setShowHelp(false);
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);

  return (
    <div className="app-shell">
      <TitleBar
        onOpenSettings={() => {
          setShowHelp(false);
          setShowSettings(true);
        }}
        onOpenHelp={() => {
          setShowSettings(false);
          setShowHelp(true);
        }}
      />

      {error && (
        <div className="error-banner">
          <span>{error}</span>
          <button className="btn ghost small" onClick={() => setError(null)}>
            ×
          </button>
        </div>
      )}

      {current ? <Workbench /> : <WelcomeView />}

      {showSettings && <SettingsView onClose={() => setShowSettings(false)} />}
      {showHelp && <ShortcutHelp onClose={() => setShowHelp(false)} />}
    </div>
  );
}
