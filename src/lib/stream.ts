/**
 * 流式事件批处理（NFR-2：33ms 合并，seq 去重，64 条阈值强制冲刷）。
 *
 * @author chiangyang
 */

/** 合并窗口（ms）：窗口内的多次 push 只触发一次 emit。 @author chiangyang */
export const BATCH_INTERVAL_MS = 33;
/** 缓冲达到该条数时不再等待窗口，立即冲刷。 @author chiangyang */
export const BATCH_FLUSH_THRESHOLD = 64;

/**
 * 批处理器接口。
 *
 * @author chiangyang
 */
export interface Batcher<T> {
  push(item: T): void;
  flush(): void;
  size(): number;
}

/**
 * 创建批处理器：`push` 入缓冲并按窗口合并，到期或达到阈值时把整批交给 `emit`。
 *
 * @param emit 批量回调，参数为本批全部条目
 * @param intervalMs 合并窗口（ms）
 * @returns 批处理器
 *
 * @author chiangyang
 */
export function createBatcher<T>(
  emit: (items: T[]) => void,
  intervalMs: number = BATCH_INTERVAL_MS,
): Batcher<T> {
  let buffer: T[] = [];
  let timer: ReturnType<typeof setTimeout> | null = null;

  /** 清掉待执行的定时器并把缓冲整批 emit（缓冲为空时不触发）。 @author chiangyang */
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

  // 实现 Batcher：push 入缓冲，flush 手动冲刷，size 暴露当前缓冲长度
  return {
    push(item: T) {
      buffer.push(item);
      // 高频流下达到阈值即刻冲刷，避免单批积压过多
      if (buffer.length >= BATCH_FLUSH_THRESHOLD) {
        flush();
        return;
      }
      // 只在没有待触发定时器时新建，保证同一窗口内的事件合并成一批
      if (timer === null) {
        timer = setTimeout(flush, intervalMs);
      }
    },
    flush,
    size: () => buffer.length,
  };
}

/**
 * 按 seq 去重：只接受严格递增的 seq。
 *
 * @returns 判定函数，入参为事件 seq；接受返回 true，重复 / 回退返回 false
 *
 * @author chiangyang
 */
export function createSeqDeduper(): (seq: number) => boolean {
  let last = -1;
  return (seq: number) => {
    if (seq <= last) return false;
    last = seq;
    return true;
  };
}
