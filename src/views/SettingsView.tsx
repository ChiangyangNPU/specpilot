import { useCallback, useEffect, useRef, useState, type MouseEvent } from "react";
import { openUrl } from "@tauri-apps/plugin-opener";
import { call } from "../lib/ipc";
import { LANGUAGES, normalizeLanguage, t, type MessageKey } from "../i18n";
import type { AppError } from "../lib/types";
import { confirmDanger } from "../lib/confirm";
import { THEME_CARDS, type ThemeCard } from "../lib/theme-presets";
import { activeSectionAt } from "../lib/scroll-spy";
import { useAppStore } from "../stores/app-store";
import { useUpdateStore } from "../stores/update-store";

interface SkillStatus {
  state: string;
  source: { kind: string; url?: string; branch?: string; dir?: string; mirror?: string } | null;
  commit: string | null;
  commitDate: string | null;
  update: string;
  errors: { url: string; branch: string; code: string; params: Record<string, unknown> }[];
  dir?: string | null;
}

interface PipelineSummary {
  id: string;
  name: string;
  version: string;
  enabled: boolean;
  builtin: boolean;
  valid: boolean;
  errors: { code: string; line: number | null; col: number | null; fieldPath: string | null }[];
}

interface EditingPipeline {
  id: string;
  name: string;
  builtin: boolean;
  toml: string;
}

const NEW_PIPELINE_TOML = `[meta]
id = "my-pipeline"
name = "My Pipeline"
version = "0.1.0"
max_fix_rounds = 2
enabled = true

[[stages]]
id = "requirements"
name = "Requirements"
kind = "agent"
outputs = ["docs/01-srs.md"]
prompt = "Write docs/01-srs.md for: {{requirement}}"
`;

type SectionId = "appearance" | "agents" | "skill" | "pipelines" | "general" | "update" | "about";

const NAV_SECTIONS: { id: SectionId; target: string; labelKey: MessageKey }[] = [
  { id: "appearance", target: "sec-appearance", labelKey: "settings.nav.appearance" },
  { id: "agents", target: "sec-agents", labelKey: "settings.nav.agents" },
  { id: "skill", target: "sec-skill", labelKey: "settings.nav.skill" },
  { id: "pipelines", target: "sec-pipelines", labelKey: "settings.nav.pipelines" },
  { id: "general", target: "sec-general", labelKey: "settings.nav.general" },
  { id: "update", target: "sec-update", labelKey: "settings.nav.update" },
  { id: "about", target: "sec-about", labelKey: "settings.nav.about" },
];

const THEME_MODES: { value: "system" | "light" | "dark"; labelKey: MessageKey }[] = [
  { value: "system", labelKey: "settings.theme.system" },
  { value: "light", labelKey: "settings.theme.light" },
  { value: "dark", labelKey: "settings.theme.dark" },
];

const THIRD_PARTY: { name: string; url: string; license: string }[] = [
  { name: "Tauri", url: "https://github.com/tauri-apps/tauri/blob/dev/LICENSE", license: "MIT / Apache-2.0" },
  { name: "React", url: "https://github.com/facebook/react", license: "MIT" },
  { name: "CodeMirror", url: "https://github.com/codemirror/dev/blob/main/LICENSE", license: "MIT" },
  { name: "xterm.js", url: "https://github.com/xtermjs/xterm.js", license: "MIT" },
  { name: "Zustand", url: "https://github.com/pmndrs/zustand", license: "MIT" },
  {
    name: "react-markdown",
    url: "https://github.com/remarkjs/react-markdown/blob/main/license",
    license: "MIT",
  },
  {
    name: "remark-gfm",
    url: "https://github.com/remarkjs/remark-gfm/blob/main/license",
    license: "MIT",
  },
  {
    name: "rehype-highlight",
    url: "https://github.com/rehypejs/rehype-highlight/blob/main/license",
    license: "MIT",
  },
  {
    name: "highlight.js",
    url: "https://github.com/highlightjs/highlight.js/blob/main/LICENSE",
    license: "BSD-3-Clause",
  },
  { name: "rusqlite", url: "https://github.com/rusqlite/rusqlite", license: "MIT" },
  { name: "portable-pty", url: "https://github.com/wez/wezterm", license: "MIT" },
];

function CloseIcon() {
  return (
    <svg width="14" height="14" viewBox="0 0 14 14" aria-hidden fill="none" stroke="currentColor" strokeWidth="1.6" strokeLinecap="round">
      <path d="M2 2l10 10M12 2L2 12" />
    </svg>
  );
}

function skillStateLabel(state: string): string {
  if (state === "ready") return t("settings.skill.ready");
  if (state === "failed") return t("settings.skill.failed");
  return t("settings.skill.notReady");
}

export default function SettingsView({ onClose }: { onClose: () => void }) {
  const { settings, agents, updateSettings, refreshAgents } = useAppStore();
  const updateStatus = useUpdateStore((s) => s.status);
  const checkUpdate = useUpdateStore((s) => s.check);
  const downloadUpdate = useUpdateStore((s) => s.download);
  const installUpdate = useUpdateStore((s) => s.install);

  const updateBusy = updateStatus.status === "checking" || updateStatus.status === "downloading";
  const updateStatusText = (() => {
    switch (updateStatus.status) {
      case "idle":
        return "";
      case "checking":
        return t("settings.updateChecking");
      case "available":
        return t("settings.updateAvailable", { version: updateStatus.version });
      case "not-available":
        return t("settings.updateNotAvailable");
      case "downloading":
        return t("settings.updateDownloading", {
          percent: Math.round(updateStatus.percent ?? 0),
        });
      case "downloaded":
        return t("settings.updateDownloaded");
      case "error":
        return t("settings.updateError", { message: updateStatus.message });
    }
  })();
  const [active, setActive] = useState<SectionId>("appearance");
  const modalRef = useRef<HTMLDivElement | null>(null);
  const headerRef = useRef<HTMLDivElement | null>(null);
  const contentRef = useRef<HTMLDivElement | null>(null);

  // 标题栏拖拽移动弹窗（TMD 同款：首次拖动从 flex 居中切到 fixed，限位在视口内）
  useEffect(() => {
    const modal = modalRef.current;
    const header = headerRef.current;
    if (!modal || !header) return;
    let dragging = false;
    let startX = 0;
    let startY = 0;
    let startLeft = 0;
    let startTop = 0;
    const onDown = (e: PointerEvent) => {
      if (e.button !== 0) return;
      const target = e.target as Element | null;
      if (target && target.closest("[data-no-drag]")) return;
      const rect = modal.getBoundingClientRect();
      modal.style.position = "fixed";
      modal.style.margin = "0";
      modal.style.left = `${rect.left}px`;
      modal.style.top = `${rect.top}px`;
      dragging = true;
      startX = e.clientX;
      startY = e.clientY;
      startLeft = rect.left;
      startTop = rect.top;
      header.setPointerCapture(e.pointerId);
      e.preventDefault();
    };
    const onMove = (e: PointerEvent) => {
      if (!dragging) return;
      const left = Math.min(
        Math.max(startLeft + e.clientX - startX, 0),
        Math.max(window.innerWidth - modal.offsetWidth, 0),
      );
      const top = Math.min(
        Math.max(startTop + e.clientY - startY, 0),
        Math.max(window.innerHeight - modal.offsetHeight, 0),
      );
      modal.style.left = `${left}px`;
      modal.style.top = `${top}px`;
    };
    const onUp = () => {
      dragging = false;
    };
    header.addEventListener("pointerdown", onDown);
    header.addEventListener("pointermove", onMove);
    header.addEventListener("pointerup", onUp);
    header.addEventListener("pointercancel", onUp);
    return () => {
      header.removeEventListener("pointerdown", onDown);
      header.removeEventListener("pointermove", onMove);
      header.removeEventListener("pointerup", onUp);
      header.removeEventListener("pointercancel", onUp);
    };
  }, []);

  // 滚动联动：高亮当前所在分类
  const onContentScroll = () => {
    const content = contentRef.current;
    if (!content) return;
    const offsets: { id: string; top: number }[] = [];
    for (const nav of NAV_SECTIONS) {
      const el = content.querySelector<HTMLElement>(`#${nav.target}`);
      if (el) offsets.push({ id: nav.id, top: el.offsetTop });
    }
    const next = activeSectionAt(
      offsets,
      content.scrollTop,
      content.clientHeight,
      content.scrollHeight,
    ) as SectionId;
    if (next && next !== active) setActive(next);
  };

  const jumpTo = (id: SectionId) => {
    const content = contentRef.current;
    const nav = NAV_SECTIONS.find((n) => n.id === id);
    if (!content || !nav) return;
    const el = content.querySelector<HTMLElement>(`#${nav.target}`);
    if (!el) return;
    setActive(id);
    content.scrollTo({ top: el.offsetTop, behavior: "smooth" });
  };

  // ----- Skill 状态 -----
  const [skill, setSkill] = useState<SkillStatus | null>(null);
  const [skillBusy, setSkillBusy] = useState(false);
  const [updateInfo, setUpdateInfo] = useState<string>("");
  const [localDir, setLocalDir] = useState("");
  const [skillError, setSkillError] = useState<string>("");

  const refreshSkill = useCallback(async () => {
    try {
      setSkill(await call<SkillStatus>("get_skill_status"));
    } catch (e) {
      setSkillError(String((e as { message?: string })?.message ?? e));
    }
  }, []);

  // ----- 流水线列表 -----
  const [pipelines, setPipelines] = useState<PipelineSummary[]>([]);
  const [editing, setEditing] = useState<EditingPipeline | null>(null);
  const [saveErrors, setSaveErrors] = useState<string[]>([]);
  const [pipelineError, setPipelineError] = useState<string>("");

  const loadPipelines = useCallback(async () => {
    try {
      setPipelines(await call<PipelineSummary[]>("list_pipelines", {}));
    } catch (e) {
      setPipelineError(String((e as { message?: string })?.message ?? e));
    }
  }, []);

  useEffect(() => {
    void refreshSkill();
    void loadPipelines();
  }, [refreshSkill, loadPipelines]);

  const onPullSkill = async () => {
    setSkillBusy(true);
    setSkillError("");
    try {
      const st = await call<SkillStatus>("pull_skill");
      setSkill(st);
    } catch (e) {
      setSkillError(String((e as { message?: string })?.message ?? e));
    } finally {
      setSkillBusy(false);
    }
  };

  const onCheckUpdate = async () => {
    setSkillError("");
    try {
      const res = await call<{ state: string; remoteCommit?: string | null }>("check_skill_update");
      setUpdateInfo(res.state);
      await refreshSkill();
    } catch (e) {
      const err = e as AppError;
      setSkillError(`${err.code}: ${err.message}`);
    }
  };

  const onSetLocal = async () => {
    setSkillError("");
    try {
      const st = await call<SkillStatus>("set_skill_source", {
        source: { kind: "local", dir: localDir.trim() },
      });
      setSkill(st);
    } catch (e) {
      const err = e as AppError;
      setSkillError(`${err.code}: ${err.message}`);
    }
  };

  const openEdit = async (id: string) => {
    setSaveErrors([]);
    try {
      const p = await call<{ id: string; name: string; builtin: boolean; toml: string }>("get_pipeline", {
        id,
      });
      setEditing(p);
    } catch (e) {
      setPipelineError(String((e as { message?: string })?.message ?? e));
    }
  };

  const onSavePipeline = async () => {
    if (!editing) return;
    setSaveErrors([]);
    try {
      await call("save_pipeline", { tomlText: editing.toml });
      setEditing(null);
      await loadPipelines();
    } catch (e) {
      const err = e as AppError;
      const details = err.details as
        | { errors?: { code: string; line: number | null; col: number | null; fieldPath: string | null }[] }
        | undefined;
      if (details?.errors?.length) {
        setSaveErrors(
          details.errors.map(
            (x) =>
              `${x.code}${x.line ? ` @${x.line}:${x.col ?? 1}` : ""}${x.fieldPath ? ` (${x.fieldPath})` : ""}`,
          ),
        );
      } else {
        setSaveErrors([`${err.code}: ${err.message}`]);
      }
    }
  };

  const onDuplicate = async (p: PipelineSummary) => {
    setPipelineError("");
    try {
      await call("duplicate_pipeline", {
        sourceId: p.id,
        newId: `${p.id}-copy`,
        newName: `${p.name} ${t("settings.pipelines.copySuffix")}`,
      });
      await loadPipelines();
    } catch (e) {
      const err = e as AppError;
      setPipelineError(`${err.code}: ${err.message}`);
    }
  };

  const onToggle = async (p: PipelineSummary) => {
    setPipelineError("");
    try {
      await call("set_pipeline_enabled", { id: p.id, enabled: !p.enabled });
      await loadPipelines();
    } catch (e) {
      const err = e as AppError;
      setPipelineError(`${err.code}: ${err.message}`);
    }
  };

  const onPermissionChange = async (agentId: string, permission: string) => {
    const agent = agents.find((a) => a.id === agentId);
    if (permission === "full_auto" && !confirmDanger(t("confirm.fullAuto"))) return;
    try {
      await call("set_agent_settings", {
        agentId,
        settings: {
          model: agent?.settings?.model ?? null,
          permission,
          path: agent?.settings?.path ?? null,
        },
      });
      await refreshAgents();
    } catch (e) {
      setSkillError(String((e as { message?: string })?.message ?? e));
    }
  };

  const onPickThemeCard = (card: ThemeCard) => {
    void updateSettings({
      appearance: { theme: card.theme, themePreset: card.preset },
    });
  };

  // 外链统一交给系统默认程序（插件 opener，capability 已放行 http/https/mailto）
  const openExternal = (e: MouseEvent<HTMLAnchorElement>) => {
    e.preventDefault();
    const href = e.currentTarget.getAttribute("href");
    if (!href) return;
    void openUrl(href).catch(() => {
      window.open(href, "_blank");
    });
  };

  const header = (
    <div className="settings-header" ref={headerRef}>
      <span className="settings-title">{t("settings.title")}</span>
      <button
        className="icon-btn"
        data-no-drag
        title={t("action.close")}
        aria-label={t("action.close")}
        onClick={onClose}
      >
        <CloseIcon />
      </button>
    </div>
  );

  const activeCardId = !settings
    ? "default"
    : settings.appearance.themePreset !== "default"
      ? settings.appearance.themePreset
      : settings.appearance.theme === "dark"
        ? "dark"
        : "default";

  return (
    <div className="settings-overlay" onClick={onClose}>
      <div className="settings-modal" ref={modalRef} onClick={(e) => e.stopPropagation()}>
        {header}
        <div className="settings-body">
          <nav className="settings-nav" aria-label={t("settings.title")}>
            {NAV_SECTIONS.map((item) => (
              <button
                key={item.id}
                type="button"
                className={`settings-nav-item${active === item.id ? " active" : ""}`}
                onClick={() => jumpTo(item.id)}
              >
                {t(item.labelKey)}
              </button>
            ))}
          </nav>

          <div className="settings-content" ref={contentRef} onScroll={onContentScroll}>
            {!settings && <p className="muted">…</p>}
            {settings && (
              <>
                <section id="sec-appearance" className="settings-section">
                  <div className="settings-label">{t("settings.presetLabel")}</div>
                  <div className="theme-cards">
                    {THEME_CARDS.map((card) => {
                      const isActive = card.id === activeCardId;
                      return (
                        <label key={card.id} className={`theme-card${isActive ? " active" : ""}`}>
                          <input
                            type="radio"
                            name="theme-preset"
                            checked={isActive}
                            onChange={() => onPickThemeCard(card)}
                          />
                          <span className={`theme-preview ${card.previewClass}`}>
                            <i />
                            <i />
                            <i />
                          </span>
                          <span className="theme-card-name">{t(card.nameKey as MessageKey)}</span>
                        </label>
                      );
                    })}
                  </div>
                  <div className="settings-hint">{t("settings.presetHint")}</div>
                  <div className="settings-label sub">{t("settings.themeMode")}</div>
                  <div className="chip-group">
                    {THEME_MODES.map((m) => (
                      <button
                        key={m.value}
                        type="button"
                        className={`chip-btn${settings.appearance.theme === m.value ? " active" : ""}`}
                        onClick={() => void updateSettings({ appearance: { theme: m.value } })}
                      >
                        {t(m.labelKey)}
                      </button>
                    ))}
                  </div>
                  <div className="settings-label sub">{t("settings.fontSize")}</div>
                  <div className="form-row">
                    <span className="muted">{t("settings.fontSizeHint")}</span>
                    <input
                      type="number"
                      min={10}
                      max={20}
                      value={settings.appearance.editorFontSize}
                      onChange={(e) =>
                        void updateSettings({
                          appearance: { editorFontSize: Number(e.target.value) },
                        })
                      }
                    />
                  </div>
                </section>

                <section id="sec-agents" className="settings-section">
                  <div className="settings-label">{t("settings.agents")}</div>
                  <ul className="agent-list">
                    {agents.map((a) => (
                      <li key={a.id}>
                        <strong>{a.id}</strong>{" "}
                        {a.installed ? (
                          <>
                            {a.version ? (
                              <span className="badge ok">{a.version}</span>
                            ) : (
                              <span className="badge warn">{t("agent.detectFailed")}</span>
                            )}
                            {a.login === "no" && (
                              <span className="badge danger">{t("agent.notLoggedIn")}</span>
                            )}
                            {a.login === "unknown" && (
                              <span className="badge warn">{t("agent.loginUnknown")}</span>
                            )}
                            {a.sandbox === "unavailable" && (
                              <span className="badge warn">{t("agent.sandboxUnavailable")}</span>
                            )}
                          </>
                        ) : (
                          <span className="badge">{t("agent.notInstalled")}</span>
                        )}
                        <select
                          value={a.settings?.permission ?? "workspace_auto"}
                          onChange={(e) => void onPermissionChange(a.id, e.target.value)}
                        >
                          <option value="workspace_auto">{t("agent.permission.workspaceAuto")}</option>
                          <option value="full_auto">{t("agent.permission.fullAuto")}</option>
                        </select>
                      </li>
                    ))}
                  </ul>
                  <div className="settings-actions">
                    <button className="btn ghost small" onClick={() => void refreshAgents()}>
                      {t("action.refresh")}
                    </button>
                  </div>
                </section>

                <section id="sec-skill" className="settings-section">
                  <div className="settings-label">{t("settings.skill")}</div>
                  <div className="form-row">
                    <span>
                      {t("settings.skill.source")}:{" "}
                      {skill?.source
                        ? skill.source.kind === "local"
                          ? skill.source.dir
                          : `${skill.source.url ?? ""} (${skill.source.branch ?? ""})`
                        : "—"}
                    </span>
                    <span
                      className={`badge ${
                        skill?.state === "ready" ? "ok" : skill?.state === "failed" ? "danger" : ""
                      }`}
                    >
                      {skillStateLabel(skill?.state ?? "not_ready")}
                    </span>
                  </div>
                  {skill?.commit && (
                    <div className="form-row">
                      <span className="muted">
                        {t("settings.skill.commit")}: {(skill.commit ?? "").slice(0, 7)} ·{" "}
                        {skill.commitDate ?? ""}
                      </span>
                      {skill.update === "update_available" && (
                        <span className="badge warn">{t("settings.skill.updateAvailable")}</span>
                      )}
                      {updateInfo === "up_to_date" && (
                        <span className="badge ok">{t("settings.skill.upToDate")}</span>
                      )}
                    </div>
                  )}
                  <div className="settings-actions">
                    <button
                      className="btn primary small"
                      disabled={skillBusy}
                      onClick={() => void onPullSkill()}
                    >
                      {t("settings.skill.pull")}
                    </button>
                    <button className="btn small" onClick={() => void onCheckUpdate()}>
                      {t("settings.skill.checkUpdate")}
                    </button>
                    <button className="btn ghost small" onClick={() => void refreshSkill()}>
                      {t("settings.skill.refresh")}
                    </button>
                  </div>
                  <div className="form-row">
                    <input
                      className="grow"
                      value={localDir}
                      placeholder={t("settings.skill.localPlaceholder")}
                      onChange={(e) => setLocalDir(e.target.value)}
                    />
                    <button
                      className="btn small"
                      disabled={!localDir.trim()}
                      onClick={() => void onSetLocal()}
                    >
                      {t("settings.skill.setLocal")}
                    </button>
                  </div>
                  {skill?.errors && skill.errors.length > 0 && (
                    <ul className="gate-list">
                      {skill.errors.map((err, i) => (
                        <li key={i} className="fail">
                          <span className="badge">{err.code}</span> {err.url} ({err.branch})
                        </li>
                      ))}
                    </ul>
                  )}
                  {skillError && <div className="error-card">{skillError}</div>}
                </section>

                <section id="sec-pipelines" className="settings-section">
                  <div className="settings-label">{t("settings.pipelines")}</div>
                  <div className="settings-actions">
                    <button
                      className="btn small"
                      onClick={() => {
                        setSaveErrors([]);
                        setEditing({
                          id: "my-pipeline",
                          name: "My Pipeline",
                          builtin: false,
                          toml: NEW_PIPELINE_TOML,
                        });
                      }}
                    >
                      {t("settings.pipelines.new")}
                    </button>
                  </div>
                  <ul className="gate-list">
                    {pipelines.map((p) => (
                      <li key={p.id}>
                        <strong>{p.name}</strong>
                        <span className="muted">
                          {p.id} · v{p.version || "?"}
                        </span>
                        {p.builtin && <span className="badge">{t("settings.pipelines.builtin")}</span>}
                        <span className={`badge ${p.valid ? "ok" : "danger"}`}>
                          {p.valid ? t("settings.pipelines.valid") : t("settings.pipelines.invalid")}
                        </span>
                        {!p.enabled && <span className="badge">{t("settings.pipelines.disable")}</span>}
                        <button className="btn ghost small" onClick={() => void openEdit(p.id)}>
                          {t("settings.pipelines.edit")}
                        </button>
                        <button className="btn ghost small" onClick={() => void onDuplicate(p)}>
                          {t("settings.pipelines.duplicate")}
                        </button>
                        {!p.builtin && (
                          <button className="btn ghost small" onClick={() => void onToggle(p)}>
                            {p.enabled ? t("settings.pipelines.disable") : t("settings.pipelines.enable")}
                          </button>
                        )}
                        {!p.valid && p.errors.length > 0 && (
                          <span className="muted">{p.errors.map((e) => e.code).join(", ")}</span>
                        )}
                      </li>
                    ))}
                  </ul>
                  {pipelineError && <div className="error-card">{pipelineError}</div>}
                  {editing && (
                    <div className="panel-card">
                      <div className="panel-card-title">
                        {editing.name} ({editing.id})
                        {editing.builtin ? ` · ${t("settings.pipelines.builtin")}` : ""}
                      </div>
                      <textarea
                        className="pipeline-toml"
                        value={editing.toml}
                        onChange={(e) => setEditing({ ...editing, toml: e.target.value })}
                      />
                      {saveErrors.length > 0 && (
                        <ul className="gate-list">
                          {saveErrors.map((e, i) => (
                            <li key={i} className="fail">
                              {t("settings.pipelines.errors")}: {e}
                            </li>
                          ))}
                        </ul>
                      )}
                      <div className="settings-actions">
                        <button className="btn primary small" onClick={() => void onSavePipeline()}>
                          {t("settings.pipelines.save")}
                        </button>
                        <button className="btn small" onClick={() => setEditing(null)}>
                          {t("settings.pipelines.cancel")}
                        </button>
                      </div>
                    </div>
                  )}
                </section>

                <section id="sec-general" className="settings-section">
                  <div className="settings-label">{t("settings.general")}</div>
                  <div className="form-row">
                    <label>{t("settings.maxParallel")}</label>
                    <input
                      type="number"
                      min={1}
                      max={32}
                      value={settings.general.maxParallel}
                      onChange={(e) =>
                        void updateSettings({ general: { maxParallel: Number(e.target.value) } })
                      }
                    />
                  </div>
                  <div className="settings-label sub">{t("settings.language")}</div>
                  <div className="chip-group">
                    {LANGUAGES.map((lang) => (
                      <button
                        key={lang}
                        type="button"
                        className={`chip-btn${
                          normalizeLanguage(settings.language) === lang ? " active" : ""
                        }`}
                        onClick={() => void updateSettings({ language: lang })}
                      >
                        {t(lang === "en-US" ? "settings.language.en" : "settings.language.zh")}
                      </button>
                    ))}
                  </div>
                </section>

                <section id="sec-update" className="settings-section">
                  <div className="settings-label">{t("settings.update")}</div>
                  <label className="settings-option">
                    <input
                      type="checkbox"
                      checked={settings.general.autoCheckUpdate}
                      onChange={(e) =>
                        void updateSettings({
                          general: { autoCheckUpdate: e.target.checked },
                        })
                      }
                    />
                    <span>{t("settings.updateAutoCheck")}</span>
                  </label>
                  <div className="settings-hint">{t("settings.updateAutoCheckHint")}</div>
                  <div className="settings-update-row">
                    <button
                      type="button"
                      className="btn small"
                      disabled={updateBusy}
                      onClick={() => void checkUpdate()}
                    >
                      {t("settings.updateCheck")}
                    </button>
                    <span className="update-status">{updateStatusText}</span>
                    <span className="update-version">
                      {t("settings.updateCurrentVersion")} {__APP_VERSION__}
                    </span>
                  </div>
                  {updateStatus.status === "available" && (
                    <div className="settings-actions">
                      <button
                        type="button"
                        className="btn primary small"
                        disabled={updateBusy}
                        onClick={() => void downloadUpdate()}
                      >
                        {t("settings.updateDownloadNow")}
                      </button>
                    </div>
                  )}
                  {updateStatus.status === "downloaded" && (
                    <div className="settings-actions">
                      <button
                        type="button"
                        className="btn primary small"
                        onClick={() => void installUpdate()}
                      >
                        {t("settings.updateInstall")}
                      </button>
                    </div>
                  )}
                </section>

                <section id="sec-about" className="settings-section">
                  <div className="settings-label">{t("settings.about")}</div>
                  <div className="about-row">
                    <span className="about-key">{t("settings.about.name")}</span>
                    <span className="about-val">{t("app.name")}</span>
                  </div>
                  <div className="about-row">
                    <span className="about-key">{t("settings.about.version")}</span>
                    <span className="about-val">{__APP_VERSION__}</span>
                  </div>
                  <div className="about-row">
                    <span className="about-key">{t("settings.about.copyright")}</span>
                    <span className="about-val">© 2026 chiangyang</span>
                  </div>
                  <div className="about-row">
                    <span className="about-key">{t("settings.about.email")}</span>
                    <a
                      className="about-link"
                      href="mailto:chiangyangnpu@163.com"
                      onClick={openExternal}
                    >
                      chiangyangnpu@163.com
                    </a>
                  </div>
                  <div className="about-row">
                    <span className="about-key">{t("settings.about.homepage")}</span>
                    <span className="about-links">
                      <a
                        className="about-link"
                        href="https://github.com/ChiangyangNPU/specpilot"
                        onClick={openExternal}
                      >
                        GitHub
                      </a>
                      <a
                        className="about-link"
                        href="https://gitee.com/ChiangyangNPU/specpilot"
                        onClick={openExternal}
                      >
                        Gitee
                      </a>
                    </span>
                  </div>
                  <div className="about-row">
                    <span className="about-key">{t("settings.about.license")}</span>
                    <a
                      className="about-link"
                      href="https://opensource.org/licenses/MIT"
                      onClick={openExternal}
                    >
                      MIT License
                    </a>
                  </div>
                  <details className="about-thirdparty">
                    <summary>{t("settings.about.thirdParty")}</summary>
                    <div className="license-list">
                      {THIRD_PARTY.map((item) => (
                        <div key={item.name} className="license-item">
                          <a className="about-link" href={item.url} onClick={openExternal}>
                            {item.name}
                          </a>
                          <span className="license-type">{item.license}</span>
                        </div>
                      ))}
                    </div>
                  </details>
                </section>
              </>
            )}
          </div>
        </div>
      </div>
    </div>
  );
}
