#!/usr/bin/env node
// NFR-2 性能冒烟：① 1 万文件树 ≤ 2s（Rust ignored 基准）；② 流式批处理延迟 ≤ 300ms（vitest 真实定时器）；
// ③ 冷启动到首帧可交互 ≤ 3s（macOS 桌面会话，spawn release 二进制 + report_ready 打点；其他平台 SKIPPED）。
import { execFileSync, spawn, spawnSync } from "node:child_process";
import { existsSync, mkdtempSync, readFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";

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

async function measureColdStart() {
  if (process.platform !== "darwin") {
    return { skipped: "needs desktop session (macOS only)" };
  }
  const candidates = [
    "src-tauri/target/release/bundle/macos/SpecPilot.app/Contents/MacOS/specpilot",
    "src-tauri/target/release/specpilot",
  ];
  const bin = candidates.find((p) => existsSync(resolve(p)));
  if (!bin) {
    return { skipped: "release binary not found (run npm run dist:tauri:dir first)" };
  }
  const tmp = mkdtempSync(join(tmpdir(), "specpilot-cold-"));
  const dataDir = join(tmp, "data");
  const marker = join(tmp, "ready.json");
  const started = Date.now();
  const child = spawn(resolve(bin), [], {
    env: {
      ...process.env,
      SPECPILOT_DATA_DIR: dataDir,
      SPECPILOT_STARTUP_FILE: marker,
    },
    stdio: "ignore",
  });
  let exited = false;
  child.on("exit", () => {
    exited = true;
  });
  let readyMs = null;
  const deadline = Date.now() + 8000;
  while (Date.now() < deadline) {
    if (existsSync(marker)) {
      try {
        const parsed = JSON.parse(readFileSync(marker, "utf8"));
        if (typeof parsed.readyMs === "number") {
          readyMs = parsed.readyMs;
          break;
        }
      } catch {
        /* 文件写入中，继续轮询 */
      }
    }
    if (exited) break;
    await new Promise((r) => setTimeout(r, 40));
  }
  const wallMs = Date.now() - started;
  try {
    child.kill("SIGTERM");
  } catch {
    /* 已退出 */
  }
  await new Promise((r) => setTimeout(r, 250));
  try {
    child.kill("SIGKILL");
  } catch {
    /* 已退出 */
  }
  try {
    rmSync(tmp, { recursive: true, force: true });
  } catch {
    /* 清理失败不影响结果 */
  }
  return { readyMs, wallMs, bin };
}

const cold = await measureColdStart();
if (cold.skipped) {
  console.log(`cold_start=SKIPPED (${cold.skipped}; budget 3000ms)`);
} else if (cold.readyMs === null) {
  console.log(`cold_start=FAIL (no ready marker; wall=${cold.wallMs}ms; budget 3000ms)`);
  failed = true;
} else {
  const ok = cold.readyMs <= 3000;
  console.log(
    `cold_start_ms=${cold.readyMs} (wall=${cold.wallMs}ms, budget 3000) ${ok ? "PASS" : "FAIL"} [${cold.bin}]`,
  );
  if (!ok) failed = true;
}
process.exit(failed ? 1 : 0);
