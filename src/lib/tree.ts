import type { FileEntryDto } from "./types";

export interface TreeNode {
  name: string;
  path: string;
  isDir: boolean;
  children: TreeNode[];
}

export const TREE_COLLAPSED_KEY = "specpilot.tree.collapsed";

export function parseCollapsedDirs(raw: string | null): string[] {
  if (!raw) return [];
  try {
    const value = JSON.parse(raw) as unknown;
    if (!Array.isArray(value)) return [];
    return value.filter((v): v is string => typeof v === "string");
  } catch {
    return [];
  }
}

/** 把扁平路径列表构建为按目录分层的树：目录优先、名称自然排序、自动补齐缺失的父目录。 */
export function buildTree(entries: Pick<FileEntryDto, "path" | "isDir">[]): TreeNode[] {
  const root: TreeNode = { name: "", path: "", isDir: true, children: [] };
  const dirs = new Map<string, TreeNode>([["", root]]);

  const ensureDir = (path: string): TreeNode => {
    const existing = dirs.get(path);
    if (existing) return existing;
    const slash = path.lastIndexOf("/");
    const parentPath = slash < 0 ? "" : path.slice(0, slash);
    const name = slash < 0 ? path : path.slice(slash + 1);
    const parent = ensureDir(parentPath);
    const node: TreeNode = { name, path, isDir: true, children: [] };
    parent.children.push(node);
    dirs.set(path, node);
    return node;
  };

  for (const entry of entries) {
    const path = entry.path.replace(/^\/+|\/+$/g, "");
    if (!path) continue;
    if (entry.isDir) {
      ensureDir(path);
      continue;
    }
    const slash = path.lastIndexOf("/");
    const parentPath = slash < 0 ? "" : path.slice(0, slash);
    const name = slash < 0 ? path : path.slice(slash + 1);
    const parent = parentPath ? ensureDir(parentPath) : root;
    if (!parent.children.some((c) => c.path === path)) {
      parent.children.push({ name, path, isDir: false, children: [] });
    }
  }

  const sortRec = (node: TreeNode) => {
    node.children.sort((a, b) => {
      if (a.isDir !== b.isDir) return a.isDir ? -1 : 1;
      return a.name.localeCompare(b.name, undefined, { numeric: true, sensitivity: "base" });
    });
    for (const child of node.children) {
      if (child.isDir) sortRec(child);
    }
  };
  sortRec(root);
  return root.children;
}

export function loadCollapsedDirs(): Set<string> {
  try {
    return new Set(parseCollapsedDirs(localStorage.getItem(TREE_COLLAPSED_KEY)));
  } catch {
    return new Set();
  }
}

export function saveCollapsedDirs(collapsed: Set<string>): void {
  try {
    localStorage.setItem(TREE_COLLAPSED_KEY, JSON.stringify([...collapsed]));
  } catch {
    /* 忽略存储异常 */
  }
}
