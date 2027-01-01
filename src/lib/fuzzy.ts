/**
 * 快速打开与 @ 补全共用的模糊搜索：≥2 字符起搜；文件名权重高于目录。
 *
 * @author chiangyang
 */

/**
 * 模糊搜索命中项：路径与得分（越高越靠前）。
 *
 * @author chiangyang
 */
export interface FuzzyMatch {
  path: string;
  score: number;
}

/**
 * 返回匹配分数（越高越好），不匹配返回 null。
 *
 * @param query 查询串（大小写不敏感）
 * @param candidate 候选路径
 * @returns 分数；query 为空返回 0，candidate 不包含 query 的子序列时返回 null
 *
 * @author chiangyang
 */
export function fuzzyScore(query: string, candidate: string): number | null {
  const q = query.toLowerCase();
  const c = candidate.toLowerCase();
  if (q.length === 0) return 0;

  // 子序列匹配
  let qi = 0;
  let firstMatch = -1;
  let lastMatch = -1;
  let contiguousBonus = 0;
  let lastWasMatch = false;
  for (let ci = 0; ci < c.length && qi < q.length; ci++) {
    if (c[ci] === q[qi]) {
      if (firstMatch < 0) firstMatch = ci;
      if (lastWasMatch) contiguousBonus += 4;
      qi++;
      lastWasMatch = true;
      lastMatch = ci;
    } else {
      lastWasMatch = false;
    }
  }
  if (qi < q.length) return null;

  const baseName = c.slice(c.lastIndexOf("/") + 1);
  const inBasename = baseName.includes(q);
  const basenameStart = c.length - baseName.length;
  const matchInBasename = firstMatch >= basenameStart;

  // 基础分 10 + 连续命中奖励；query 整段出现在文件名内 +30，首字符落在文件名内 +10
  let score = 10 + contiguousBonus + (inBasename ? 30 : 0) + (matchInBasename ? 10 : 0);
  // 越早命中越好，路径越短越好
  score += Math.max(0, 20 - (firstMatch - 0));
  score += Math.max(0, 20 - (lastMatch - firstMatch) - q.length);
  score -= Math.floor(c.length / 8);
  return score;
}

/**
 * 对路径列表做模糊搜索并按得分降序截断。
 *
 * @param query 查询串；不足 2 字符直接返回空数组
 * @param paths 候选路径
 * @param limit 最多返回条数
 * @returns 得分降序（同分按路径字典序）的命中列表
 *
 * @author chiangyang
 */
export function fuzzySearch(query: string, paths: string[], limit = 50): FuzzyMatch[] {
  if (query.length < 2) return [];
  const results: FuzzyMatch[] = [];
  for (const path of paths) {
    const score = fuzzyScore(query, path);
    if (score !== null) results.push({ path, score });
  }
  results.sort((a, b) => b.score - a.score || a.path.localeCompare(b.path));
  return results.slice(0, limit);
}
