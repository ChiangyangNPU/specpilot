/**
 * 轻量 i18n：以 zh-CN 文案表的键类型作为唯一键源，按当前语言取文案并做 `{name}` 插值。
 * 语言选择持久化到 localStorage，切换时同步 `document.documentElement.lang`。
 * 本模块无订阅机制，切换语言后由调用方触发重渲染。
 *
 * @author chiangyang
 */
import { zhCN, type MessageKey } from "./zh-CN";
import { enUS } from "./en-US";

/**
 * 支持的语言标识。
 *
 * @author chiangyang
 */
export type Language = "zh-CN" | "en-US";

/** 支持的语言选项列表。 @author chiangyang */
export const LANGUAGES: Language[] = ["zh-CN", "en-US"];
/** 语言选择的 localStorage 键。 @author chiangyang */
export const LANGUAGE_STORAGE_KEY = "specpilot.language";

/**
 * 语言目录：两种语言共用 `MessageKey` 键集，en-US 缺键在编译期即报错。
 *
 * @author chiangyang
 */
const catalogs: Record<Language, Record<MessageKey, string>> = {
  "zh-CN": zhCN,
  "en-US": enUS,
};

/**
 * 把任意值归一化为受支持的语言；非 en-US 一律视为 zh-CN。
 *
 * @param value 任意值（通常来自 localStorage 或设置）
 * @returns 受支持的语言标识
 *
 * @author chiangyang
 */
export function normalizeLanguage(value: unknown): Language {
  return value === "en-US" ? "en-US" : "zh-CN";
}

/**
 * 读取初始语言：localStorage 中有记录则用之，否则默认 zh-CN。
 *
 * @returns 初始语言
 *
 * @author chiangyang
 */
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

/** 当前语言（模块级单例，由 `setLanguage` 修改）。 @author chiangyang */
let current: Language = initialLanguage();

/**
 * 获取当前语言。
 *
 * @returns 当前语言标识
 *
 * @author chiangyang
 */
export function getLanguage(): Language {
  return current;
}

/**
 * 切换语言：更新当前值、同步 `document.documentElement.lang` 并持久化。
 *
 * @param lang 目标语言（会被归一化）
 *
 * @author chiangyang
 */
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

/**
 * 取文案：`params` 中的值替换 `{name}` 占位符。
 *
 * @param key 文案键
 * @param params 插值参数
 * @returns 当前语言下的文案；缺失键回显键名，未知占位符原样保留
 *
 * @author chiangyang
 */
export function t(key: MessageKey, params?: Record<string, string | number>): string {
  // 缺失键直接回显键名；未知占位符保留 `{name}` 原文，便于排查文案表
  const template = catalogs[current][key] ?? key;
  if (!params) return template;
  return template.replace(/\{(\w+)\}/g, (_, name: string) =>
    name in params ? String(params[name]) : `{${name}}`,
  );
}

export type { MessageKey };
