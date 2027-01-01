/**
 * 快捷键帮助弹窗：按分组列出全局快捷键及其平台化按键徽标。
 *
 * @author chiangyang
 */
import { t, type MessageKey } from "../i18n";
import { HOTKEY_TABLE, formatCombo } from "../lib/hotkeys";

/** 分组与展示顺序：每组由标题 i18n 键与快捷键 id 列表组成。 @author chiangyang */
const GROUPS: { titleKey: MessageKey; ids: string[] }[] = [
  { titleKey: "shortcuts.group.general", ids: ["help", "settings", "quickOpen", "escape"] },
  { titleKey: "shortcuts.group.editor", ids: ["save", "closeTab"] },
  { titleKey: "shortcuts.group.chat", ids: ["send", "stop"] },
  { titleKey: "shortcuts.group.terminal", ids: ["terminal"] },
];

/** 快捷键 id 到名称 i18n 键的映射；未登记的 id 直接显示 id 本身。 @author chiangyang */
const LABEL_KEYS: Record<string, MessageKey> = {
  help: "hotkey.help",
  settings: "hotkey.settings",
  quickOpen: "hotkey.quickOpen",
  escape: "hotkey.escape",
  save: "hotkey.save",
  closeTab: "hotkey.closeTab",
  send: "hotkey.send",
  stop: "hotkey.stop",
  terminal: "hotkey.terminal",
};

/** 关闭按钮的叉号图标。 @author chiangyang */
function CloseIcon() {
  return (
    <svg width="14" height="14" viewBox="0 0 14 14" aria-hidden fill="none" stroke="currentColor" strokeWidth="1.6" strokeLinecap="round">
      <path d="M2 2l10 10M12 2L2 12" />
    </svg>
  );
}

/**
 * 快捷键帮助弹窗：列出全局与各区域快捷键（Mod+/ 打开，Esc 关闭）。
 *
 * @author chiangyang
 */
export default function ShortcutHelp({ onClose }: { onClose: () => void }) {
  // 平台决定 Mod 徽标的展示（Mac 显示 ⌘）
  const isMac =
    typeof document !== "undefined" &&
    document.documentElement.classList.contains("platform-mac");

  return (
    <div className="settings-overlay shortcut-overlay" onClick={onClose}>
      <div className="settings-modal shortcut-modal" onClick={(e) => e.stopPropagation()}>
        <div className="settings-header">
          <span className="settings-title">{t("shortcuts.title")}</span>
          <button
            className="icon-btn"
            title={t("action.close")}
            aria-label={t("action.close")}
            onClick={onClose}
          >
            <CloseIcon />
          </button>
        </div>
        <div className="shortcut-body">
          {GROUPS.map((group) => (
            <section key={group.titleKey} className="shortcut-group">
              <div className="settings-label">{t(group.titleKey)}</div>
              <ul className="shortcut-list">
                {group.ids.map((id) => {
                  const def = HOTKEY_TABLE.find((h) => h.id === id);
                  if (!def) return null;
                  const label = LABEL_KEYS[id] ? t(LABEL_KEYS[id]) : id;
                  return (
                    <li key={id} className="shortcut-row">
                      <span>{label}</span>
                      <span className="shortcut-keys">
                        {def.keys.map((combo) => (
                          <span key={combo} className="kbd-group">
                            {formatCombo(combo, isMac).map((part, i) => (
                              <kbd key={i}>{part}</kbd>
                            ))}
                          </span>
                        ))}
                      </span>
                    </li>
                  );
                })}
              </ul>
            </section>
          ))}
        </div>
      </div>
    </div>
  );
}
