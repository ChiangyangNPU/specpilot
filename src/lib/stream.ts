// 流式事件批处理（NFR-2：33ms 合并，seq 去重，64 条阈值强制冲刷）。

export const BATCH_INTERVAL_MS = 33;
export const BATCH_FLUSH_THRESHOLD = 64;

export interface Batcher<T> {
  push(item: T): void;
  flush(): void;
  size(): number;
}

export function createBatcher<T>(
  emit: (items: T[]) => void,
  intervalMs: number = BATCH_INTERVAL_MS,
): Batcher<T> {
  let buffer: T[] = [];
  let timer: ReturnType<typeof setTimeout> | null = null;

  const flush = () => {
    if (timer !== null) {
      clearTimeout(timer);
      timer = null;
    }
    if (buffer.length === 0) return;
    const batch = buffer;
    buffer = [];
    emit(batch);
  };

  return {
    push(item: T) {
      buffer.push(item);
      if (buffer.length >= BATCH_FLUSH_THRESHOLD) {
        flush();
        return;
      }
      if (timer === null) {
        timer = setTimeout(flush, intervalMs);
      }
    },
    flush,
    size: () => buffer.length,
  };
}

/** 按 seq 去重：只接受严格递增的 seq。 */
export function createSeqDeduper(): (seq: number) => boolean {
  let last = -1;
  return (seq: number) => {
    if (seq <= last) return false;
    last = seq;
    return true;
  };
}
