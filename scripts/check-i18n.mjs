#!/usr/bin/env node
// NFR-7：扫描 JSX 文本节点中的硬编码中文（组件层）；并校验 zh-CN / en-US 键集合一致。
import { readdirSync, readFileSync, statSync, existsSync } from "node:fs";
import { join } from "node:path";

const root = process.cwd();
const srcDir = join(root, "src");
const fixture = process.argv.includes("--fixture");

function walk(dir, out = []) {
  for (const name of readdirSync(dir)) {
    const p = join(dir, name);
    const st = statSync(p);
    if (st.isDirectory()) walk(p, out);
    else if (/\.tsx$/.test(name)) out.push(p);
  }
  return out;
}

function keysOf(file) {
  if (!existsSync(file)) return [];
  const text = readFileSync(file, "utf8");
  const keys = [...text.matchAll(/^\s*"([^"]+)"\s*:/gm)].map((m) => m[1]);
  return keys.sort();
}

let failed = false;

// 1) 键集合一致
const zh = keysOf(join(srcDir, "i18n/zh-CN.ts"));
const en = keysOf(join(srcDir, "i18n/en-US.ts"));
if (JSON.stringify(zh) !== JSON.stringify(en)) {
  console.error(`i18n key mismatch: zh=${zh.length} en=${en.length}`);
  failed = true;
}

// 2) 组件内硬编码中文扫描：JSX 文本节点（>中文< 或标签之间的中文）
const files = existsSync(srcDir) ? walk(srcDir) : [];
for (const f of files) {
  const text = readFileSync(f, "utf8");
  const lines = text.split("\n");
  let inBlockComment = false;
  lines.forEach((line, idx) => {
    let l = line;
    if (inBlockComment) {
      if (l.includes("*/")) inBlockComment = false;
      return;
    }
    if (l.trimStart().startsWith("/*")) {
      if (!l.includes("*/")) inBlockComment = true;
      return;
    }
    const stripped = l.replace(/\/\/.*$/, "");
    // 只看 JSX 文本节点： ">中文..." 或 "...中文<" 或 标签内纯中文文本（非字符串/属性）
    const jsxText = stripped.match(/>([^<>{}]*[\u4e00-\u9fff][^<>{}]*)</);
    const bareText = stripped.match(/^\s*([\u4e00-\u9fff][^<>{}]*)$/);
    if (jsxText || bareText) {
      console.error(`hardcoded CJK in JSX: ${f}:${idx + 1}: ${line.trim()}`);
      failed = true;
    }
  });
}

if (fixture) {
  // --fixture：验证扫描器能抓到植入的中文（模拟夹具）
  const sample = 'return <div>你好世界</div>;';
  if (!/>([^<>{}]*[\u4e00-\u9fff][^<>{}]*)</.test(sample)) {
    console.error("fixture: scanner failed to detect CJK");
    failed = true;
  }
}

if (failed) process.exit(1);
console.log("i18n check passed");
