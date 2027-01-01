// 工作台三栏宽度计算与本地持久化。

export interface WorkbenchLayout {
  left: number;
  right: number;
}

export const HANDLE_WIDTH = 6;
export const LEFT_MIN = 180;
export const LEFT_MAX = 480;
export const RIGHT_MIN = 220;
export const RIGHT_MAX = 640;
export const CENTER_MIN = 320;
export const DEFAULT_LAYOUT: WorkbenchLayout = { left: 256, right: 320 };
export const LAYOUT_STORAGE_KEY = "specpilot.workbench.layout";

/** 拖动左分隔条时限制左栏宽度，保证中间区不小于 CENTER_MIN。 */
export function clampLeftWidth(containerWidth: number, right: number, proposed: number): number {
  const maxByCenter = containerWidth - right - HANDLE_WIDTH * 2 - CENTER_MIN;
  const max = Math.max(LEFT_MIN, Math.min(LEFT_MAX, maxByCenter));
  return Math.round(Math.min(Math.max(proposed, LEFT_MIN), max));
}

/** 拖动右分隔条时限制右栏宽度，保证中间区不小于 CENTER_MIN。 */
export function clampRightWidth(containerWidth: number, left: number, proposed: number): number {
  const maxByCenter = containerWidth - left - HANDLE_WIDTH * 2 - CENTER_MIN;
  const max = Math.max(RIGHT_MIN, Math.min(RIGHT_MAX, maxByCenter));
  return Math.round(Math.min(Math.max(proposed, RIGHT_MIN), max));
}

/** 窗口尺寸变化时收敛布局：先压右栏到最小值，不够再压左栏。 */
export function normalizeLayout(containerWidth: number, layout: WorkbenchLayout): WorkbenchLayout {
  let left = Math.min(Math.max(Math.round(layout.left), LEFT_MIN), LEFT_MAX);
  let right = Math.min(Math.max(Math.round(layout.right), RIGHT_MIN), RIGHT_MAX);
  const maxSum = Math.max(containerWidth - HANDLE_WIDTH * 2 - CENTER_MIN, LEFT_MIN + RIGHT_MIN);
  const overflow = left + right - maxSum;
  if (overflow > 0) {
    const rightCut = Math.min(overflow, right - RIGHT_MIN);
    right -= rightCut;
    left -= Math.min(overflow - rightCut, left - LEFT_MIN);
  }
  return { left, right };
}

/** 解析持久化值；非法或越界时回退默认/边界值。 */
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

export function loadLayout(): WorkbenchLayout {
  try {
    return parseLayout(localStorage.getItem(LAYOUT_STORAGE_KEY));
  } catch {
    return { ...DEFAULT_LAYOUT };
  }
}

export function saveLayout(layout: WorkbenchLayout): void {
  try {
    localStorage.setItem(LAYOUT_STORAGE_KEY, JSON.stringify(layout));
  } catch {
    /* 存储不可用时忽略（仅失去记忆能力） */
  }
}

export const TREE_VISIBLE_KEY = "specpilot.workbench.showTree";

export function parseTreeVisible(raw: string | null): boolean {
  return raw !== "0";
}

export function loadTreeVisible(): boolean {
  try {
    return parseTreeVisible(localStorage.getItem(TREE_VISIBLE_KEY));
  } catch {
    return true;
  }
}

export function saveTreeVisible(visible: boolean): void {
  try {
    localStorage.setItem(TREE_VISIBLE_KEY, visible ? "1" : "0");
  } catch {
    /* 存储不可用时忽略 */
  }
}

export const LEFT_VISIBLE_KEY = "specpilot.workbench.showLeft";

export function parseLeftVisible(raw: string | null): boolean {
  return raw !== "0";
}

export function loadLeftVisible(): boolean {
  try {
    return parseLeftVisible(localStorage.getItem(LEFT_VISIBLE_KEY));
  } catch {
    return true;
  }
}

export function saveLeftVisible(visible: boolean): void {
  try {
    localStorage.setItem(LEFT_VISIBLE_KEY, visible ? "1" : "0");
  } catch {
    /* 存储不可用时忽略 */
  }
}

/** 按左右侧栏显隐生成网格列模板。 */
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
