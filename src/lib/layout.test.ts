import { describe, expect, it } from "vitest";
import {
  CENTER_MIN,
  DEFAULT_LAYOUT,
  HANDLE_WIDTH,
  LEFT_MAX,
  LEFT_MIN,
  RIGHT_MAX,
  RIGHT_MIN,
  clampLeftWidth,
  clampRightWidth,
  gridColumns,
  normalizeLayout,
  parseLayout,
  parseLeftVisible,
  parseTreeVisible,
} from "./layout";

describe("workbench layout", () => {
  it("clamps left width to bounds and keeps center minimum", () => {
    expect(clampLeftWidth(1400, 320, 100)).toBe(LEFT_MIN);
    expect(clampLeftWidth(1400, 320, 999)).toBe(LEFT_MAX);
    // 1400 - 320 - 12 - 320 = 748 > LEFT_MAX，所以上限仍是 LEFT_MAX
    const narrowMax = 900 - 320 - HANDLE_WIDTH * 2 - CENTER_MIN; // 248
    expect(clampLeftWidth(900, 320, 400)).toBe(narrowMax);
  });

  it("clamps right width to bounds and keeps center minimum", () => {
    expect(clampRightWidth(1400, 256, 50)).toBe(RIGHT_MIN);
    expect(clampRightWidth(1400, 256, 999)).toBe(RIGHT_MAX);
    const narrowMax = 900 - 256 - HANDLE_WIDTH * 2 - CENTER_MIN; // 312
    expect(clampRightWidth(900, 256, 600)).toBe(narrowMax);
  });

  it("normalizes overflow by shrinking right first then left", () => {
    const width = LEFT_MAX + RIGHT_MAX + HANDLE_WIDTH * 2 + CENTER_MIN - 100; // 需要压缩 100
    const out = normalizeLayout(width, { left: LEFT_MAX, right: RIGHT_MAX });
    expect(out.right).toBe(RIGHT_MAX - 100);
    expect(out.left).toBe(LEFT_MAX);
    expect(out.left + out.right + HANDLE_WIDTH * 2 + CENTER_MIN).toBe(width);

    const tiny = normalizeLayout(700, { left: 400, right: 400 });
    expect(tiny.left).toBe(LEFT_MIN);
    expect(tiny.right).toBe(RIGHT_MIN);
  });

  it("parses persisted layout and falls back on invalid input", () => {
    expect(parseLayout(null)).toEqual(DEFAULT_LAYOUT);
    expect(parseLayout("not json")).toEqual(DEFAULT_LAYOUT);
    expect(parseLayout(JSON.stringify({ left: "x", right: 300 }))).toEqual(DEFAULT_LAYOUT);
    expect(parseLayout(JSON.stringify({ left: 20, right: 9999 }))).toEqual({
      left: LEFT_MIN,
      right: RIGHT_MAX,
    });
    expect(parseLayout(JSON.stringify({ left: 300.4, right: 400.6 }))).toEqual({
      left: 300,
      right: 401,
    });
  });

  it("parses file tree visibility flag", () => {
    expect(parseTreeVisible(null)).toBe(true);
    expect(parseTreeVisible("1")).toBe(true);
    expect(parseTreeVisible("0")).toBe(false);
  });

  it("parses left sidebar visibility flag", () => {
    expect(parseLeftVisible(null)).toBe(true);
    expect(parseLeftVisible("1")).toBe(true);
    expect(parseLeftVisible("0")).toBe(false);
  });

  it("builds grid columns for each sidebar visibility combination", () => {
    const layout = { left: 256, right: 320 };
    expect(gridColumns(layout, true, true)).toBe(
      `256px ${HANDLE_WIDTH}px minmax(0, 1fr) ${HANDLE_WIDTH}px 320px`,
    );
    expect(gridColumns(layout, false, true)).toBe(
      `minmax(0, 1fr) ${HANDLE_WIDTH}px 320px`,
    );
    expect(gridColumns(layout, true, false)).toBe(
      `256px ${HANDLE_WIDTH}px minmax(0, 1fr)`,
    );
    expect(gridColumns(layout, false, false)).toBe("minmax(0, 1fr)");
  });
});
