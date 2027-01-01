// NFR-2：流式批处理端到端延迟 ≤ 300ms（真实定时器测量）。
import { describe, expect, it } from "vitest";
import { createBatcher } from "./stream";

describe("stream batch latency", () => {
  it("delivers a pushed item within 300ms", async () => {
    const start = performance.now();
    const delivered: number[] = [];
    const batcher = createBatcher<number>((items) => {
      delivered.push(performance.now() - start);
      expect(items.length).toBeGreaterThan(0);
    });
    batcher.push(1);
    await new Promise((resolve) => setTimeout(resolve, 300));
    expect(delivered.length).toBe(1);
    expect(delivered[0]).toBeLessThan(300);
  });
});
