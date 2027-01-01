/**
 * 主题预设应用逻辑：维护设置面板的主题卡片表，并把选中的预设注入 `html[data-preset]` 与对应 CSS。
 *
 * @author chiangyang
 */
import { THEME_PRESETS_CSS, LIQUID_LENS_SVG } from "./theme-preset-css";

/**
 * 设置面板中的主题卡片定义。
 *
 * @author chiangyang
 */
export interface ThemeCard {
  /** 卡片 id：default / dark / sepia / green / glass / liquid */
  id: string;
  /** 写入 settings.appearance.themePreset 的值 */
  preset: string;
  /** 选卡片时一并切换的深浅模式 */
  theme: "light" | "dark";
  /** 卡片名称的 i18n 键 */
  nameKey: string;
  /** 预览色块使用的 CSS 类名 */
  previewClass: string;
}

/**
 * 主题卡片列表（深色卡片复用 default 预设 + dark 模式）。
 *
 * @author chiangyang
 */
export const THEME_CARDS: ThemeCard[] = [
  { id: "default", preset: "default", theme: "light", nameKey: "settings.preset.default", previewClass: "tp-default" },
  { id: "dark", preset: "default", theme: "dark", nameKey: "settings.preset.dark", previewClass: "tp-dark" },
  { id: "sepia", preset: "sepia", theme: "light", nameKey: "settings.preset.sepia", previewClass: "tp-sepia" },
  { id: "green", preset: "green", theme: "light", nameKey: "settings.preset.green", previewClass: "tp-green" },
  { id: "glass", preset: "glass", theme: "light", nameKey: "settings.preset.glass", previewClass: "tp-glass" },
  { id: "liquid", preset: "liquid", theme: "light", nameKey: "settings.preset.liquid", previewClass: "tp-liquid" },
];

/**
 * 全部预设 id（含 default），即 `THEME_PRESETS_CSS` 的键集。
 *
 * @author chiangyang
 */
export const THEME_PRESET_IDS = ["default", "sepia", "green", "glass", "liquid"] as const;

/**
 * 按需挂载 / 卸载液态玻璃 Pro 的 SVG 透镜节点（`#sp-lens-holder`）。
 *
 * @param needed 是否需要透镜（仅 liquid 预设）
 *
 * @author chiangyang
 */
function ensureLensHolder(needed: boolean): void {
  const existing = document.getElementById("sp-lens-holder");
  if (!needed) {
    existing?.remove();
    return;
  }
  if (existing) return;
  const holder = document.createElement("div");
  holder.id = "sp-lens-holder";
  holder.style.cssText = "position:absolute;width:0;height:0;overflow:hidden;pointer-events:none";
  holder.innerHTML = LIQUID_LENS_SVG;
  document.body.appendChild(holder);
}

/**
 * 应用主题预设：写入 html[data-preset] 并注入对应 CSS（与深浅模式正交）。
 *
 * @param presetId 预设 id；未知或缺省时回退 default
 *
 * @author chiangyang
 */
export function applyThemePreset(presetId: string | undefined): void {
  // 只接受白名单内的预设 id，避免把任意字符串写进 data-preset
  const id = presetId && Object.prototype.hasOwnProperty.call(THEME_PRESETS_CSS, presetId) ? presetId : "default";
  let style = document.getElementById("theme-preset-style") as HTMLStyleElement | null;
  if (!style) {
    style = document.createElement("style");
    style.id = "theme-preset-style";
    document.head.appendChild(style);
  }
  style.textContent = THEME_PRESETS_CSS[id] ?? "";
  if (id === "default") {
    delete document.documentElement.dataset.preset;
  } else {
    document.documentElement.dataset.preset = id;
  }
  ensureLensHolder(id === "liquid");
}
