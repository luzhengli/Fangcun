#!/usr/bin/env node
// pnpm clean:stale [--dry-run]
// node tools/clean-stale/clean-stale.mjs --check   只量体积，超过 LIMIT_GB 输出一行。pnpm workflow 调它
//
// 清掉 target/debug 里已经没人用的编译产物，留下日常命令会用到的那些。
//
// cargo 从不删旧产物：依赖图一变（加依赖、升版本、改 profile），每个受影响的单元换一个新哈希
// 重新编译，旧哈希的 .rlib、.o、增量缓存全都留着。做法是标记再清扫：
//   1. 跑一遍日常会用到的 cargo 命令（COMMANDS），从 cargo 的调试日志里收集每个单元的
//      fingerprint 目录 .fingerprint/<包>-<哈希>。已是最新的单元也会记，所以第二次起很快。
//      不用 --message-format=json：可执行文件在里面只报不带哈希的出口，找不回是哪个单元。
//   2. deps/、examples/、build/、.fingerprint/ 里带哈希、但哈希不在集合里的，删掉。
//      这四处的哈希与 fingerprint 目录的哈希相同。
//   3. incremental/ 的目录名用的是 rustc 自己的哈希，对不上。按 crate 名分组，
//      每组只留最近用过的 n 份，n 是这个 crate 在用的单元数。删错了只是那个 crate 下次改动时全量重编。
// 任何一条命令失败、或一个 fingerprint 也没认出来（日志格式变了），就什么都不删。只动 target/debug，不碰 release。
// 删除不拿 cargo 的锁，所以删之前看一眼本机有没有别的 cargo、rustc 在跑（别的会话、rust-analyzer），有就不删。

import { spawnSync } from "node:child_process";
import { readdirSync, rmSync, statSync } from "node:fs";
import { join, resolve } from "node:path";

const ROOT = resolve(import.meta.dirname, "../..");
const DEBUG = join(ROOT, "target", "debug");
const DRY = process.argv.includes("--dry-run");

// 只提醒，不自动清：清理要跑一遍编译，还可能撞上别的会话正在编译（2026-12-03 人定）。
const LIMIT_GB = 15;
if (process.argv.includes("--check")) {
  const du = spawnSync("du", ["-sk", DEBUG], { encoding: "utf8" });
  const now = (Number(du.stdout?.split("\t")[0]) * 1024) / 1e9 || 0;
  if (now > LIMIT_GB)
    console.log(
      `target/debug ${now.toFixed(1)} GB，超过 ${LIMIT_GB} GB。没有别的会话在编译时跑 pnpm clean:stale`,
    );
  process.exit(0);
}

// 日常会触发编译的命令。分包构建单独列出：resolver 3 下只编一个包时依赖的 feature 可能不同，产物另算。
const COMMANDS = [
  ["build", "--workspace", "--all-targets"], // pnpm check 的 clippy 之外的部分
  ["test", "--workspace", "--no-run"], // pnpm test、pnpm bindings
  ["clippy", "--workspace", "--all-targets", "--", "-D", "warnings"], // pnpm lint，参数要和它一致
  ["check", "--workspace", "--all-targets"], // 编辑器里 rust-analyzer 保存时的检查
  ["build", "-p", "fangcun-cli"], // pnpm cli
  ["build", "-p", "fangcun-desktop"], // pnpm dev（tauri dev）
  ["build", "-p", "fangcun-core", "--examples"], // ipc_snapshot、hash_crosscheck
  ["test", "-p", "fangcun-core", "--no-run"], // pnpm bindings
];

const HASH = /-([0-9a-f]{16})(?=\.|$)/;
const hashOf = (name) => name.match(HASH)?.[1];

function listDir(dir) {
  try {
    return readdirSync(dir, { withFileTypes: true });
  } catch {
    return [];
  }
}

// 和 du 一样按占用的块算，硬链接只算一次（target/debug 下的可执行文件是 deps/ 里那份的硬链接）。
function sizeOf(path, counted = new Set()) {
  const st = statSync(path, { throwIfNoEntry: false });
  if (!st || counted.has(st.ino)) return 0;
  counted.add(st.ino);
  let total = st.blocks * 512;
  if (!st.isDirectory()) return total;
  for (const e of listDir(path)) total += sizeOf(join(path, e.name), counted);
  return total;
}

const live = new Set();
const liveUnits = new Map(); // 工作区 crate 名 → 在用单元的 fingerprint 路径，用于 incremental/

// 「fingerprint at: …」是 cargo 的调试日志，不是稳定接口。认不出来时 live 为空，下面会停下。
const LOG =
  /package_id=\S+ v\S+(?: \(([^)]*)\))?\s+target="([^"]+)".*fingerprint at: (\S+\/\.fingerprint\/[^/]+-([0-9a-f]{16})\/(\S+))/;

for (const args of COMMANDS) {
  process.stderr.write(`cargo ${args.join(" ")}\n`);
  const r = spawnSync("cargo", args, {
    cwd: ROOT,
    encoding: "utf8",
    maxBuffer: 1 << 30,
    stdio: ["ignore", "ignore", "pipe"],
    env: {
      ...process.env,
      CARGO_LOG: "cargo::core::compiler::fingerprint=debug",
      CARGO_TERM_COLOR: "never",
    },
  });
  if (r.status !== 0) {
    process.stderr.write(
      r.stderr
        .split("\n")
        .filter((l) => !l.includes(" DEBUG "))
        .join("\n"),
    );
    console.error(`cargo ${args.join(" ")} 失败（退出码 ${r.status}），没有删除任何文件。`);
    process.exit(1);
  }
  for (const line of r.stderr.split("\n")) {
    const m = line.match(LOG);
    if (!m) continue;
    const [, pkgPath, target, fp, hash, file] = m;
    live.add(hash);
    // 工作区里的包，编译单元（不算「运行构建脚本」那一步）各有一份增量缓存。
    if (pkgPath?.startsWith(ROOT) && !file.startsWith("run-")) {
      const crate = target.replaceAll("-", "_");
      if (!liveUnits.has(crate)) liveUnits.set(crate, new Set());
      liveUnits.get(crate).add(fp);
    }
  }
}

if (live.size === 0) {
  console.error("没有收集到任何在用的产物，没有删除任何文件。");
  process.exit(1);
}

// 我们自己起的 cargo 已经全部退出，这时还在跑的都是别人的。正在退出（E）和僵尸（Z）不算。
const BUSY = new Set(["cargo", "rustc", "clippy-driver"]);
const busy = spawnSync("ps", ["-axo", "pid=,stat=,comm="], { encoding: "utf8" })
  .stdout.split("\n")
  .map((l) => l.trim().match(/^(\d+)\s+(\S+)\s+(.*)$/))
  .filter((m) => m && !/[EZ]/.test(m[2]) && BUSY.has(m[3].split("/").at(-1)));
if (busy.length > 0) {
  console.error("有别的编译在跑，没有删除任何文件。等它结束再运行：");
  for (const m of busy) console.error(`  ${m[1]}  ${m[3]}`);
  process.exit(1);
}

const doomed = [];
for (const sub of ["deps", "examples", "build", ".fingerprint"]) {
  for (const e of listDir(join(DEBUG, sub))) {
    const h = hashOf(e.name);
    if (h && !live.has(h)) doomed.push(join(DEBUG, sub, e.name));
  }
}

// incremental/<crate>-<rustc 哈希>/s-<时间>-…：按最近一次会话的时间排序，每个 crate 留 n 份。
const groups = new Map();
for (const e of listDir(join(DEBUG, "incremental"))) {
  const dir = join(DEBUG, "incremental", e.name);
  const crate = e.name.replace(/-[^-]+$/, "");
  const newest = Math.max(0, ...listDir(dir).map((s) => statSync(join(dir, s.name)).mtimeMs));
  if (!groups.has(crate)) groups.set(crate, []);
  groups.get(crate).push({ dir, newest });
}
for (const [crate, dirs] of groups) {
  dirs.sort((a, b) => b.newest - a.newest);
  for (const { dir } of dirs.slice(liveUnits.get(crate)?.size ?? 0)) doomed.push(dir);
}

const before = sizeOf(DEBUG);
let freed = 0;
const freedInodes = new Set();
for (const p of doomed) {
  freed += sizeOf(p, freedInodes);
  if (!DRY) rmSync(p, { recursive: true, force: true });
}

const gb = (n) => `${(n / 1e9).toFixed(1)} GB`;
console.log(
  `${DRY ? "将删除" : "已删除"} ${doomed.length} 项，${gb(freed)}。target/debug：${gb(before)} → ${gb(before - freed)}。`,
);
