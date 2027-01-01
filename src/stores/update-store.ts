/**
 * 应用更新 store：维护检查 / 下载 / 安装的状态机，状态由后端经 `update://status` 事件推送。
 *
 * @author chiangyang
 */
import { create } from "zustand";
import { listen } from "@tauri-apps/api/event";
import { call } from "../lib/ipc";

/**
 * 更新状态机：idle → checking → available / not-available → downloading → downloaded，任一步失败进入 error。
 *
 * @author chiangyang
 */
export type UpdateStatus =
  | { status: "idle" }
  | { status: "checking" }
  | { status: "available"; version: string; releaseNotes?: string | null }
  | { status: "not-available" }
  | { status: "downloading"; percent?: number }
  | { status: "downloaded" }
  | { status: "error"; message: string };

/**
 * 更新 store 状态。
 *
 * @author chiangyang
 */
interface UpdateState {
  status: UpdateStatus;
  setStatus: (status: UpdateStatus) => void;
  reset: () => void;
  check: () => Promise<void>;
  download: () => Promise<void>;
  install: () => Promise<void>;
}

/**
 * 从任意 thrown 值提取错误文本。
 *
 * @param e 任意 thrown 值
 * @returns 错误文本
 *
 * @author chiangyang
 */
function errorMessage(e: unknown): string {
  return String((e as { message?: string })?.message ?? e);
}

/**
 * 更新 store 创建函数。
 *
 * @author chiangyang
 */
export const useUpdateStore = create<UpdateState>((set) => ({
  status: { status: "idle" },
  /** 直接写入状态（供 update://status 事件调用）。 @author chiangyang */
  setStatus: (status) => set({ status }),
  /** 重置为 idle。 @author chiangyang */
  reset: () => set({ status: { status: "idle" } }),
  // check / download / install 只负责触发后端命令；中间状态与结果由后端经 update://status 事件推送，此处仅在失败时置 error
  /**
   * 触发检查更新。
   *
   * @author chiangyang
   */
  async check() {
    try {
      await call("update_check");
    } catch (e) {
      set({ status: { status: "error", message: errorMessage(e) } });
    }
  },
  /**
   * 触发下载更新包。
   *
   * @author chiangyang
   */
  async download() {
    try {
      await call("update_download");
    } catch (e) {
      set({ status: { status: "error", message: errorMessage(e) } });
    }
  },
  /**
   * 触发安装已下载的更新。
   *
   * @author chiangyang
   */
  async install() {
    try {
      await call("update_install");
    } catch (e) {
      set({ status: { status: "error", message: errorMessage(e) } });
    }
  },
}));

/**
 * 订阅 update://status 事件（App 启动调用一次）；返回取消函数。
 *
 * @returns 取消订阅函数
 *
 * @author chiangyang
 */
export function subscribeUpdateEvents(): () => void {
  let unlisten: (() => void) | undefined;
  let cancelled = false;
  // listen 是异步的：若注册完成前调用方已取消，拿到 unlisten 后立即注销，避免泄漏监听
  void (async () => {
    try {
      const fn = await listen<UpdateStatus>("update://status", (e) => {
        useUpdateStore.getState().setStatus(e.payload);
      });
      if (cancelled) fn();
      else unlisten = fn;
    } catch {
      /* 非 Tauri 环境忽略 */
    }
  })();
  return () => {
    cancelled = true;
    unlisten?.();
  };
}
