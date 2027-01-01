#!/usr/bin/env node
// NFR-2 性能冒烟：① 1 万文件树 ≤ 2s（Rust ignored 基准）；② 流式批处理延迟 ≤ 300ms（vitest 真实定时器）。
// 冷启动（≤3s）需要桌面会话，打印为 SKIPPED 留待人工验收测量。
import { execFileSync, spawnSync } from "node:child_process";

let failed = false;
const cfg = [
  "--offline",
  "--config",
  'source.crates-io.replace-with="rsproxy-sparse"',
  "--config",
  'source.rsproxy-sparse.registry="sparse+https://rsproxy.cn/index/"',
];

try {
  const r = spawnSync(
    "cargo",
    [...cfg, "test", "--manifest-path", "src-tauri/Cargo.toml", "bench_tree_10k", "--", "--ignored", "--nocapture"],
    { encoding: "utf8", maxBuffer: 10 * 1024 * 1024 },
  );
  const out = `${r.stdout ?? ""}\n${r.stderr ?? ""}`;
  const m = out.match(/TREE_10K_MS=(\d+)/);
  if (r.status !== 0 || !m) {
    console.error("perf: tree bench failed; output tail:", out.slice(-400));
    failed = true;
  } else {
    const ms = Number(m[1]);
    console.log(`tree_10k_ms=${ms} (budget 2000) ${ms <= 2000 ? "PASS" : "FAIL"}`);
    if (ms > 2000) failed = true;
  }
} catch (e) {
  console.error("perf: tree bench failed:", String(e).slice(0, 400));
  failed = true;
}

try {
  execFileSync("npx", ["vitest", "run", "src/lib/stream-latency.test.ts"], { stdio: "inherit" });
  console.log("stream_latency=PASS (budget 300ms)");
} catch {
  failed = true;
}

console.log("cold_start=SKIPPED (needs desktop session; measure at manual acceptance, budget 3000ms)");
process.exit(failed ? 1 : 0);
