/**
 * 欢迎页：未打开项目时的首屏，提供打开项目入口、最近项目列表与 Agent 安装 / 登录状态概览。
 *
 * @author chiangyang
 */
import { useEffect } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import { t } from "../i18n";
import markUrl from "../assets/mark.svg";
import { useAppStore } from "../stores/app-store";

/**
 * 欢迎页组件：打开项目后由工作台取代；最近项目中路径已不存在的条目标红且禁止点击。
 *
 * @author chiangyang
 */
export default function WelcomeView() {
  const { projects, agents, refreshProjects, openProject, removeRecent, loadSettings } =
    useAppStore();

  // agents 的探测（要启动 CLI 子进程）只在 App 挂载时由 App.tsx 触发一次，这里不重复
  useEffect(() => {
    void refreshProjects();
    void loadSettings();
  }, [refreshProjects, loadSettings]);

  /**
   * 弹出目录选择对话框并打开所选项目；用户取消（返回 null）时直接忽略。
   *
   * @author chiangyang
   */
  const pickFolder = async () => {
    const selected = await open({ directory: true, multiple: false });
    if (typeof selected === "string" && selected.length > 0) {
      await openProject(selected);
    }
  };

  return (
    <div className="welcome">
      <div className="welcome-hero">
        <img className="welcome-mark" src={markUrl} alt="" aria-hidden />
        <h1 className="welcome-title">{t("app.name")}</h1>
        <p className="welcome-subtitle">{t("empty.project")}</p>
        <button className="btn primary welcome-cta" onClick={pickFolder}>
          {t("action.openProject")}
        </button>
      </div>

      <section className="welcome-section">
        <h2>{t("nav.recentProjects")}</h2>
        {projects.length === 0 ? (
          <p className="muted">{t("welcome.noRecent")}</p>
        ) : (
          <ul className="recent-list">
            {projects.map((p) => (
              <li key={p.id} className={`recent-item${p.exists ? "" : " missing"}`}>
                <button
                  className="recent-open"
                  disabled={!p.exists}
                  onClick={() => void openProject(p.path)}
                  title={p.path}
                >
                  <span className="recent-name">{p.name}</span>
                  <span className="recent-path">{p.path}</span>
                </button>
                {!p.exists && <span className="badge danger">{t("project.notFound")}</span>}
                <button className="btn ghost small" onClick={() => void removeRecent(p.id)}>
                  {t("action.remove")}
                </button>
              </li>
            ))}
          </ul>
        )}
      </section>

      <section className="welcome-section">
        <h2>{t("welcome.agents")}</h2>
        <ul className="agent-list">
          {agents.map((a) => (
            <li key={a.id}>
              <span
                className={`dot ${
                  a.installed ? (a.login === "yes" ? "ok" : a.login === "no" ? "danger" : "warn") : "off"
                }`}
              />
              <strong>{a.id}</strong>
              {a.installed ? (
                <>
                  {a.version ? (
                    <span className="muted">{a.version}</span>
                  ) : (
                    <span className="badge warn">{t("agent.detectFailed")}</span>
                  )}
                  {a.login === "no" && <span className="badge danger">{t("agent.notLoggedIn")}</span>}
                  {a.login === "unknown" && <span className="badge warn">{t("agent.loginUnknown")}</span>}
                </>
              ) : (
                <span className="badge">{t("agent.notInstalled")}</span>
              )}
            </li>
          ))}
        </ul>
      </section>
    </div>
  );
}
