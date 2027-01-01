/**
 * Tauri IPC 封装：统一 `invoke` 调用并把失败规范化为 `AppError`，组件与 store 一律经此调用后端命令。
 *
 * @author chiangyang
 */
import { invoke } from "@tauri-apps/api/core";
import type { AppError } from "./types";

/**
 * invoke 封装：把 reject 规范化为 AppError（带 code / message / details）。
 *
 * @param cmd 后端 `#[tauri::command]` 名
 * @param args 命令参数（键为 camelCase，与后端 snake_case 参数名自动对应）
 * @returns 命令返回值
 *
 * @author chiangyang
 */
export async function call<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  try {
    return await invoke<T>(cmd, args);
  } catch (e) {
    if (e && typeof e === "object" && "code" in e) {
      throw e as AppError;
    }
    throw { code: "INTERNAL_ERROR", message: String(e) } satisfies AppError;
  }
}

/**
 * 把任意 thrown 值转为可展示的错误文本。
 *
 * @param e 任意 thrown 值
 * @returns `AppError` 显示为 "code: message"，其他值直接 `String()`
 *
 * @author chiangyang
 */
export function errorText(e: unknown): string {
  if (e && typeof e === "object" && "message" in e) {
    const err = e as AppError;
    return `${err.code}: ${err.message}`;
  }
  return String(e);
}
