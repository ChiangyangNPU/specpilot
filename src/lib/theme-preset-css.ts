/**
 * 内置主题预设 CSS（移植自 TMD 的 theme-preset-css.ts，选择器与令牌映射到 SpecPilot）。
 *
 * 预设通过 `html[data-preset][data-theme]` 门控，由 theme-presets.ts 注入 <style id="theme-preset-style">；
 * 深浅两套变量各自覆盖，互不串扰。
 *
 * @author chiangyang
 */

/**
 * 生成某个预设的完整 CSS 文本：浅色 / 深色两段以 `html[data-preset='id'][data-theme=...]` 门控的变量覆盖块。
 *
 * @param id 预设 id（写入 `data-preset`）
 * @param light 浅色模式的 CSS 变量表
 * @param dark 深色模式的 CSS 变量表
 * @returns CSS 文本
 *
 * @author chiangyang
 */
export function presetCss(
  id: string,
  light: Record<string, string>,
  dark: Record<string, string>,
): string {
  /** 把变量表渲染为逐行 `  --key: value;` 文本。 @author chiangyang */
  const vars = (set: Record<string, string>) =>
    Object.entries(set)
      .map(([k, v]) => `  ${k}: ${v};`)
      .join("\n");
  return [
    `html[data-preset='${id}'][data-theme='light'] {`,
    "  color-scheme: light;",
    vars(light),
    "}",
    "",
    `html[data-preset='${id}'][data-theme='dark'] {`,
    "  color-scheme: dark;",
    vars(dark),
    "}",
  ].join("\n");
}

/**
 * 纸白强调色（与默认主题 tokens.css 一致，取自应用图标）：墨色用于链接 / 选中 / 聚焦，
 * 纸白 + 灰渐变 + 阴影用于主按钮与用户气泡。液态玻璃两套预设复用，不再使用蓝色。
 *
 * @author chiangyang
 */
const PAPER_ACCENT = {
  light: `
  --accent: #1f1f1f;
  --accent-hover: #000000;
  --accent-soft: #e6e6e6;
  --accent-fg: #1a1a1a;
  --accent-fill: linear-gradient(180deg, #ffffff 0%, #e4e4e4 100%);
  --accent-fill-hover: linear-gradient(180deg, #ffffff 0%, #d8d8d8 100%);
  --accent-border: #bdbdbd;
  --accent-shadow: 0 1px 2px rgba(0, 0, 0, 0.12), 0 3px 10px rgba(0, 0, 0, 0.1);
  --accent-fill-solid: linear-gradient(180deg, #2f2f2f 0%, #141414 100%);
  --accent-fill-solid-hover: linear-gradient(180deg, #1f1f1f 0%, #0a0a0a 100%);
  --accent-fg-solid: #ffffff;
  --accent-border-solid: #0d0d0d;
  --accent-shadow-solid: 0 1px 2px rgba(0, 0, 0, 0.2), 0 4px 12px rgba(0, 0, 0, 0.15);`,
  dark: `
  --accent: #ffffff;
  --accent-hover: #e4e4e4;
  --accent-soft: rgba(255, 255, 255, 0.12);
  --accent-fg: #111111;
  --accent-fill: linear-gradient(180deg, #ffffff 0%, #d9d9d9 100%);
  --accent-fill-hover: linear-gradient(180deg, #ffffff 0%, #ebebeb 100%);
  --accent-border: rgba(255, 255, 255, 0.28);
  --accent-shadow: 0 1px 2px rgba(0, 0, 0, 0.5), 0 6px 16px rgba(0, 0, 0, 0.35);
  --accent-fill-solid: linear-gradient(180deg, #ffffff 0%, #d9d9d9 100%);
  --accent-fill-solid-hover: linear-gradient(180deg, #ffffff 0%, #ebebeb 100%);
  --accent-fg-solid: #111111;
  --accent-border-solid: rgba(255, 255, 255, 0.28);
  --accent-shadow-solid: 0 1px 2px rgba(0, 0, 0, 0.5), 0 6px 16px rgba(0, 0, 0, 0.35);`,
} as const;

/** 护眼米黄预设的浅 / 深两套变量覆盖。 @author chiangyang */
export const SEPIA_CSS = presetCss(
  "sepia",
  {
    "--bg": "#f7f1e3",
    "--canvas": "#eae0c9",
    "--bg-panel": "#f2ebd9",
    "--bg-subtle": "#ece3cd",
    "--bg-hover": "#e8dec5",
    "--bg-elevated": "#fbf6ea",
    "--fg": "#433422",
    "--fg-muted": "#8a7a5c",
    "--fg-subtle": "#a5957a",
    "--border": "#e0d5b8",
    "--border-strong": "#cfc19e",
    "--accent": "#b07d2b",
    "--accent-hover": "#9a6c22",
    "--accent-soft": "#f1e5cb",
    "--accent-fg": "#fffdf7",
    "--accent-fill": "#b07d2b",
    "--accent-fill-hover": "#9a6c22",
    "--accent-border": "#b07d2b",
    "--accent-shadow": "0 1px 2px rgba(176, 125, 43, 0.35)",
    "--accent-fill-solid": "#b07d2b",
    "--accent-fill-solid-hover": "#9a6c22",
    "--accent-fg-solid": "#fffdf7",
    "--accent-border-solid": "#b07d2b",
    "--accent-shadow-solid": "0 1px 2px rgba(176, 125, 43, 0.35)",
    "--ok": "#4c7a3a",
    "--ok-soft": "#e4efd8",
    "--warn": "#a06a15",
    "--warn-soft": "#f7ecd2",
    "--danger": "#b03a2e",
    "--danger-soft": "#f6e3dc",
  },
  {
    "--bg": "#2b2620",
    "--canvas": "#1f1b16",
    "--bg-panel": "#25211b",
    "--bg-subtle": "#332d25",
    "--bg-hover": "#353026",
    "--bg-elevated": "#302a22",
    "--fg": "#d8cfc0",
    "--fg-muted": "#948a78",
    "--fg-subtle": "#7d7464",
    "--border": "#453d30",
    "--border-strong": "#574d3c",
    "--accent": "#d4a24e",
    "--accent-hover": "#e2b363",
    "--accent-soft": "rgba(212, 162, 78, 0.18)",
    "--accent-fg": "#1f1a12",
    "--accent-fill": "#d4a24e",
    "--accent-fill-hover": "#e2b363",
    "--accent-border": "#d4a24e",
    "--accent-shadow": "0 1px 2px rgba(212, 162, 78, 0.3)",
    "--accent-fill-solid": "#d4a24e",
    "--accent-fill-solid-hover": "#e2b363",
    "--accent-fg-solid": "#1f1a12",
    "--accent-border-solid": "#d4a24e",
    "--accent-shadow-solid": "0 1px 2px rgba(212, 162, 78, 0.3)",
    "--ok": "#7fb069",
    "--ok-soft": "rgba(127, 176, 105, 0.16)",
    "--warn": "#d4a24e",
    "--warn-soft": "rgba(212, 162, 78, 0.16)",
    "--danger": "#e07a6a",
    "--danger-soft": "rgba(224, 122, 106, 0.16)",
  },
);

/** 护眼绿预设的浅 / 深两套变量覆盖。 @author chiangyang */
export const GREEN_CSS = presetCss(
  "green",
  {
    "--bg": "#cce8cf",
    "--canvas": "#b4d6ba",
    "--bg-panel": "#c2e1c6",
    "--bg-subtle": "#b8dcc0",
    "--bg-hover": "#aed3b6",
    "--bg-elevated": "#d6eed8",
    "--fg": "#1f3323",
    "--fg-muted": "#4f6b55",
    "--fg-subtle": "#6f8a75",
    "--border": "#a8cbb0",
    "--border-strong": "#8fb89a",
    "--accent": "#2e7d32",
    "--accent-hover": "#256b29",
    "--accent-soft": "#c0e0c6",
    "--accent-fg": "#ffffff",
    "--accent-fill": "#2e7d32",
    "--accent-fill-hover": "#256b29",
    "--accent-border": "#2e7d32",
    "--accent-shadow": "0 1px 2px rgba(46, 125, 50, 0.35)",
    "--accent-fill-solid": "#2e7d32",
    "--accent-fill-solid-hover": "#256b29",
    "--accent-fg-solid": "#ffffff",
    "--accent-border-solid": "#2e7d32",
    "--accent-shadow-solid": "0 1px 2px rgba(46, 125, 50, 0.35)",
    "--ok": "#1a7f37",
    "--ok-soft": "#bfe3c8",
    "--warn": "#9a6700",
    "--warn-soft": "#e8e3b8",
    "--danger": "#b03a2e",
    "--danger-soft": "#f3e3e0",
  },
  {
    "--bg": "#1d2a20",
    "--canvas": "#142017",
    "--bg-panel": "#18241b",
    "--bg-subtle": "#243328",
    "--bg-hover": "#243328",
    "--bg-elevated": "#203024",
    "--fg": "#cfe3d2",
    "--fg-muted": "#86a18c",
    "--fg-subtle": "#6c8673",
    "--border": "#2f4034",
    "--border-strong": "#3d5344",
    "--accent": "#6fbf7f",
    "--accent-hover": "#85cf93",
    "--accent-soft": "rgba(111, 191, 127, 0.18)",
    "--accent-fg": "#102014",
    "--accent-fill": "#6fbf7f",
    "--accent-fill-hover": "#85cf93",
    "--accent-border": "#6fbf7f",
    "--accent-shadow": "0 1px 2px rgba(111, 191, 127, 0.3)",
    "--accent-fill-solid": "#6fbf7f",
    "--accent-fill-solid-hover": "#85cf93",
    "--accent-fg-solid": "#102014",
    "--accent-border-solid": "#6fbf7f",
    "--accent-shadow-solid": "0 1px 2px rgba(111, 191, 127, 0.3)",
    "--ok": "#6fbf7f",
    "--ok-soft": "rgba(111, 191, 127, 0.16)",
    "--warn": "#d4a72c",
    "--warn-soft": "rgba(212, 167, 44, 0.16)",
    "--danger": "#e07a6a",
    "--danger-soft": "rgba(224, 122, 106, 0.16)",
  },
);

/**
 * 液态玻璃（Liquid Glass）：半透明表面 + 强模糊高饱和 + 亮边高光 + 彩光壁纸。
 * 末尾带 `prefers-reduced-transparency` 降级：关闭模糊并提高面板不透明度。
 *
 * @author chiangyang
 */
export const GLASS_CSS = `
html[data-preset='glass'][data-theme='light'] {
  color-scheme: light;
  --glass-wallpaper:
    radial-gradient(42rem 34rem at 8% -10%, rgba(96, 155, 255, 0.50), transparent 62%),
    radial-gradient(40rem 32rem at 96% 2%, rgba(180, 130, 255, 0.42), transparent 60%),
    radial-gradient(46rem 38rem at 84% 102%, rgba(255, 150, 196, 0.38), transparent 60%),
    radial-gradient(44rem 36rem at -4% 100%, rgba(96, 206, 214, 0.40), transparent 62%),
    linear-gradient(180deg, #f5f7fc 0%, #edeff7 100%);
  --glass-panel: rgba(255, 255, 255, 0.64);
  --glass-bar: rgba(255, 255, 255, 0.50);
  --glass-edge: rgba(255, 255, 255, 0.70);
  --glass-highlight: inset 0 1px 1px rgba(255, 255, 255, 0.80);
  --glass-shadow: 0 18px 48px rgba(33, 48, 77, 0.16), 0 2px 12px rgba(33, 48, 77, 0.08);
  --glass-blur: blur(28px) saturate(180%);
  --bg: rgba(255, 255, 255, 0.64);
  --bg-panel: rgba(255, 255, 255, 0.50);
  --bg-subtle: rgba(255, 255, 255, 0.42);
  --bg-hover: rgba(255, 255, 255, 0.58);
  --bg-elevated: rgba(255, 255, 255, 0.74);
  --fg: #1d2433;
  --fg-muted: #5d6778;
  --fg-subtle: #7a8494;
  --border: rgba(25, 42, 70, 0.14);
  --border-strong: rgba(25, 42, 70, 0.24);
${PAPER_ACCENT.light}
  --ok: #1a7f37;
  --ok-soft: rgba(46, 160, 67, 0.14);
  --warn: #9a6700;
  --warn-soft: rgba(187, 128, 9, 0.16);
  --danger: #d1242f;
  --danger-soft: rgba(255, 241, 240, 0.72);
}

html[data-preset='glass'][data-theme='dark'] {
  color-scheme: dark;
  --glass-wallpaper:
    radial-gradient(42rem 34rem at 6% -10%, rgba(58, 104, 220, 0.46), transparent 62%),
    radial-gradient(40rem 32rem at 98% 0%, rgba(128, 72, 214, 0.44), transparent 60%),
    radial-gradient(46rem 38rem at 86% 104%, rgba(186, 62, 128, 0.30), transparent 60%),
    radial-gradient(44rem 36rem at -6% 102%, rgba(30, 150, 162, 0.34), transparent 62%),
    linear-gradient(180deg, #22252d 0%, #1b1e25 100%);
  --glass-panel: rgba(38, 41, 49, 0.62);
  --glass-bar: rgba(28, 30, 37, 0.52);
  --glass-edge: rgba(255, 255, 255, 0.14);
  --glass-highlight: inset 0 1px 1px rgba(255, 255, 255, 0.20);
  --glass-shadow: 0 18px 48px rgba(0, 0, 0, 0.52), 0 2px 12px rgba(0, 0, 0, 0.30);
  --glass-blur: blur(28px) saturate(160%);
  --bg: rgba(38, 41, 49, 0.62);
  --bg-panel: rgba(28, 30, 37, 0.52);
  --bg-subtle: rgba(255, 255, 255, 0.08);
  --bg-hover: rgba(255, 255, 255, 0.10);
  --bg-elevated: rgba(38, 41, 49, 0.62);
  --fg: #dde1e9;
  --fg-muted: #929aa7;
  --fg-subtle: #6f7887;
  --border: rgba(255, 255, 255, 0.12);
  --border-strong: rgba(255, 255, 255, 0.20);
${PAPER_ACCENT.dark}
  --ok: #4ac26b;
  --ok-soft: rgba(46, 160, 67, 0.16);
  --warn: #d4a72c;
  --warn-soft: rgba(187, 128, 9, 0.18);
  --danger: #ff6b6b;
  --danger-soft: rgba(248, 81, 73, 0.16);
}

html[data-preset='glass'] body {
  background-image: var(--glass-wallpaper);
  background-repeat: no-repeat;
  background-size: cover;
  background-attachment: fixed;
}
html[data-preset='glass'] .app-shell { background: transparent; }
html[data-preset='glass'] .titlebar {
  background: transparent;
  backdrop-filter: none;
  border-color: transparent;
  box-shadow: none;
}
html[data-preset='glass'] .center,
html[data-preset='glass'] .left-nav,
html[data-preset='glass'] .right-panel {
  background-color: var(--glass-bar);
  backdrop-filter: var(--glass-blur);
  border-color: var(--glass-edge);
  box-shadow: var(--glass-shadow), var(--glass-highlight);
}
html[data-preset='glass'] .center-tabs {
  background-color: transparent;
  border-color: var(--glass-edge);
}
html[data-preset='glass'] .settings-modal,
html[data-preset='glass'] .settings-nav,
html[data-preset='glass'] .panel-card,
html[data-preset='glass'] .pipeline-new,
html[data-preset='glass'] .chat-input,
html[data-preset='glass'] .recent-item,
html[data-preset='glass'] .settings-section {
  background-color: var(--glass-panel);
  backdrop-filter: var(--glass-blur);
  border-color: var(--glass-edge);
  box-shadow: var(--glass-shadow), var(--glass-highlight);
}
html[data-preset='glass'] .settings-nav { background-color: var(--glass-bar); }
html[data-preset='glass'] .live-stream { background: rgba(13, 17, 23, 0.72); }
@media (prefers-reduced-transparency: reduce) {
  html[data-preset='glass'][data-theme='light'] {
    --glass-wallpaper: linear-gradient(180deg, #f5f7fc 0%, #edeff7 100%);
    --glass-panel: rgba(255, 255, 255, 0.94);
    --glass-bar: rgba(248, 249, 252, 0.94);
    --glass-blur: none;
  }
  html[data-preset='glass'][data-theme='dark'] {
    --glass-wallpaper: linear-gradient(180deg, #22252d 0%, #1b1e25 100%);
    --glass-panel: rgba(38, 41, 49, 0.94);
    --glass-bar: rgba(28, 30, 37, 0.94);
    --glass-blur: none;
  }
}
`;

/**
 * 液态玻璃 Pro：在液态玻璃之上加 SVG 位移折射透镜（feDisplacementMap），小/中表面边缘产生背景弯曲。
 * 栏位 / 导航等窄表面应用透镜（`--lq-glass`），弹窗 / 卡片 / 输入框等大面板仍用普通模糊（`--lq-paper-glass`）。
 *
 * @author chiangyang
 */
export const LIQUID_CSS = `
html[data-preset='liquid'][data-theme='light'] {
  color-scheme: light;
  --lq-wallpaper:
    radial-gradient(42rem 34rem at 8% -10%, rgba(96, 155, 255, 0.50), transparent 62%),
    radial-gradient(40rem 32rem at 96% 2%, rgba(180, 130, 255, 0.42), transparent 60%),
    radial-gradient(46rem 38rem at 84% 102%, rgba(255, 150, 196, 0.38), transparent 60%),
    radial-gradient(44rem 36rem at -4% 100%, rgba(96, 206, 214, 0.40), transparent 62%),
    linear-gradient(180deg, #f5f7fc 0%, #edeff7 100%);
  --lq-panel: rgba(255, 255, 255, 0.50);
  --lq-bar: rgba(255, 255, 255, 0.38);
  --lq-edge: rgba(255, 255, 255, 0.62);
  --lq-specular:
    inset 0 1.5px 1px -0.5px rgba(255, 255, 255, 0.92),
    inset 0 -1px 1px -0.5px rgba(255, 255, 255, 0.40),
    inset 1.5px 0 1px -0.5px rgba(255, 255, 255, 0.40),
    inset -1.5px 0 1px -0.5px rgba(255, 255, 255, 0.40);
  --lq-shadow: 0 10px 34px rgba(33, 48, 77, 0.16), 0 2px 10px rgba(33, 48, 77, 0.08);
  --lq-glass: url(#sp-lens) blur(3px) saturate(175%) brightness(1.05);
  --lq-paper-glass: blur(20px) saturate(175%) brightness(1.04);
  --bg: rgba(255, 255, 255, 0.64);
  --bg-panel: rgba(255, 255, 255, 0.38);
  --bg-subtle: rgba(255, 255, 255, 0.38);
  --bg-hover: rgba(255, 255, 255, 0.50);
  --bg-elevated: rgba(255, 255, 255, 0.62);
  --fg: #1d2433;
  --fg-muted: #5d6778;
  --fg-subtle: #7a8494;
  --border: rgba(25, 42, 70, 0.14);
  --border-strong: rgba(25, 42, 70, 0.24);
${PAPER_ACCENT.light}
  --ok: #1a7f37;
  --ok-soft: rgba(46, 160, 67, 0.14);
  --warn: #9a6700;
  --warn-soft: rgba(187, 128, 9, 0.16);
  --danger: #d1242f;
  --danger-soft: rgba(255, 241, 240, 0.72);
}

html[data-preset='liquid'][data-theme='dark'] {
  color-scheme: dark;
  --lq-wallpaper:
    radial-gradient(42rem 34rem at 6% -10%, rgba(58, 104, 220, 0.46), transparent 62%),
    radial-gradient(40rem 32rem at 98% 0%, rgba(128, 72, 214, 0.44), transparent 60%),
    radial-gradient(46rem 38rem at 86% 104%, rgba(186, 62, 128, 0.30), transparent 60%),
    radial-gradient(44rem 36rem at -6% 102%, rgba(30, 150, 162, 0.34), transparent 62%),
    linear-gradient(180deg, #22252d 0%, #1b1e25 100%);
  --lq-panel: rgba(38, 41, 49, 0.40);
  --lq-bar: rgba(38, 41, 49, 0.40);
  --lq-edge: rgba(255, 255, 255, 0.14);
  --lq-specular:
    inset 0 1.5px 1px -0.5px rgba(255, 255, 255, 0.30),
    inset 0 -1px 1px -0.5px rgba(255, 255, 255, 0.12),
    inset 1.5px 0 1px -0.5px rgba(255, 255, 255, 0.12),
    inset -1.5px 0 1px -0.5px rgba(255, 255, 255, 0.12);
  --lq-shadow: 0 12px 36px rgba(0, 0, 0, 0.50), 0 2px 10px rgba(0, 0, 0, 0.30);
  --lq-glass: url(#sp-lens) blur(3px) saturate(165%) brightness(1.08);
  --lq-paper-glass: blur(20px) saturate(160%) brightness(1.08);
  --bg: rgba(38, 41, 49, 0.62);
  --bg-panel: rgba(38, 41, 49, 0.40);
  --bg-subtle: rgba(255, 255, 255, 0.08);
  --bg-hover: rgba(255, 255, 255, 0.10);
  --bg-elevated: rgba(38, 41, 49, 0.50);
  --fg: #dde1e9;
  --fg-muted: #929aa7;
  --fg-subtle: #6f7887;
  --border: rgba(255, 255, 255, 0.12);
  --border-strong: rgba(255, 255, 255, 0.20);
${PAPER_ACCENT.dark}
  --ok: #4ac26b;
  --ok-soft: rgba(46, 160, 67, 0.16);
  --warn: #d4a72c;
  --warn-soft: rgba(187, 128, 9, 0.18);
  --danger: #ff6b6b;
  --danger-soft: rgba(248, 81, 73, 0.16);
}

html[data-preset='liquid'] body {
  background-image: var(--lq-wallpaper);
  background-repeat: no-repeat;
  background-size: cover;
  background-attachment: fixed;
}
html[data-preset='liquid'] .app-shell { background: transparent; }
html[data-preset='liquid'] .titlebar {
  background: transparent;
  backdrop-filter: none;
  border-color: transparent;
  box-shadow: none;
}
html[data-preset='liquid'] .center,
html[data-preset='liquid'] .left-nav,
html[data-preset='liquid'] .right-panel,
html[data-preset='liquid'] .settings-nav {
  background-color: var(--lq-bar);
  backdrop-filter: var(--lq-glass);
  border-color: var(--lq-edge);
  box-shadow: var(--lq-shadow), var(--lq-specular);
}
html[data-preset='liquid'] .center-tabs {
  background-color: transparent;
  border-color: var(--lq-edge);
}
html[data-preset='liquid'] .settings-modal,
html[data-preset='liquid'] .panel-card,
html[data-preset='liquid'] .pipeline-new,
html[data-preset='liquid'] .chat-input,
html[data-preset='liquid'] .recent-item,
html[data-preset='liquid'] .settings-section {
  background-color: var(--lq-panel);
  backdrop-filter: var(--lq-paper-glass);
  border-color: var(--lq-edge);
  box-shadow: var(--lq-shadow), var(--lq-specular);
}
html[data-preset='liquid'] .live-stream { background: rgba(13, 17, 23, 0.72); }
`;

/**
 * 预设 id 到 CSS 文本的映射；`default` 为空串（走默认 tokens.css）。
 *
 * @author chiangyang
 */
export const THEME_PRESETS_CSS: Record<string, string> = {
  default: "",
  sepia: SEPIA_CSS,
  green: GREEN_CSS,
  glass: GLASS_CSS,
  liquid: LIQUID_CSS,
};

/**
 * 「液态玻璃 Pro」的 SVG 折射位移滤镜（feImage 位移图 + feDisplacementMap 透镜；取自 TMD）。
 * 由 theme-presets.ts 在选用 liquid 预设时挂到 body，供 CSS 中 `url(#sp-lens)` 引用。
 *
 * @author chiangyang
 */
export const LIQUID_LENS_SVG = `<svg width="0" height="0" aria-hidden="true" focusable="false" style="position:absolute">
  <filter id="sp-lens" x="0" y="0" width="100%" height="100%" color-interpolation-filters="sRGB">
    <feImage href="data:image/png;base64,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" x="0" y="0" width="100%" height="100%" preserveAspectRatio="none" result="map"/>
    <feDisplacementMap in="SourceGraphic" in2="map" scale="40" xChannelSelector="R" yChannelSelector="G"/>
  </filter>
</svg>`;
