import { describe, expect, it, vi, beforeEach, afterEach } from "vitest";
import { BATCH_FLUSH_THRESHOLD, createBatcher, createSeqDeduper } from "./stream";

describe("createBatcher", () => {
  beforeEach(() => {
    vi.useFakeTimers();
  });
  afterEach(() => {
    vi.useRealTimers();
  });

  it("merges items within 33ms and flushes once", () => {
    const emit = vi.fn();
    const b = createBatcher<number>(emit);
    b.push(1);
    b.push(2);
    expect(emit).not.toHaveBeenCalled();
    vi.advanceTimersByTime(33);
    expect(emit).toHaveBeenCalledTimes(1);
    expect(emit).toHaveBeenCalledWith([1, 2]);
    expect(b.size()).toBe(0);
  });

  it("flushes immediately at 64 items", () => {
    const emit = vi.fn();
    const b = createBatcher<number>(emit);
    for (let i = 0; i < BATCH_FLUSH_THRESHOLD; i++) b.push(i);
    expect(emit).toHaveBeenCalledTimes(1);
    expect(emit.mock.calls[0][0]).toHaveLength(BATCH_FLUSH_THRESHOLD);
  });

  it("flush() drains pending items", () => {
    const emit = vi.fn();
    const b = createBatcher<string>(emit);
    b.push("a");
    b.flush();
    expect(emit).toHaveBeenCalledWith(["a"]);
  });
});

describe("createSeqDeduper", () => {
  it("accepts only strictly increasing sequences", () => {
    const d = createSeqDeduper();
    expect(d(1)).toBe(true);
    expect(d(1)).toBe(false);
    expect(d(2)).toBe(true);
    expect(d(0)).toBe(false);
    expect(d(5)).toBe(true);
  });
});
