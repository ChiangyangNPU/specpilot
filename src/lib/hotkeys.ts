// 快捷键表与匹配器（SRS 3.2 快捷键表；NFR-8）。
export interface HotkeyDef {
  id: string;
  keys: string[];
}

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

const MAC_LABELS: Record<string, string> = {
  Mod: "⌘",
  Shift: "⇧",
  Alt: "⌥",
  Ctrl: "⌃",
  Enter: "↵",
  Escape: "Esc",
};
const WIN_LABELS: Record<string, string> = {
  Mod: "Ctrl",
  Shift: "Shift",
  Alt: "Alt",
  Enter: "Enter",
  Escape: "Esc",
};

/** 把 "Mod+Shift+K" 转成平台化的按键徽标（Mac 用 ⌘⇧K，Windows 用 Ctrl+Shift+K）。 */
export function formatCombo(combo: string, isMac: boolean): string[] {
  const map = isMac ? MAC_LABELS : WIN_LABELS;
  return combo.split("+").map((part) => map[part] ?? part);
}

export interface KeyLike {
  key: string;
  ctrlKey?: boolean;
  metaKey?: boolean;
  shiftKey?: boolean;
  altKey?: boolean;
}

export function matchHotkey(e: KeyLike, combo: string): boolean {
  const parts = combo.split("+");
  const keyPart = parts[parts.length - 1];
  const needMod = parts.includes("Mod");
  const needShift = parts.includes("Shift");
  const hasMod = Boolean(e.metaKey || e.ctrlKey);
  if (needMod !== hasMod) return false;
  if (needShift !== Boolean(e.shiftKey)) return false;
  if (parts.length === 1) return e.key === keyPart;
  return e.key.toLowerCase() === keyPart.toLowerCase();
}

export function hotkeyOf(e: KeyLike): string | null {
  for (const def of HOTKEY_TABLE) {
    if (def.keys.some((k) => matchHotkey(e, k))) return def.id;
  }
  return null;
}
