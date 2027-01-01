import { describe, expect, it } from "vitest";
import { activeSectionAt } from "./scroll-spy";

const offsets = [
  { id: "appearance", top: 0 },
  { id: "agents", top: 300 },
  { id: "skill", top: 600 },
  { id: "pipelines", top: 900 },
  { id: "general", top: 1200 },
];

describe("activeSectionAt", () => {
  it("returns the last section whose top passed the 32px threshold", () => {
    expect(activeSectionAt(offsets, 0, 500, 2000)).toBe("appearance");
    expect(activeSectionAt(offsets, 200, 500, 2000)).toBe("appearance");
    expect(activeSectionAt(offsets, 270, 500, 2000)).toBe("agents");
    expect(activeSectionAt(offsets, 620, 500, 2000)).toBe("skill");
  });

  it("forces the last section at the bottom even if its top is not reached", () => {
    // 内容高度 1300，视口 500：滚到底 scrollTop=800，general（1200）够不到阈值
    expect(activeSectionAt(offsets, 800, 500, 1300)).toBe("general");
  });

  it("handles empty offsets", () => {
    expect(activeSectionAt([], 0, 500, 1000)).toBe("");
  });
});
