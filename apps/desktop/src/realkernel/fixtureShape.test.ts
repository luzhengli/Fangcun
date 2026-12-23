/**
 * 示例数据的形状守卫：对照真实内核的返回（`data/*.snapshot`），不许示例数据给出内核给不出的
 * 组合。示例数据比内核更完整时，界面测试全绿也看不出问题。
 */
import { beforeEach, describe, expect, it } from "vitest";
import { fixtureStore, resetFixtures } from "@/ipc/fixtures/store";
import type { AssetHit, ChangePlanExt, FindingExt, ToolId } from "@/ipc/types";
import { kernelFrom } from "./kit";

const daily = kernelFrom("daily");
const others = (["empty", "broken-settings", "missing-project"] as const).map(kernelFrom);
const FULL_TOOLS: ToolId[] = ["claude-code", "codex", "antigravity"];

beforeEach(() => resetFixtures("daily"));

const keysOf = (rows: readonly object[]) => new Set(rows.flatMap((row) => Object.keys(row)));
const extra = (fixture: readonly object[], real: readonly object[]) => {
  const known = keysOf(real);
  return [...keysOf(fixture)].filter((key) => !known.has(key)).sort();
};

const realProjects = () => daily.result("projects").map((p) => p.id);
const realItems = () =>
  realProjects().flatMap((projectRoot) =>
    FULL_TOOLS.flatMap((tool) => daily.result("effective_context", { projectRoot, tool }).items),
  );
const fixtureItems = () =>
  fixtureStore
    .projects()
    .flatMap((p) => FULL_TOOLS.flatMap((tool) => fixtureStore.effectiveContext(p.id, tool).items));
const allFilter = { filter: { kind: null, project: null } };

describe("示例数据不比内核多字段", () => {
  /*
   * 下面列出的是界面在读、示例数据在给、内核从来不给的字段：接上真实内核后它们永远是空的。
   * 只许变少。去掉一个要同时改读它的页面。
   */
  it("生效项", () => {
    expect(extra(fixtureItems(), realItems())).toEqual(["conflictGlobalVersion", "sharedDir"]);
  });

  it("生效上下文", () => {
    const real = realProjects().flatMap((projectRoot) =>
      FULL_TOOLS.map((tool) => daily.result("effective_context", { projectRoot, tool })),
    );
    const fixture = fixtureStore
      .projects()
      .flatMap((p) => FULL_TOOLS.map((tool) => fixtureStore.effectiveContext(p.id, tool)));
    expect(extra(fixture, real)).toEqual(["codexTrusted"]);
  });

  it("全局页的行", () => {
    const real = FULL_TOOLS.flatMap((tool) => daily.result("global_overview", { tool }).rows);
    const fixture = FULL_TOOLS.flatMap((tool) => fixtureStore.globalOverview(tool).rows);
    expect(extra(fixture, real)).toEqual([
      "builtin",
      "cannotRemoveReason",
      "externalWarning",
      "sharedDir",
      "sharedTools",
    ]);
  });

  it("项目、技能库、活动记录、发现", () => {
    expect(extra(fixtureStore.projects(), daily.result("projects"))).toEqual([]);
    expect(
      extra(fixtureStore.libraryOverview().rows, daily.result("library_overview").rows),
    ).toEqual([]);
    // `revertHint` 内核有这个字段，只是这组数据里没有不能撤销的记录。
    expect(
      extra(fixtureStore.activity(allFilter.filter), daily.result("activity", allFilter)),
    ).toEqual(["revertHint", "writesKeychain"]);
    expect(extra(fixtureStore.checkup().findings, daily.result("checkup").findings)).toEqual([
      "projectRoot",
    ]);
  });
});

describe("示例数据的取值组合内核给得出", () => {
  it("工具清单和内核一致", () => {
    const shape = (tools: readonly { id: string; name: string; support: string }[]) =>
      tools.map((t) => `${t.id} ${t.name} ${t.support}`).sort();
    expect(shape(fixtureStore.tools())).toEqual(shape(daily.result("tools")));
  });

  it("来源未知的 skill 加不进清单", () => {
    const check = (hits: AssetHit[]) => {
      for (const hit of hits) {
        expect(hit.kind).not.toBe("instruction");
        if (hit.kind === "skill") expect(hit.add === null, hit.name).toBe(hit.source === null);
        else expect(hit.add, hit.name).not.toBeNull();
      }
    };
    check(daily.result("search_assets", { query: "", market: false }));
    check(fixtureStore.searchAssets("", false));
    expect(fixtureStore.searchAssets("", false).some((h) => h.add === null)).toBe(true);
  });

  it("发现的 target、ready、命令、项目归属", () => {
    const real = daily.result("checkup").findings;
    const fixture: FindingExt[] = fixtureStore.checkup().findings;
    const shape = (f: FindingExt) =>
      `${f.category} → ${f.target} · ready=${f.ready} · ${f.command ? "有命令" : "无命令"}`;
    // 内核数据里没有这一类（要一份坏的 Antigravity 规则）。
    const unseen = new Set(["invalid-rule"]);
    const allowed = new Set(real.map(shape));
    for (const finding of fixture.filter((f) => !unseen.has(f.category))) {
      expect(allowed, finding.id).toContain(shape(finding));
    }
    for (const findings of [real, fixture]) {
      const updates = findings.filter((f) => f.category === "update").map((f) => f.asset);
      expect(new Set(updates).size).toBe(updates.length);
      expect(findings.filter((f) => f.category === "secret" && f.ready).map((f) => f.id)).toEqual([
        "secret:mcp",
      ]);
      for (const f of findings) {
        if (f.project) expect(f.projects, f.id).toEqual([f.project]);
      }
    }
  });

  it("升级时别的项目：说明和跳过原因是内核的写法", () => {
    const items = fixtureItems().flatMap((i) => (i.update ? i.update.others : []));
    expect(items.length).toBeGreaterThan(0);
    for (const other of items) {
      expect(other.note).toMatch(/^(跟随 \S+|固定版本) · (本机软链|拷入仓库)$/);
      expect([
        undefined,
        "local-changes",
        "dev-mode",
        "no-update",
        "bundle",
        "unavailable",
      ]).toContain(other.blocked);
    }
    expect(items.some((o) => o.blocked)).toBe(true);
  });

  it("移出全局的计划里共享目录提醒只有一条，写法和内核一样", () => {
    const rows = fixtureStore.globalOverview("codex").rows.filter((r) => r.kind === "skill");
    const names = rows.map((r) => r.name);
    const plans: ChangePlanExt[] = [
      fixtureStore.planAdoptAndRemoveGlobal(
        { type: "all-full-tools" },
        names.map((name) => ({ kind: "skill", name })),
      ),
      ...names.map((name) => fixtureStore.planDemoteGlobal([name], [])),
    ];
    let warned = 0;
    for (const plan of plans) {
      const shared = plan.notes.filter((n) => n.text.includes("共享"));
      expect(shared.length).toBeLessThanOrEqual(1);
      for (const note of shared) {
        warned += 1;
        expect(note.text).toMatch(/^共享目录警告：.+ 同时被 .+ 直接读取。移出后，/);
      }
    }
    expect(warned).toBeGreaterThan(0);
  });

  it("其他场景也能读出来", () => {
    for (const kernel of others) expect(kernel.result("tools").length).toBeGreaterThan(0);
  });
});
