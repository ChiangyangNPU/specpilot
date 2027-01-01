import { beforeEach, describe, expect, it, vi } from "vitest";
import type { FileContentDto, ProjectDto } from "../lib/types";

const invokeMock = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => invokeMock(...args),
}));

import { useAppStore } from "./app-store";

const project: ProjectDto = {
  id: 1,
  name: "demo",
  path: "/tmp/demo",
  lastOpenedAt: 1,
  exists: true,
  isGitRepo: true,
  commands: null,
};

function fileContent(path: string): FileContentDto {
  return {
    path,
    content: "hello",
    eol: "lf",
    mtimeMs: 1,
    language: "plaintext",
    readOnly: false,
  };
}

beforeEach(() => {
  invokeMock.mockReset();
  useAppStore.setState({
    current: project,
    tabs: [],
    activePath: null,
    centerMode: "chat",
    tree: [],
    error: null,
  });
});

describe("app-store openFile", () => {
  it("opens a file from the file tree and switches to the editor view", async () => {
    invokeMock.mockResolvedValueOnce(fileContent("src/main.ts"));
    await useAppStore.getState().openFile("src/main.ts");

    const s = useAppStore.getState();
    expect(s.tabs).toHaveLength(1);
    expect(s.activePath).toBe("src/main.ts");
    expect(s.centerMode).toBe("editor");
    expect(s.error).toBeNull();
  });

  it("switches back to the editor when clicking an already-open file", async () => {
    invokeMock.mockResolvedValueOnce(fileContent("README.md"));
    await useAppStore.getState().openFile("README.md");
    useAppStore.setState({ centerMode: "chat" });

    await useAppStore.getState().openFile("README.md");
    const s = useAppStore.getState();
    expect(invokeMock).toHaveBeenCalledTimes(1);
    expect(s.tabs).toHaveLength(1);
    expect(s.activePath).toBe("README.md");
    expect(s.centerMode).toBe("editor");
  });

  it("records error and does not switch view when read fails", async () => {
    invokeMock.mockRejectedValueOnce({ code: "IO_ERROR", message: "boom" });
    await useAppStore.getState().openFile("missing.ts");
    const s = useAppStore.getState();
    expect(s.tabs).toHaveLength(0);
    expect(s.centerMode).toBe("chat");
    expect(s.error).toContain("boom");
  });

  it("closeAllTabs clears tabs and active path", async () => {
    invokeMock.mockResolvedValueOnce(fileContent("a.ts")).mockResolvedValueOnce(fileContent("b.ts"));
    await useAppStore.getState().openFile("a.ts");
    await useAppStore.getState().openFile("b.ts");
    useAppStore.getState().closeAllTabs();
    const s = useAppStore.getState();
    expect(s.tabs).toEqual([]);
    expect(s.activePath).toBeNull();
  });
});
