/**
 * 内置终端视图：前端 xterm.js 对接 Tauri 端 pty，多标签各自持有独立会话，非激活标签隐藏不卸载。
 *
 * @author chiangyang
 */
import { useEffect, useRef } from "react";
import { Terminal } from "@xterm/xterm";
import { FitAddon } from "@xterm/addon-fit";
import "@xterm/xterm/css/xterm.css";
import { listen } from "@tauri-apps/api/event";
import { t } from "../i18n";
import { call } from "../lib/ipc";
import { useAppStore } from "../stores/app-store";
import { useTerminalStore } from "../stores/terminal-store";

/**
 * 单个终端的 xterm + pty 实例；非激活时隐藏但保持挂载，切换标签不丢 shell 状态。
 * 生命周期与 `projectId` 绑定：项目变化时整体销毁重建。
 *
 * @param projectId 当前项目 id，后端据此决定 shell 工作目录；null 表示未打开项目
 * @param active 是否为当前激活标签，控制显示与 fit 时机
 *
 * @author chiangyang
 */
function TerminalPane({ projectId, active }: { projectId: number | null; active: boolean }) {
  const hostRef = useRef<HTMLDivElement | null>(null);
  const termRef = useRef<Terminal | null>(null);
  const fitRef = useRef<FitAddon | null>(null);
  const keyRef = useRef<string | null>(null);

  /**
   * 按容器尺寸适配终端行列，并把新尺寸同步给后端 pty；容器尚不可见导致 fit 抛错时直接忽略。
   *
   * @author chiangyang
   */
  const fitNow = () => {
    const term = termRef.current;
    const fit = fitRef.current;
    if (!term || !fit) return;
    try {
      fit.fit();
    } catch {
      return;
    }
    if (keyRef.current) {
      void call("terminal_resize", {
        terminalKey: keyRef.current,
        cols: term.cols,
        rows: term.rows,
      }).catch(() => undefined);
    }
  };

  useEffect(() => {
    let unlistenOutput: (() => void) | null = null;
    let unlistenClosed: (() => void) | null = null;
    let dataDisposable: { dispose(): void } | null = null;
    let resizeObserver: ResizeObserver | null = null;
    let cancelled = false;

    /** 创建 xterm 实例、打开后端 pty 并接通输出 / 关闭 / 输入事件。 @author chiangyang */
    const setup = async () => {
      const el = hostRef.current;
      if (!el) return;
      const term = new Terminal({
        fontSize: 12,
        cursorBlink: true,
        convertEol: false,
        theme: { background: "#0d1117", foreground: "#e6edf3" },
      });
      const fit = new FitAddon();
      term.loadAddon(fit);
      term.open(el);
      termRef.current = term;
      fitRef.current = fit;
      try {
        fit.fit();
      } catch {
        /* 容器尺寸未就绪 */
      }
      try {
        const res = await call<{ terminalKey: string }>("terminal_open", {
          projectId,
          cols: term.cols,
          rows: term.rows,
        });
        // terminal_open 是异步的：若组件在返回前已卸载，立刻关掉刚开的 pty，避免泄漏
        if (cancelled) {
          void call("terminal_close", { terminalKey: res.terminalKey }).catch(() => undefined);
          return;
        }
        keyRef.current = res.terminalKey;
        // 输出 / 关闭事件是全局广播，按 terminalKey 过滤出本实例的消息
        unlistenOutput = await listen<{ terminalKey: string; data: string }>(
          "terminal://output",
          (e) => {
            if (e.payload.terminalKey === keyRef.current && termRef.current) {
              termRef.current.write(e.payload.data);
            }
          },
        );
        unlistenClosed = await listen<{ terminalKey: string; reason: string }>(
          "terminal://closed",
          (e) => {
            if (e.payload.terminalKey === keyRef.current && termRef.current) {
              termRef.current.writeln(`\r\n[${e.payload.reason}]`);
            }
          },
        );
        dataDisposable = term.onData((data) => {
          if (keyRef.current) {
            void call("terminal_write", { terminalKey: keyRef.current, data }).catch(
              () => undefined,
            );
          }
        });
        resizeObserver = new ResizeObserver(() => fitNow());
        resizeObserver.observe(el);
      } catch (e) {
        const msg = (e as { message?: string })?.message ?? String(e);
        term.writeln(msg);
      }
    };
    void setup();

    return () => {
      // 先置 cancelled 再同步清理，防止 setup 中晚到的 await 继续注册监听
      cancelled = true;
      resizeObserver?.disconnect();
      dataDisposable?.dispose();
      unlistenOutput?.();
      unlistenClosed?.();
      if (keyRef.current) {
        void call("terminal_close", { terminalKey: keyRef.current }).catch(() => undefined);
        keyRef.current = null;
      }
      termRef.current?.dispose();
      termRef.current = null;
      fitRef.current = null;
    };
  }, [projectId]);

  // 标签重新显示时容器刚从 display:none 切回，等一帧布局稳定后再 fit
  useEffect(() => {
    if (!active) return;
    const raf = requestAnimationFrame(fitNow);
    return () => cancelAnimationFrame(raf);
  }, [active]);

  return (
    <div
      className="terminal-host"
      ref={hostRef}
      style={active ? undefined : { display: "none" }}
    />
  );
}

/**
 * 内置终端：xterm.js + Tauri 端 portable-pty，支持多终端标签。
 * 标签元数据由 `useTerminalStore` 管理，pty 生命周期在 `TerminalPane` 内。
 *
 * @author chiangyang
 */
export default function TerminalView() {
  const current = useAppStore((s) => s.current);
  const projectId = current?.id ?? null;
  const tabs = useTerminalStore((s) => s.tabs);
  const activeId = useTerminalStore((s) => s.activeId);
  const syncProject = useTerminalStore((s) => s.syncProject);
  const create = useTerminalStore((s) => s.create);
  const select = useTerminalStore((s) => s.select);
  const close = useTerminalStore((s) => s.close);
  const inited = useRef(false);

  // 切换项目时由 store 清空标签，各 TerminalPane 随 projectId 变化销毁重建
  useEffect(() => {
    syncProject(projectId);
  }, [projectId, syncProject]);

  // 首次挂载时若没有标签则自动建一个；inited 标记防止 StrictMode 双挂载下重复创建
  useEffect(() => {
    if (inited.current) return;
    inited.current = true;
    if (useTerminalStore.getState().tabs.length === 0) create();
  }, [create]);

  return (
    <div className="terminal-view">
      <div className="terminal-tabs">
        {tabs.map((tab) => (
          <div key={tab.id} className={`terminal-tab${tab.id === activeId ? " active" : ""}`}>
            <button
              type="button"
              className="terminal-tab-label"
              onClick={() => select(tab.id)}
            >
              {t("terminal.title", { n: tab.index })}
            </button>
            <button
              type="button"
              className="terminal-tab-close"
              title={t("ctx.closeTerminal")}
              aria-label={t("ctx.closeTerminal")}
              onClick={() => close(tab.id)}
            >
              ×
            </button>
          </div>
        ))}
        <button
          type="button"
          className="terminal-new"
          title={t("terminal.new")}
          aria-label={t("terminal.new")}
          onClick={() => create()}
        >
          +
        </button>
      </div>
      <div className="terminal-panes">
        {tabs.length === 0 ? (
          <div className="terminal-empty">{t("terminal.empty")}</div>
        ) : (
          tabs.map((tab) => (
            <TerminalPane key={tab.id} projectId={projectId} active={tab.id === activeId} />
          ))
        )}
      </div>
    </div>
  );
}
