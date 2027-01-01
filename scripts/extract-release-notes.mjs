/**
 * 从 CHANGELOG.md 提取「当前版本」的更新说明，写入 .release-notes.md。
 *
 * 规则（版本号取自 package.json）：
 * - 存在 `## [x.y.z]` 小节 → 提取该节（到下一个 `## ` 为止）
 * - 缺失但存在 `## [Unreleased]` / `## [未发布]` → 用未发布节并告警（非 strict）
 * - 两者皆无 → 报错退出
 */
import { readFileSync, writeFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import path from "node:path";

const CHANGELOG = "CHANGELOG.md";
const OUTPUT = ".release-notes.md";
const HEADING_RE = /^## \[(.+?)\].*$/;

export function parseSections(markdown) {
  const lines = markdown.split(/\r?\n/);
  const sections = new Map();
  let current = null;
  for (const line of lines) {
    const m = line.match(HEADING_RE);
    if (m) {
      current = m[1];
      sections.set(current, [line]);
    } else if (current) {
      sections.get(current).push(line);
    }
  }
  return new Map([...sections].map(([k, v]) => [k, v.join("\n").trimEnd()]));
}

function main() {
  const version = JSON.parse(readFileSync("package.json", "utf8")).version;
  const sections = parseSections(readFileSync(CHANGELOG, "utf8"));
  const strict = process.argv.includes("--strict");
  const unreleased = sections.get("Unreleased") ?? sections.get("未发布");

  if (sections.has(version)) {
    writeFileSync(OUTPUT, `${sections.get(version)}\n`);
    console.log(`release notes ← CHANGELOG [${version}]`);
  } else if (unreleased && !strict) {
    writeFileSync(OUTPUT, `${unreleased}\n`);
    console.warn(
      `警告：CHANGELOG 缺少 [${version}] 小节，release notes 回退用 [Unreleased]（发版前须转正，见 docs/打包发布.md）`,
    );
  } else {
    console.error(
      strict
        ? `CHANGELOG.md 缺少 [${version}] 小节：发版前请把 [Unreleased] 转正为 [${version}]`
        : `CHANGELOG.md 既无 [${version}] 也无 [Unreleased] 小节，无法生成 release notes`,
    );
    process.exit(1);
  }
}

if (process.argv[1] && fileURLToPath(import.meta.url) === path.resolve(process.argv[1])) {
  main();
}
