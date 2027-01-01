/**
 * 文件树工具：把后端返回的扁平路径列表构建为分层树，并持久化目录折叠状态。
 *
 * @author chiangyang
 */
import type { FileEntryDto } from "./types";

/**
 * 文件树节点（视图模型，与组件渲染解耦）。
 *
 * @author chiangyang
 */
export interface TreeNode {
  name: string;
  path: string;
  isDir: boolean;
  children: TreeNode[];
}

/** 折叠目录路径列表的 localStorage 键。 @author chiangyang */
export const TREE_COLLAPSED_KEY = "specpilot.tree.collapsed";

/**
 * 解析持久化的折叠目录列表；非数组或解析失败返回空数组，非字符串项被过滤掉。
 *
 * @param raw localStorage 原始字符串
 * @returns 折叠目录路径数组
 *
 * @author chiangyang
 */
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

/**
 * 把扁平路径列表构建为按目录分层的树：目录优先、名称自然排序、自动补齐缺失的父目录。
 *
 * @param entries 扁平条目（仅需 path 与 isDir）
 * @returns 根层子节点列表
 *
 * @author chiangyang
 */
export function buildTree(entries: Pick<FileEntryDto, "path" | "isDir">[]): TreeNode[] {
  const root: TreeNode = { name: "", path: "", isDir: true, children: [] };
  // dirs 以路径为键缓存目录节点，供后续条目挂载并自动补齐缺失的父目录
  const dirs = new Map<string, TreeNode>([["", root]]);

  /** 确保目录节点存在（不存在则递归创建父级后再创建自身）。 @author chiangyang */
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

  /** 目录优先、名称自然排序（数字按数值比较、忽略大小写），并递归处理子目录。 @author chiangyang */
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

/**
 * 读取折叠目录集合；存储不可用时返回空集合。
 *
 * @returns 折叠目录路径集合
 *
 * @author chiangyang
 */
export function loadCollapsedDirs(): Set<string> {
  try {
    return new Set(parseCollapsedDirs(localStorage.getItem(TREE_COLLAPSED_KEY)));
  } catch {
    return new Set();
  }
}

/**
 * 写入折叠目录集合；存储不可用时忽略。
 *
 * @param collapsed 折叠目录路径集合
 *
 * @author chiangyang
 */
export function saveCollapsedDirs(collapsed: Set<string>): void {
  try {
    localStorage.setItem(TREE_COLLAPSED_KEY, JSON.stringify([...collapsed]));
  } catch {
    /* 忽略存储异常 */
  }
}
