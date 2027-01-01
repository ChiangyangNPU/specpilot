// 设置面板滚动联动：根据内容区滚动位置判断当前应高亮的分类（TMD 同款判定）。
export interface SectionOffset {
  id: string;
  top: number;
}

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
