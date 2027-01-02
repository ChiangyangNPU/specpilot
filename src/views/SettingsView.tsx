/**
 * 设置弹窗：外观（主题预设 / 深浅模式 / 字号）、Agent 权限、Skill 来源与更新、流水线管理、
 * 通用项、应用更新与关于；支持标题栏拖拽移动、左侧导航与内容区滚动联动。
 *
 * @author chiangyang
 */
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

/**
 * `get_skill_status` 返回的 Skill 仓库状态。
 *
 * @author chiangyang
 */
interface SkillStatus {
  /** 就绪状态：`ready` / `failed`，其余视为未就绪。 */
  state: string;
  /** Skill 来源（远程仓库或本地目录）；null 表示尚无来源。 */
  source: { kind: string; url?: string; branch?: string; dir?: string; mirror?: string } | null;
  /** 当前检出的 commit 哈希。 */
  commit: string | null;
  /** 当前 commit 的日期文本。 */
  commitDate: string | null;
  /** 远端更新检查结果：`update_available` / `up_to_date`，未检查时为 `unknown`。 */
  update: string;
  /** 各镜像拉取失败的错误明细。 */
  errors: { url: string; branch: string; code: string; params: Record<string, unknown> }[];
  /** Skill 实际所在的本地目录。 */
  dir?: string | null;
}

/**
 * `list_pipelines` 返回的流水线摘要。
 *
 * @author chiangyang
 */
interface PipelineSummary {
  id: string;
  name: string;
  version: string;
  /** 是否启用；内置流水线不可切换。 */
  enabled: boolean;
  /** 是否为内置流水线。 */
  builtin: boolean;
  /** TOML 校验是否通过。 */
  valid: boolean;
  /** 校验失败的错误列表（含行列与字段路径）。 */
  errors: { code: string; line: number | null; col: number | null; fieldPath: string | null }[];
}

/**
 * 编辑中的流水线（`get_pipeline` 返回 TOML 原文，保存时整体回传）。
 *
 * @author chiangyang
 */
interface EditingPipeline {
  id: string;
  name: string;
  builtin: boolean;
  /** 编辑框中的 TOML 全文。 */
  toml: string;
}

/** 新建流水线时预填的 TOML 模板。 @author chiangyang */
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

/**
 * 设置页分区 id，同时作为左侧导航项与滚动高亮的状态值。
 *
 * @author chiangyang
 */
type SectionId = "appearance" | "agents" | "skill" | "pipelines" | "general" | "update" | "about";

/** 左侧导航顺序；`target` 为内容区对应分区元素的 id。 @author chiangyang */
const NAV_SECTIONS: { id: SectionId; target: string; labelKey: MessageKey }[] = [
  { id: "appearance", target: "sec-appearance", labelKey: "settings.nav.appearance" },
  { id: "agents", target: "sec-agents", labelKey: "settings.nav.agents" },
  { id: "skill", target: "sec-skill", labelKey: "settings.nav.skill" },
  { id: "pipelines", target: "sec-pipelines", labelKey: "settings.nav.pipelines" },
  { id: "general", target: "sec-general", labelKey: "settings.nav.general" },
  { id: "update", target: "sec-update", labelKey: "settings.nav.update" },
  { id: "about", target: "sec-about", labelKey: "settings.nav.about" },
];

/** 深浅模式选项。 @author chiangyang */
const THEME_MODES: { value: "system" | "light" | "dark"; labelKey: MessageKey }[] = [
  { value: "system", labelKey: "settings.theme.system" },
  { value: "light", labelKey: "settings.theme.light" },
  { value: "dark", labelKey: "settings.theme.dark" },
];

/** 「关于」页展示的第三方依赖与许可证。 @author chiangyang */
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

/** 设置弹窗标题栏的关闭按钮图标。 @author chiangyang */
function CloseIcon() {
  return (
    <svg width="14" height="14" viewBox="0 0 14 14" aria-hidden fill="none" stroke="currentColor" strokeWidth="1.6" strokeLinecap="round">
      <path d="M2 2l10 10M12 2L2 12" />
    </svg>
  );
}

/**
 * 把 Skill 状态映射为本地化文案。
 *
 * @param state 后端返回的状态字符串
 * @returns 对应的 i18n 文案；未知状态按未就绪显示
 *
 * @author chiangyang
 */
function skillStateLabel(state: string): string {
  if (state === "ready") return t("settings.skill.ready");
  if (state === "failed") return t("settings.skill.failed");
  return t("settings.skill.notReady");
}

/**
 * 设置弹窗组件。
 *
 * @param onClose 关闭回调（点击遮罩或关闭按钮时调用）
 *
 * @author chiangyang
 */
export default function SettingsView({ onClose }: { onClose: () => void }) {
  const { settings, agents, updateSettings, refreshAgents } = useAppStore();
  const updateStatus = useUpdateStore((s) => s.status);
  const checkUpdate = useUpdateStore((s) => s.check);
  const downloadUpdate = useUpdateStore((s) => s.download);
  const installUpdate = useUpdateStore((s) => s.install);

  const updateBusy = updateStatus.status === "checking" || updateStatus.status === "downloading";
  // 把更新状态机的各状态映射为可读文案，下载中附带百分比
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
    /** 按下标题栏：记录起点并把弹窗从 flex 居中切换为 fixed 定位。 @author chiangyang */
    const onDown = (e: PointerEvent) => {
      if (e.button !== 0) return;
      const target = e.target as Element | null;
      // 带 data-no-drag 的元素（如关闭按钮）不触发拖动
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
    /** 拖动移动弹窗，位置限制在视口内。 @author chiangyang */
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
    /** 松开结束拖动。 @author chiangyang */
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
  /** 内容区滚动时按各分区位置高亮左侧对应导航项。 @author chiangyang */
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

  /**
   * 点击导航项：平滑滚动到对应分区并同步高亮。
   *
   * @param id 目标分区 id
   *
   * @author chiangyang
   */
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
  /** Agent 区块的错误提示（权限切换失败等），与 Skill 区块的 `skillError` 分开显示。 */
  const [agentError, setAgentError] = useState<string>("");

  /**
   * 拉取 Skill 状态；失败时写入 `skillError` 显示。
   *
   * @author chiangyang
   */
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

  /** 拉取流水线列表；失败时写入 `pipelineError` 显示。 @author chiangyang */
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

  /** 拉取（更新）Skill 仓库，期间按钮置忙；完成后刷新状态。 @author chiangyang */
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

  /** 检查 Skill 远端更新；返回的 state 用于显示「已是最新」徽标，并顺带刷新状态。 @author chiangyang */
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

  /** 把 Skill 来源切换为本地目录并刷新状态。 @author chiangyang */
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

  /**
   * 打开流水线编辑：拉取 TOML 原文并清空上次的保存错误。
   *
   * @param id 流水线 id
   *
   * @author chiangyang
   */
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

  /** 保存编辑中的 TOML；后端返回逐条校验错误时按行列展示，否则展示错误码与信息。 @author chiangyang */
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

  /** 复制流水线：id 加 `-copy` 后缀，名称加本地化后缀，完成后刷新列表。 @author chiangyang */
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

  /** 切换流水线启用状态后刷新列表。 @author chiangyang */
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

  /**
   * 切换 Agent 权限级别；切到 `full_auto` 需二次确认，其余设置原样回传，失败时写入 `agentError` 显示。
   *
   * @param agentId Agent id
   * @param permission 目标权限级别
   *
   * @author chiangyang
   */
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
      setAgentError("");
      await refreshAgents();
    } catch (e) {
      setAgentError(String((e as { message?: string })?.message ?? e));
    }
  };

  /** 选中主题卡片：一次性写入深浅模式与配色预设。 @author chiangyang */
  const onPickThemeCard = (card: ThemeCard) => {
    void updateSettings({
      appearance: { theme: card.theme, themePreset: card.preset },
    });
  };

  // 外链统一交给系统默认程序（插件 opener，capability 已放行 http/https/mailto）
  /** 拦截链接默认跳转交给系统浏览器；插件不可用时回退 `window.open`。 @author chiangyang */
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

  // 主题卡片高亮规则：有配色预设用预设，否则深色模式对应 dark 卡片，其余归 default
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
                  {agentError && <div className="error-card">{agentError}</div>}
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
