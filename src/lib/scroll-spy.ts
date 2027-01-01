/**
 * 设置面板滚动联动：根据内容区滚动位置判断当前应高亮的分类（TMD 同款判定）。
 *
 * @author chiangyang
 */

/**
 * 参与联动的区块：id 与其相对滚动容器的顶部偏移。
 *
 * @author chiangyang
 */
export interface SectionOffset {
  id: string;
  top: number;
}

/**
 * 计算当前应高亮的分类 id。
 *
 * @param offsets 各区块偏移（按文档顺序）
 * @param scrollTop 容器当前滚动位置
 * @param clientHeight 容器可视高度
 * @param scrollHeight 容器内容总高
 * @param tolerance 区块顶部越过容器顶部的容差（px）
 * @returns 当前分类 id；无区块返回空串
 *
 * @author chiangyang
 */
export function activeSectionAt(
  offsets: SectionOffset[],
  scrollTop: number,
  clientHeight: number,
  scrollHeight: number,
  tolerance = 32,
): string {
  if (offsets.length === 0) return "";
  let current = offsets[0].id;
  for (const s of offsets) {
    if (s.top - scrollTop > tolerance) break;
    current = s.id;
  }
  // 滚到底部时末尾区块可能够不到顶部阈值（下方内容不足一屏），强制落末类
  if (scrollTop + clientHeight >= scrollHeight - 4) {
    current = offsets[offsets.length - 1].id;
  }
  return current;
}
