import { zhCN, type MessageKey } from "./zh-CN";
import { enUS } from "./en-US";

export type Language = "zh-CN" | "en-US";

export const LANGUAGES: Language[] = ["zh-CN", "en-US"];
export const LANGUAGE_STORAGE_KEY = "specpilot.language";

const catalogs: Record<Language, Record<MessageKey, string>> = {
  "zh-CN": zhCN,
  "en-US": enUS,
};

export function normalizeLanguage(value: unknown): Language {
  return value === "en-US" ? "en-US" : "zh-CN";
}

function initialLanguage(): Language {
  try {
    if (typeof localStorage !== "undefined") {
      return normalizeLanguage(localStorage.getItem(LANGUAGE_STORAGE_KEY));
    }
  } catch {
    /* 忽略 */
  }
  return "zh-CN";
}

let current: Language = initialLanguage();

export function getLanguage(): Language {
  return current;
}

export function setLanguage(lang: Language): void {
  const next = normalizeLanguage(lang);
  current = next;
  try {
    if (typeof document !== "undefined") document.documentElement.lang = next === "en-US" ? "en" : "zh-CN";
    if (typeof localStorage !== "undefined") {
      localStorage.setItem(LANGUAGE_STORAGE_KEY, next);
    }
  } catch {
    /* 忽略 */
  }
}

// 初始化时同步 <html lang>
if (typeof document !== "undefined") {
  document.documentElement.lang = current === "en-US" ? "en" : "zh-CN";
}

export function t(key: MessageKey, params?: Record<string, string | number>): string {
  const template = catalogs[current][key] ?? key;
  if (!params) return template;
  return template.replace(/\{(\w+)\}/g, (_, name: string) =>
    name in params ? String(params[name]) : `{${name}}`,
  );
}

export type { MessageKey };
