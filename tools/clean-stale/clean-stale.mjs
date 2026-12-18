#!/usr/bin/env node
// pnpm clean:stale [--dry-run] [--release]
// node tools/clean-stale/clean-stale.mjs --check   只量体积，超过阈值输出一行。pnpm workflow 调它
//
// 清掉 target/debug 里已经没人用的编译产物，留下日常命令会用到的那些；传 --release 时一并删 target/release。
//
// cargo 从不删旧产物：依赖图一变（加依赖、升版本、改 profile），每个受影响的单元换一个新哈希
// 重新编译，旧哈希的 .rlib、.o、.dSYM、增量缓存全都留着。做法是标记再清扫：
//   1. 跑一遍日常会用到的 cargo 命令（COMMANDS），从 cargo 的调试日志里收集每个单元的
//      fingerprint 目录 .fingerprint/<包>-<哈希>。已是最新的单元也会记，所以第二次起很快。
//      不用 --message-format=json：可执行文件在里面只报不带哈希的出口，找不回是哪个单元。
//   2. deps/、examples/、build/、.fingerprint/ 里带哈希、但哈希不在集合里的，删掉。
//      这四处的哈希与 fingerprint 目录的哈希相同（含已失效的 *.dSYM 目录）。
//   3. 活跃哈希下若仍有 macOS unpacked debuginfo 遗留的多轮 *.rcgu.o，按 <前缀> 分组，每组只留最新一批。
//   4. incremental/ 的目录名用的是 rustc 自己的哈希，对不上。按 crate 名分组，
//      每组只留最近用过的 n 份，n 是这个 crate 在用的单元数；保留目录内再删掉 *-working、旧 s-* 会话与孤立 .lock。
// 任何一条命令失败、或一个 fingerprint 也没认出来（日志格式变了），就什么都不删。默认只动 target/debug，加 --release 才删 target/release。
// 删除不拿 cargo 的锁，所以删之前看一眼本机有没有别的 cargo、rustc 在跑（别的会话、rust-analyzer），有就不删。

import { spawnSync } from "node:child_process";
import { existsSync, readdirSync, realpathSync, rmSync, statSync } from "node:fs";
import { basename, join, resolve } from "node:path";

const ROOT = resolve(import.meta.dirname, "../..");
const TARGET = join(ROOT, "target");
const DEBUG = join(TARGET, "debug");
const RELEASE = join(TARGET, "release");
const DRY = process.argv.includes("--dry-run");
const CLEAN_RELEASE = process.argv.includes("--release");

// 只提醒，不自动清：清理要跑一遍编译，还可能撞上别的会话正在编译（2026-12-03 人定）。
const LIMIT_GB = 6; // 单仓库 target/ 提醒阈值（GB）
const TOTAL_LIMIT_GB = 10; // 全部 git worktree 的 target/ 合计提醒阈值（GB）
const RELEASE_STALE_DAYS = 7; // target/release 未更新提醒天数
const RELEASE_MIN_GB = 0.5; // target/release 触发陈旧提醒的最小体积（GB）
const OTHER_WORKTREE_MIN_GB = 1; // 多 worktree 汇总时点名列出的最小体积（GB）

const gb = (n) => `${(n / 1e9).toFixed(1)} GB`;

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
const RCGU = /^(.+-[0-9a-f]{16})\.[^.]+\.([^.]+)\.rcgu\.o$/;
const SESSION_PREFIX = /^(s-[^-]+-[^.-]+)/;
const hashOf = (name) => name.match(HASH)?.[1];

function duBytes(dir) {
  if (!existsSync(dir)) return 0;
  const du = spawnSync("du", ["-sk", dir], { encoding: "utf8" });
  return Number(du.stdout?.split("\t")[0]) * 1024 || 0;
}

function realPath(p) {
  try {
    return realpathSync(p);
  } catch {
    return resolve(p);
  }
}

function listWorktrees() {
  const r = spawnSync("git", ["worktree", "list", "--porcelain"], {
    cwd: ROOT,
    encoding: "utf8",
  });
  if (r.status !== 0) return [realPath(ROOT)];
  const seen = new Set();
  const dirs = [];
  for (const line of r.stdout.split("\n")) {
    if (!line.startsWith("worktree ")) continue;
    const raw = line.slice("worktree ".length).trim();
    if (!raw || raw.includes("/.orca-preparing/")) continue;
    const dir = realPath(raw);
    if (seen.has(dir)) continue;
    seen.add(dir);
    dirs.push(dir);
  }
  return dirs;
}

function runCheck() {
  const targetBytes = duBytes(TARGET);
  const debugBytes = duBytes(DEBUG);
  const releaseBytes = duBytes(RELEASE);

  if (targetBytes / 1e9 > LIMIT_GB) {
    if (releaseBytes > 0) {
      console.log(
        `target/ ${gb(targetBytes)}（debug ${gb(debugBytes)}，release ${gb(releaseBytes)}），超过 ${LIMIT_GB} GB。没有别的会话在编译时跑 pnpm clean:stale --release`,
      );
    } else {
      console.log(
        `target/ ${gb(targetBytes)}，超过 ${LIMIT_GB} GB。没有别的会话在编译时跑 pnpm clean:stale`,
      );
    }
  } else if (releaseBytes / 1e9 >= RELEASE_MIN_GB) {
    const ageDays = (Date.now() - statSync(RELEASE).mtimeMs) / 86_400_000;
    if (ageDays > RELEASE_STALE_DAYS) {
      console.log(
        `target/release ${gb(releaseBytes)}（超过 ${RELEASE_STALE_DAYS} 天未更新）。不需要本地发行包时可跑 pnpm clean:stale --release`,
      );
    }
  }

  const selfRoot = realPath(ROOT);
  const others = [];
  let otherSum = 0;
  for (const dir of listWorktrees()) {
    if (dir === selfRoot) continue;
    const bytes = duBytes(join(dir, "target"));
    if (bytes <= 0) continue;
    otherSum += bytes;
    others.push({ dir, bytes });
  }
  const total = targetBytes + otherSum;
  const anyOverLimit = others.some((w) => w.bytes / 1e9 >= LIMIT_GB);
  if (total / 1e9 > TOTAL_LIMIT_GB || anyOverLimit) {
    const listed = others
      .filter((w) => w.bytes / 1e9 >= OTHER_WORKTREE_MIN_GB)
      .sort((a, b) => b.bytes - a.bytes)
      .map((w) => `${basename(w.dir)} ${gb(w.bytes)}`)
      .join("、");
    const detail = listed ? `（${listed}）` : "";
    console.log(
      `其余 worktree 另有 target/ ${gb(otherSum)}${detail}，全部 worktree 合计 ${gb(total)}（阈值 ${TOTAL_LIMIT_GB} GB）。可去对应目录跑 pnpm clean:stale 或 cargo clean --workspace --locked`,
    );
  }
  process.exit(0);
}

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

function collectLiveUnits() {
  const live = new Set();
  const liveUnits = new Map(); // 工作区 crate 名 → 在用单元的 fingerprint 路径，用于 incremental/

  // 「fingerprint at: …」是 cargo 的调试日志，不是稳定接口。认不出来时 live 为空，下面会停下。
  const logRe =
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
      const m = line.match(logRe);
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
  return { live, liveUnits };
}

function ensureNoBusyCargo() {
  // 我们自己起的 cargo 已经全部退出，这时还在跑的都是别人的。正在退出（E）和僵尸（Z）不算。
  const busyNames = new Set(["cargo", "rustc", "clippy-driver"]);
  const busy = spawnSync("ps", ["-axo", "pid=,stat=,comm="], { encoding: "utf8" })
    .stdout.split("\n")
    .map((l) => l.trim().match(/^(\d+)\s+(\S+)\s+(.*)$/))
    .filter((m) => m && !/[EZ]/.test(m[2]) && busyNames.has(m[3].split("/").at(-1)));
  if (busy.length > 0) {
    console.error("有别的编译在跑，没有删除任何文件。等它结束再运行：");
    for (const m of busy) console.error(`  ${m[1]}  ${m[3]}`);
    process.exit(1);
  }
}

const mtimeMs = (p) => statSync(p, { throwIfNoEntry: false })?.mtimeMs ?? 0;

function collectDoomedRcgu(live) {
  const doomed = [];
  const rcguGroups = new Map(); // prefix -> Map<gen, { files, newest }>
  for (const e of listDir(join(DEBUG, "deps"))) {
    if (!e.isFile()) continue;
    const m = e.name.match(RCGU);
    if (!m) continue;
    const [, prefix, gen] = m;
    const h = hashOf(prefix);
    if (!h || !live.has(h)) continue;
    const filePath = join(DEBUG, "deps", e.name);
    const mt = mtimeMs(filePath);
    if (!rcguGroups.has(prefix)) rcguGroups.set(prefix, new Map());
    const gens = rcguGroups.get(prefix);
    if (!gens.has(gen)) gens.set(gen, { files: [], newest: 0 });
    const batch = gens.get(gen);
    batch.files.push(filePath);
    if (mt > batch.newest) batch.newest = mt;
  }
  for (const gens of rcguGroups.values()) {
    if (gens.size <= 1) continue;
    const batches = [...gens.values()].sort((a, b) => b.newest - a.newest);
    for (const batch of batches.slice(1)) doomed.push(...batch.files);
  }
  return doomed;
}

function collectDoomedIncremental(liveUnits) {
  const doomed = [];
  // incremental/<crate>-<rustc 哈希>/s-<时间>-…：按最近一次会话的时间排序，每个 crate 留 n 份。
  const groups = new Map();
  for (const e of listDir(join(DEBUG, "incremental"))) {
    if (!e.isDirectory()) continue;
    const dir = join(DEBUG, "incremental", e.name);
    const crate = e.name.replace(/-[^-]+$/, "");
    const newest = Math.max(0, ...listDir(dir).map((s) => mtimeMs(join(dir, s.name))));
    if (!groups.has(crate)) groups.set(crate, []);
    groups.get(crate).push({ dir, newest });
  }
  for (const [crate, dirs] of groups) {
    dirs.sort((a, b) => b.newest - a.newest);
    const keep = liveUnits.get(crate)?.size ?? 0;
    for (const { dir } of dirs.slice(keep)) doomed.push(dir);
    for (const { dir } of dirs.slice(0, keep)) {
      const locks = [];
      const completed = [];
      for (const e of listDir(dir)) {
        if (!SESSION_PREFIX.test(e.name)) continue;
        const full = join(dir, e.name);
        if (e.isDirectory()) {
          if (e.name.endsWith("-working")) {
            doomed.push(full);
          } else {
            const mtimes = [
              mtimeMs(full),
              ...listDir(full).map((f) => mtimeMs(join(full, f.name))),
            ];
            completed.push({ name: e.name, path: full, newest: Math.max(...mtimes) });
          }
        } else if (e.isFile() && e.name.endsWith(".lock")) {
          locks.push({ name: e.name, path: full });
        }
      }
      completed.sort((a, b) => b.newest - a.newest);
      const kept = completed[0];
      for (const old of completed.slice(1)) doomed.push(old.path);
      const keptPrefix = kept?.name.match(SESSION_PREFIX)?.[1];
      for (const lock of locks) {
        if (!keptPrefix || lock.name !== `${keptPrefix}.lock`) doomed.push(lock.path);
      }
    }
  }
  return doomed;
}

if (process.argv.includes("--check")) runCheck();

const { live, liveUnits } = collectLiveUnits();
ensureNoBusyCargo();

const doomed = [];
for (const sub of ["deps", "examples", "build", ".fingerprint"]) {
  for (const e of listDir(join(DEBUG, sub))) {
    const h = hashOf(e.name);
    if (h && !live.has(h)) doomed.push(join(DEBUG, sub, e.name));
  }
}
doomed.push(...collectDoomedRcgu(live));
doomed.push(...collectDoomedIncremental(liveUnits));
if (CLEAN_RELEASE && existsSync(RELEASE)) doomed.push(RELEASE);

const scopeDir = CLEAN_RELEASE ? TARGET : DEBUG;
const scopeLabel = CLEAN_RELEASE ? "target" : "target/debug";
const before = sizeOf(scopeDir);
let freed = 0;
const freedInodes = new Set();
for (const p of doomed) {
  freed += sizeOf(p, freedInodes);
  if (!DRY) rmSync(p, { recursive: true, force: true });
}
const after = DRY ? Math.max(0, before - freed) : sizeOf(scopeDir);
const reportedFreed = DRY ? Math.min(freed, before) : Math.max(0, before - after);

console.log(
  `${DRY ? "将删除" : "已删除"} ${doomed.length} 项，${gb(reportedFreed)}。${scopeLabel}：${gb(before)} → ${gb(after)}。`,
);
