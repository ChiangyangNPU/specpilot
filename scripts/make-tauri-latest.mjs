/**
 * 生成 Tauri 更新器元数据 latest.json（发版用）。
 *
 * 输入：带签名构建（dist:tauri:*:signed）产出的安装包与其 .sig 文件。
 * 输出：latest.json——平台条目（windows-x86_64 / darwin-aarch64），
 *       signature 字段为 .sig 文件文本内容（minisign 签名），
 *       url 指向 Gitee Release 附件绝对地址。
 *
 * 用法：
 *   node scripts/make-tauri-latest.mjs \
 *     --win-setup  src-tauri/target/release/bundle/nsis/SpecPilot_x.y.z_x64-setup.exe \
 *     --win-sig    同名.exe.sig \
 *     --mac-sig    src-tauri/target/release/bundle/macos/SpecPilot.app.tar.gz.sig \
 *     --mac-url-name SpecPilot.app.tar.gz \
 *     --tag v0.0.1 --notes "更新说明" --out releases/latest.json
 */
import { existsSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const REPO = dirname(dirname(fileURLToPath(import.meta.url)));

function parseArgs(argv) {
  const out = { _: [] };
  for (let i = 0; i < argv.length; i++) {
    if (argv[i].startsWith("--")) out[argv[i].slice(2)] = argv[i + 1] ?? "";
    else out._.push(argv[i]);
  }
  return out;
}

export function platformEntry({ url, signature }) {
  return { signature, url };
}

function versionOf(tag) {
  if (tag) return tag.replace(/^v/, "");
  return JSON.parse(readFileSync(join(REPO, "package.json"), "utf8")).version;
}

function readText(p) {
  const text = readFileSync(p, "utf8").trim();
  if (!text) throw new Error(`签名文件为空: ${p}`);
  return text;
}

function basenameOf(p) {
  return p.replaceAll("\\", "/").split("/").pop();
}

export function buildLatest(args) {
  const version = versionOf(args.tag);
  const giteeUrl = (name) =>
    `https://gitee.com/ChiangyangNPU/specpilot/releases/download/${
      args.tag ?? `v${version}`
    }/${name}`;

  const platforms = {};
  if (args["win-setup"]) {
    const sigPath = args["win-sig"] ?? `${args["win-setup"]}.sig`;
    if (!existsSync(sigPath)) throw new Error(`缺少签名文件: ${sigPath}`);
    platforms["windows-x86_64"] = platformEntry({
      url: giteeUrl(basenameOf(args["win-setup"])),
      signature: readText(sigPath),
    });
  }
  if (args["mac-sig"]) {
    const name = args["mac-url-name"] ?? "SpecPilot.app.tar.gz";
    platforms["darwin-aarch64"] = platformEntry({
      url: giteeUrl(name),
      signature: readText(args["mac-sig"]),
    });
  }
  if (Object.keys(platforms).length === 0) {
    throw new Error("没有可写入的平台条目：至少提供 --win-setup 或 --mac-sig");
  }
  return {
    version,
    notes: args.notes ?? "",
    pub_date: new Date().toISOString(),
    platforms,
  };
}

function main() {
  const args = parseArgs(process.argv.slice(2));
  const outPath = resolve(args.out ?? join(REPO, "releases", "latest.json"));
  let latest;
  try {
    latest = buildLatest(args);
  } catch (e) {
    console.error(`::error::${e.message}`);
    process.exit(1);
  }
  mkdirSync(dirname(outPath), { recursive: true });
  writeFileSync(outPath, `${JSON.stringify(latest, null, 2)}\n`);
  console.log(`[make-tauri-latest] ${outPath}`);
  console.log(JSON.stringify(latest, null, 2));
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  main();
}
