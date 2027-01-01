#!/usr/bin/env node
/**
 * 版本号同步脚本：一次更新所有版本落点，支持 -Fix-N 热修复版本。
 *
 * 用法：
 *   node scripts/set-version.mjs fix          # 0.0.1 → 0.0.1-Fix-1 → 0.0.1-Fix-2
 *   node scripts/set-version.mjs patch        # 0.0.1 → 0.0.2（0.0.1-Fix-1 → 0.0.2）
 *   node scripts/set-version.mjs minor        # 0.0.1 → 0.1.0
 *   node scripts/set-version.mjs major        # 0.0.1 → 1.0.0
 *   node scripts/set-version.mjs 0.0.2-Fix-1  # 显式指定
 *   node scripts/set-version.mjs fix --dry-run
 *
 * 同步落点（与 release.yml 版本一致性校验对齐）：
 *   package.json、package-lock.json（根与 packages[""]）、
 *   src-tauri/Cargo.toml、src-tauri/Cargo.lock（specpilot 包）、src-tauri/tauri.conf.json
 */
import { readFileSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const REPO = dirname(dirname(fileURLToPath(import.meta.url)));

export function parseVersion(version) {
  const m = /^(\d+)\.(\d+)\.(\d+)(?:-Fix-(\d+))?$/.exec(version);
  if (!m) throw new Error(`无法解析版本号: ${version}（支持 x.y.z 或 x.y.z-Fix-N）`);
  return {
    major: Number(m[1]),
    minor: Number(m[2]),
    patch: Number(m[3]),
    fix: m[4] === undefined ? null : Number(m[4]),
  };
}

export function nextVersion(current, kind) {
  if (kind === "fix") {
    const v = parseVersion(current);
    return `${v.major}.${v.minor}.${v.patch}-Fix-${(v.fix ?? 0) + 1}`;
  }
  if (kind === "patch" || kind === "minor" || kind === "major") {
    const v = parseVersion(current);
    if (kind === "major") return `${v.major + 1}.0.0`;
    if (kind === "minor") return `${v.major}.${v.minor + 1}.0`;
    return `${v.major}.${v.minor}.${v.patch + 1}`;
  }
  parseVersion(kind);
  return kind;
}

function main() {
  const args = process.argv.slice(2).filter((a) => !a.startsWith("--"));
  const dryRun = process.argv.includes("--dry-run");
  const kind = args[0];
  if (!kind) {
    console.error("用法: node scripts/set-version.mjs <fix|patch|minor|major|x.y.z[-Fix-N]> [--dry-run]");
    process.exit(2);
  }

  const pkgPath = join(REPO, "package.json");
  const current = JSON.parse(readFileSync(pkgPath, "utf8")).version;
  const next = nextVersion(current, kind);
  console.log(`[set-version] ${current} → ${next}${dryRun ? " (dry-run)" : ""}`);

  const updates = [];

  // package.json
  const pkg = JSON.parse(readFileSync(pkgPath, "utf8"));
  pkg.version = next;
  updates.push([pkgPath, `${JSON.stringify(pkg, null, 2)}\n`]);

  // package-lock.json：根 version 与 packages[""].version
  const lockPath = join(REPO, "package-lock.json");
  const lock = JSON.parse(readFileSync(lockPath, "utf8"));
  lock.version = next;
  if (lock.packages && lock.packages[""]) lock.packages[""].version = next;
  updates.push([lockPath, `${JSON.stringify(lock, null, 2)}\n`]);

  // src-tauri/Cargo.toml：[package] 段内 version
  const cargoPath = join(REPO, "src-tauri", "Cargo.toml");
  let cargo = readFileSync(cargoPath, "utf8");
  const cargoRe = /(\[package\][\s\S]*?^version = ")([^"]+)(")/m;
  if (!cargoRe.test(cargo)) throw new Error("Cargo.toml 未找到 [package] version");
  cargo = cargo.replace(cargoRe, (_m, a, _v, b) => `${a}${next}${b}`);
  updates.push([cargoPath, cargo]);

  // src-tauri/Cargo.lock：specpilot 包版本
  const cargoLockPath = join(REPO, "src-tauri", "Cargo.lock");
  let cargoLock = readFileSync(cargoLockPath, "utf8");
  const lockRe = /(\[\[package\]\]\nname = "specpilot"\nversion = ")([^"]+)(")/;
  if (!lockRe.test(cargoLock)) throw new Error("Cargo.lock 未找到 specpilot 包");
  cargoLock = cargoLock.replace(lockRe, (_m, a, _v, b) => `${a}${next}${b}`);
  updates.push([cargoLockPath, cargoLock]);

  // src-tauri/tauri.conf.json
  const confPath = join(REPO, "src-tauri", "tauri.conf.json");
  const conf = JSON.parse(readFileSync(confPath, "utf8"));
  conf.version = next;
  updates.push([confPath, `${JSON.stringify(conf, null, 2)}\n`]);

  if (!dryRun) {
    for (const [p, content] of updates) writeFileSync(p, content);
    console.log("[set-version] 已同步 5 个版本文件");
  }
  console.log(
    `下一步：把 CHANGELOG.md 的 [Unreleased] 转正为 [${next}]，提交后打 tag v${next} 并推送（详见 docs/打包发布.md）`,
  );
}

if (process.argv[1] && fileURLToPath(import.meta.url) === join(REPO, "scripts", "set-version.mjs")) {
  main();
}
