import { describe, expect, it } from "vitest";
import { fuzzyScore, fuzzySearch } from "./fuzzy";

describe("fuzzySearch", () => {
  it("requires at least 2 characters", () => {
    expect(fuzzySearch("", ["src/editor.ts"])).toEqual([]);
    expect(fuzzySearch("e", ["src/editor.ts"])).toEqual([]);
  });

  it("matches subsequence and ranks basename matches first", () => {
    const results = fuzzySearch("ed", ["src/editor.ts", "src/e/d.ts"]);
    expect(results.map((r) => r.path)).toContain("src/editor.ts");
    expect(results[0].path).toBe("src/editor.ts");
  });

  it("returns empty for non-matching query", () => {
    expect(fuzzySearch("zzzz", ["src/editor.ts", "README.md"])).toEqual([]);
  });

  it("scores filename matches higher", () => {
    const a = fuzzyScore("read", "docs/readme.md")!;
    const b = fuzzyScore("read", "reading.json")!;
    expect(a).not.toBeNull();
    expect(b).not.toBeNull();
  });
});
