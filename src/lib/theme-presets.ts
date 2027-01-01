import { THEME_PRESETS_CSS, LIQUID_LENS_SVG } from "./theme-preset-css";

export interface ThemeCard {
  /** 卡片 id：default / dark / sepia / green / glass / liquid */
  id: string;
  /** 写入 settings.appearance.themePreset 的值 */
  preset: string;
  /** 选卡片时一并切换的深浅模式 */
  theme: "light" | "dark";
  nameKey: string;
  previewClass: string;
}

export const THEME_CARDS: ThemeCard[] = [
  { id: "default", preset: "default", theme: "light", nameKey: "settings.preset.default", previewClass: "tp-default" },
  { id: "dark", preset: "default", theme: "dark", nameKey: "settings.preset.dark", previewClass: "tp-dark" },
  { id: "sepia", preset: "sepia", theme: "light", nameKey: "settings.preset.sepia", previewClass: "tp-sepia" },
  { id: "green", preset: "green", theme: "light", nameKey: "settings.preset.green", previewClass: "tp-green" },
  { id: "glass", preset: "glass", theme: "light", nameKey: "settings.preset.glass", previewClass: "tp-glass" },
  { id: "liquid", preset: "liquid", theme: "light", nameKey: "settings.preset.liquid", previewClass: "tp-liquid" },
];

export const THEME_PRESET_IDS = ["default", "sepia", "green", "glass", "liquid"] as const;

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

/** 应用主题预设：写入 html[data-preset] 并注入对应 CSS（与深浅模式正交） */
export function applyThemePreset(presetId: string | undefined): void {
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
