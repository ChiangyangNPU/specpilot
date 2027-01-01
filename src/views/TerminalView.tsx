import { useEffect, useRef } from "react";
import { Terminal } from "@xterm/xterm";
import { FitAddon } from "@xterm/addon-fit";
import "@xterm/xterm/css/xterm.css";
import { listen } from "@tauri-apps/api/event";
import { t } from "../i18n";
import { call } from "../lib/ipc";
import { useAppStore } from "../stores/app-store";
import { useTerminalStore } from "../stores/terminal-store";

/** 单个终端的 xterm + pty 实例；非激活时隐藏但保持挂载，切换标签不丢 shell 状态。 */
function TerminalPane({ projectId, active }: { projectId: number | null; active: boolean }) {
  const hostRef = useRef<HTMLDivElement | null>(null);
  const termRef = useRef<Terminal | null>(null);
  const fitRef = useRef<FitAddon | null>(null);
  const keyRef = useRef<string | null>(null);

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
        if (cancelled) {
          void call("terminal_close", { terminalKey: res.terminalKey }).catch(() => undefined);
          return;
        }
        keyRef.current = res.terminalKey;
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

/** 内置终端：xterm.js + Tauri 端 portable-pty，支持多终端标签。 */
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

  useEffect(() => {
    syncProject(projectId);
  }, [projectId, syncProject]);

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
