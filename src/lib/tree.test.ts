import { describe, expect, it } from "vitest";
import { buildTree, parseCollapsedDirs } from "./tree";

describe("file tree", () => {
  it("builds nested directories with directories first and natural sort", () => {
    const nodes = buildTree([
      { path: "src/views/Workbench.tsx", isDir: false },
      { path: "src/lib/tree.ts", isDir: false },
      { path: "src/lib", isDir: true },
      { path: "README.md", isDir: false },
      { path: "src", isDir: true },
      { path: "docs/10-b.md", isDir: false },
      { path: "docs/2-a.md", isDir: false },
    ]);

    expect(nodes.map((n) => n.name)).toEqual(["docs", "src", "README.md"]);
    const docs = nodes.find((n) => n.name === "docs")!;
    expect(docs.children.map((n) => n.name)).toEqual(["2-a.md", "10-b.md"]);

    const src = nodes.find((n) => n.name === "src")!;
    expect(src.children.map((n) => n.name)).toEqual(["lib", "views"]);
    const lib = src.children.find((n) => n.name === "lib")!;
    expect(lib.path).toBe("src/lib");
    expect(lib.children.map((n) => n.path)).toEqual(["src/lib/tree.ts"]);
  });

  it("synthesizes missing parent directories and ignores empty/duplicate paths", () => {
    const nodes = buildTree([
      { path: "a/b/c.txt", isDir: false },
      { path: "a/b/c.txt", isDir: false },
      { path: "", isDir: false },
    ]);
    expect(nodes).toHaveLength(1);
    expect(nodes[0].name).toBe("a");
    expect(nodes[0].children[0].name).toBe("b");
    expect(nodes[0].children[0].children).toHaveLength(1);
  });

  it("parses collapsed dir lists defensively", () => {
    expect(parseCollapsedDirs(null)).toEqual([]);
    expect(parseCollapsedDirs("not json")).toEqual([]);
    expect(parseCollapsedDirs('{"a":1}')).toEqual([]);
    expect(parseCollapsedDirs('["src","docs",1,null]')).toEqual(["src", "docs"]);
  });
});
