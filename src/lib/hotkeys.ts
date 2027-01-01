/**
 * 快捷键表与匹配器（SRS 3.2 快捷键表；NFR-8）。
 *
 * @author chiangyang
 */

/**
 * 快捷键定义：`id` 为逻辑名（与帮助面板、i18n 键对应），`keys` 为可触发它的组合键串，
 * 其中 `Mod` 在 Mac 上匹配 Cmd、其他平台匹配 Ctrl。
 *
 * @author chiangyang
 */
export interface HotkeyDef {
  id: string;
  keys: string[];
}

/**
 * 全局快捷键表，顺序即匹配优先级。
 *
 * @author chiangyang
 */
export const HOTKEY_TABLE: HotkeyDef[] = [
  { id: "send", keys: ["Mod+Enter"] },
  { id: "stop", keys: ["Mod+."] },
  { id: "save", keys: ["Mod+S"] },
  { id: "closeTab", keys: ["Mod+W"] },
  { id: "quickOpen", keys: ["Mod+K"] },
  { id: "terminal", keys: ["Mod+`"] },
  { id: "settings", keys: ["Mod+,"] },
  { id: "help", keys: ["Mod+/"] },
  { id: "escape", keys: ["Escape"] },
];

/** Mac 平台的按键徽标映射。 @author chiangyang */
const MAC_LABELS: Record<string, string> = {
  Mod: "⌘",
  Shift: "⇧",
  Alt: "⌥",
  Ctrl: "⌃",
  Enter: "↵",
  Escape: "Esc",
};
/** Windows / Linux 平台的按键徽标映射。 @author chiangyang */
const WIN_LABELS: Record<string, string> = {
  Mod: "Ctrl",
  Shift: "Shift",
  Alt: "Alt",
  Enter: "Enter",
  Escape: "Esc",
};

/**
 * 把 "Mod+Shift+K" 转成平台化的按键徽标（Mac 用 ⌘⇧K，Windows 用 Ctrl+Shift+K）。
 *
 * @param combo 组合键串，多个按键以 "+" 连接
 * @param isMac 是否 Mac 平台
 * @returns 逐个按键的展示徽标，供分别渲染为 kbd
 *
 * @author chiangyang
 */
export function formatCombo(combo: string, isMac: boolean): string[] {
  const map = isMac ? MAC_LABELS : WIN_LABELS;
  return combo.split("+").map((part) => map[part] ?? part);
}

/**
 * 键盘事件的最小抽象：既兼容原生 `KeyboardEvent`，也便于单测直接构造。
 *
 * @author chiangyang
 */
export interface KeyLike {
  key: string;
  ctrlKey?: boolean;
  metaKey?: boolean;
  shiftKey?: boolean;
  altKey?: boolean;
}

/**
 * 判断按键事件是否命中某个组合键（`Mod` 匹配 Cmd 或 Ctrl）。
 *
 * @param e 按键事件
 * @param combo 组合键串
 * @returns 是否命中
 *
 * @author chiangyang
 */
export function matchHotkey(e: KeyLike, combo: string): boolean {
  const parts = combo.split("+");
  const keyPart = parts[parts.length - 1];
  const needMod = parts.includes("Mod");
  const needShift = parts.includes("Shift");
  const hasMod = Boolean(e.metaKey || e.ctrlKey);
  if (needMod !== hasMod) return false;
  if (needShift !== Boolean(e.shiftKey)) return false;
  // 无修饰键的组合（如 Escape）要求精确匹配；带修饰键时字母键在 Shift 下大小写不定，按小写比较
  if (parts.length === 1) return e.key === keyPart;
  return e.key.toLowerCase() === keyPart.toLowerCase();
}

/**
 * 查找按键事件命中的快捷键 id。
 *
 * @param e 按键事件
 * @returns 命中的快捷键 id；未命中返回 null
 *
 * @author chiangyang
 */
export function hotkeyOf(e: KeyLike): string | null {
  for (const def of HOTKEY_TABLE) {
    if (def.keys.some((k) => matchHotkey(e, k))) return def.id;
  }
  return null;
}
