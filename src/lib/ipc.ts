import { invoke } from "@tauri-apps/api/core";
import type { AppError } from "./types";

/** invoke 封装：把 reject 规范化为 AppError（带 code / message / details）。 */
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

export function errorText(e: unknown): string {
  if (e && typeof e === "object" && "message" in e) {
    const err = e as AppError;
    return `${err.code}: ${err.message}`;
  }
  return String(e);
}
