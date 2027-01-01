/**
 * 工作台三栏宽度计算与本地持久化。
 *
 * @author chiangyang
 */

/**
 * 三栏布局：左栏 / 右栏宽度（px），中间区占据剩余空间。
 *
 * @author chiangyang
 */
export interface WorkbenchLayout {
  left: number;
  right: number;
}

// 分隔条宽度、左右栏与中间区的宽度上下限（px）、默认布局及 localStorage 键
export const HANDLE_WIDTH = 6;
export const LEFT_MIN = 180;
export const LEFT_MAX = 480;
export const RIGHT_MIN = 220;
export const RIGHT_MAX = 640;
export const CENTER_MIN = 320;
export const DEFAULT_LAYOUT: WorkbenchLayout = { left: 256, right: 320 };
export const LAYOUT_STORAGE_KEY = "specpilot.workbench.layout";

/**
 * 拖动左分隔条时限制左栏宽度，保证中间区不小于 CENTER_MIN。
 *
 * @param containerWidth 容器总宽
 * @param right 右栏当前宽度
 * @param proposed 拖动得到的期望宽度
 * @returns 夹取后的左栏宽度
 *
 * @author chiangyang
 */
export function clampLeftWidth(containerWidth: number, right: number, proposed: number): number {
  const maxByCenter = containerWidth - right - HANDLE_WIDTH * 2 - CENTER_MIN;
  // 上限取 LEFT_MAX 与「保证中间区 ≥ CENTER_MIN」的较小者，但不低于 LEFT_MIN；过窄窗口的收敛交给 normalizeLayout
  const max = Math.max(LEFT_MIN, Math.min(LEFT_MAX, maxByCenter));
  return Math.round(Math.min(Math.max(proposed, LEFT_MIN), max));
}

/**
 * 拖动右分隔条时限制右栏宽度，保证中间区不小于 CENTER_MIN。
 *
 * @param containerWidth 容器总宽
 * @param left 左栏当前宽度
 * @param proposed 拖动得到的期望宽度
 * @returns 夹取后的右栏宽度
 *
 * @author chiangyang
 */
export function clampRightWidth(containerWidth: number, left: number, proposed: number): number {
  const maxByCenter = containerWidth - left - HANDLE_WIDTH * 2 - CENTER_MIN;
  // 同 clampLeftWidth：上限不低于 RIGHT_MIN
  const max = Math.max(RIGHT_MIN, Math.min(RIGHT_MAX, maxByCenter));
  return Math.round(Math.min(Math.max(proposed, RIGHT_MIN), max));
}

/**
 * 窗口尺寸变化时收敛布局：先压右栏到最小值，不够再压左栏。
 *
 * @param containerWidth 容器总宽
 * @param layout 当前布局
 * @returns 收敛后的布局；窗口极窄时至少保留各栏最小宽度
 *
 * @author chiangyang
 */
export function normalizeLayout(containerWidth: number, layout: WorkbenchLayout): WorkbenchLayout {
  let left = Math.min(Math.max(Math.round(layout.left), LEFT_MIN), LEFT_MAX);
  let right = Math.min(Math.max(Math.round(layout.right), RIGHT_MIN), RIGHT_MAX);
  // maxSum 为两栏可用总宽；窗口极窄时以 LEFT_MIN + RIGHT_MIN 兜底，保证不出现负的可用宽度
  const maxSum = Math.max(containerWidth - HANDLE_WIDTH * 2 - CENTER_MIN, LEFT_MIN + RIGHT_MIN);
  const overflow = left + right - maxSum;
  if (overflow > 0) {
    const rightCut = Math.min(overflow, right - RIGHT_MIN);
    right -= rightCut;
    left -= Math.min(overflow - rightCut, left - LEFT_MIN);
  }
  return { left, right };
}

/**
 * 解析持久化值；非法或越界时回退默认/边界值。
 *
 * @param raw localStorage 原始字符串
 * @returns 布局；解析失败或字段非法时返回默认布局的副本
 *
 * @author chiangyang
 */
export function parseLayout(raw: string | null): WorkbenchLayout {
  if (!raw) return { ...DEFAULT_LAYOUT };
  try {
    const v = JSON.parse(raw) as Partial<WorkbenchLayout>;
    if (
      typeof v.left !== "number" ||
      typeof v.right !== "number" ||
      !Number.isFinite(v.left) ||
      !Number.isFinite(v.right)
    ) {
      return { ...DEFAULT_LAYOUT };
    }
    return {
      left: Math.min(Math.max(Math.round(v.left), LEFT_MIN), LEFT_MAX),
      right: Math.min(Math.max(Math.round(v.right), RIGHT_MIN), RIGHT_MAX),
    };
  } catch {
    return { ...DEFAULT_LAYOUT };
  }
}

/**
 * 从 localStorage 读取布局；存储不可用时返回默认布局。
 *
 * @returns 布局
 *
 * @author chiangyang
 */
export function loadLayout(): WorkbenchLayout {
  try {
    return parseLayout(localStorage.getItem(LAYOUT_STORAGE_KEY));
  } catch {
    return { ...DEFAULT_LAYOUT };
  }
}

/**
 * 把布局写入 localStorage；存储不可用时忽略（仅失去记忆能力）。
 *
 * @param layout 要保存的布局
 *
 * @author chiangyang
 */
export function saveLayout(layout: WorkbenchLayout): void {
  try {
    localStorage.setItem(LAYOUT_STORAGE_KEY, JSON.stringify(layout));
  } catch {
    /* 存储不可用时忽略（仅失去记忆能力） */
  }
}

/** 文件树显隐的 localStorage 键。 @author chiangyang */
export const TREE_VISIBLE_KEY = "specpilot.workbench.showTree";

/**
 * 解析显隐持久化值；仅显式写入 "0" 视为隐藏，其余（含 null）均显示。
 *
 * @param raw localStorage 原始字符串
 * @returns 是否显示
 *
 * @author chiangyang
 */
export function parseTreeVisible(raw: string | null): boolean {
  return raw !== "0";
}

/**
 * 读取文件树显隐状态；存储不可用时默认显示。
 *
 * @returns 是否显示
 *
 * @author chiangyang
 */
export function loadTreeVisible(): boolean {
  try {
    return parseTreeVisible(localStorage.getItem(TREE_VISIBLE_KEY));
  } catch {
    return true;
  }
}

/**
 * 写入文件树显隐状态；存储不可用时忽略。
 *
 * @param visible 是否显示
 *
 * @author chiangyang
 */
export function saveTreeVisible(visible: boolean): void {
  try {
    localStorage.setItem(TREE_VISIBLE_KEY, visible ? "1" : "0");
  } catch {
    /* 存储不可用时忽略 */
  }
}

/** 左侧栏显隐的 localStorage 键。 @author chiangyang */
export const LEFT_VISIBLE_KEY = "specpilot.workbench.showLeft";

/**
 * 解析左侧栏显隐持久化值；仅显式写入 "0" 视为隐藏，其余（含 null）均显示。
 *
 * @param raw localStorage 原始字符串
 * @returns 是否显示
 *
 * @author chiangyang
 */
export function parseLeftVisible(raw: string | null): boolean {
  return raw !== "0";
}

/**
 * 读取左侧栏显隐状态；存储不可用时默认显示。
 *
 * @returns 是否显示
 *
 * @author chiangyang
 */
export function loadLeftVisible(): boolean {
  try {
    return parseLeftVisible(localStorage.getItem(LEFT_VISIBLE_KEY));
  } catch {
    return true;
  }
}

/**
 * 写入左侧栏显隐状态；存储不可用时忽略。
 *
 * @param visible 是否显示
 *
 * @author chiangyang
 */
export function saveLeftVisible(visible: boolean): void {
  try {
    localStorage.setItem(LEFT_VISIBLE_KEY, visible ? "1" : "0");
  } catch {
    /* 存储不可用时忽略 */
  }
}

/**
 * 按左右侧栏显隐生成网格列模板。
 *
 * @param layout 当前布局
 * @param showLeft 是否显示左侧栏
 * @param showRight 是否显示右侧栏
 * @returns CSS `grid-template-columns` 值，可见侧栏各带一条分隔条列
 *
 * @author chiangyang
 */
export function gridColumns(
  layout: WorkbenchLayout,
  showLeft: boolean,
  showRight: boolean,
): string {
  const cols: string[] = [];
  if (showLeft) cols.push(`${layout.left}px`, `${HANDLE_WIDTH}px`);
  cols.push("minmax(0, 1fr)");
  if (showRight) cols.push(`${HANDLE_WIDTH}px`, `${layout.right}px`);
  return cols.join(" ");
}
