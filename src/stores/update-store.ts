import { create } from "zustand";
import { listen } from "@tauri-apps/api/event";
import { call } from "../lib/ipc";

export type UpdateStatus =
  | { status: "idle" }
  | { status: "checking" }
  | { status: "available"; version: string; releaseNotes?: string | null }
  | { status: "not-available" }
  | { status: "downloading"; percent?: number }
  | { status: "downloaded" }
  | { status: "error"; message: string };

interface UpdateState {
  status: UpdateStatus;
  setStatus: (status: UpdateStatus) => void;
  reset: () => void;
  check: () => Promise<void>;
  download: () => Promise<void>;
  install: () => Promise<void>;
}

function errorMessage(e: unknown): string {
  return String((e as { message?: string })?.message ?? e);
}

export const useUpdateStore = create<UpdateState>((set) => ({
  status: { status: "idle" },
  setStatus: (status) => set({ status }),
  reset: () => set({ status: { status: "idle" } }),
  async check() {
    try {
      await call("update_check");
    } catch (e) {
      set({ status: { status: "error", message: errorMessage(e) } });
    }
  },
  async download() {
    try {
      await call("update_download");
    } catch (e) {
      set({ status: { status: "error", message: errorMessage(e) } });
    }
  },
  async install() {
    try {
      await call("update_install");
    } catch (e) {
      set({ status: { status: "error", message: errorMessage(e) } });
    }
  },
}));

/** 订阅 update://status 事件（App 启动调用一次）；返回取消函数。 */
export function subscribeUpdateEvents(): () => void {
  let unlisten: (() => void) | undefined;
  let cancelled = false;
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
