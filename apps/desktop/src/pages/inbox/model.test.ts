import { describe, expect, it } from "vitest";
import type { Finding, FindingCategory } from "@/ipc/types";
import { actionLabel, CATEGORIES, type Entry, entryFor, impactOf, matches } from "./model";
import * as data from "./testData";
import { ALPHA, BETA, finding } from "./testData";

const of = (base: Finding, over: Partial<Finding>): Finding => ({ ...base, ...over });
const many = { project: undefined, projects: [ALPHA, BETA] };
const one = { project: ALPHA, projects: [ALPHA] };
const none = { project: undefined, projects: [] };

/** 每一类 × 内核会给它的每一种 target。 */
const CASES: [string, Finding, Entry, string][] = [
  ["密钥 · 可迁移", data.secretMcp, { type: "secret" }, "迁入钥匙串"],
  [
    "密钥 · 参数里的内联凭据",
    data.secretInline,
    { type: "project", tool: undefined, projects: [BETA], alsoGlobal: false },
    "查看配置所在项目 →",
  ],
  [
    "密钥 · 内联凭据在两个项目",
    of(data.secretInline, many),
    { type: "project", tool: undefined, projects: [ALPHA, BETA], alsoGlobal: false },
    "查看配置所在项目 →",
  ],
  [
    "冲突 · 技能",
    data.conflictSkill,
    { type: "modal", modal: "conflict", asset: "tdd", projects: [ALPHA] },
    "解决冲突",
  ],
  [
    "读不出来 · 全局",
    data.unreadable,
    { type: "global", tool: undefined, projects: [] },
    "查看文件位置",
  ],
  [
    "读不出来 · 单个项目",
    of(data.unreadable, { ...one, target: "project" }),
    { type: "project", tool: undefined, projects: [ALPHA], alsoGlobal: false },
    "查看文件位置",
  ],
  [
    "读不出来 · 多个项目",
    of(data.unreadable, many),
    { type: "global", tool: undefined, projects: [ALPHA, BETA] },
    "查看文件位置",
  ],
  [
    "规则有误 · 全局加一个项目",
    data.invalidRuleMixed,
    { type: "global", tool: "antigravity", projects: [ALPHA] },
    "查看规则文件",
  ],
  [
    "规则有误 · 单个项目",
    of(data.invalidRuleMixed, { ...one, target: "project" }),
    { type: "project", tool: "antigravity", projects: [ALPHA], alsoGlobal: false },
    "查看规则文件",
  ],
  [
    "超长截断 · 项目",
    data.truncated,
    { type: "project", tool: "codex", projects: [ALPHA], alsoGlobal: false },
    "查看指令文件",
  ],
  [
    "超长截断 · 全局",
    of(data.truncated, { ...none, target: "global", tool: undefined }),
    { type: "global", tool: undefined, projects: [] },
    "查看指令文件",
  ],
  [
    "本地已改",
    data.drift,
    { type: "modal", modal: "drift", asset: "tdd", projects: [ALPHA] },
    "处理本地改动",
  ],
  ["重复 · 可收录", data.duplicate, { type: "adopt", asset: "pdf" }, "收录到资产库"],
  [
    "重复 · 收录不了",
    of(data.duplicate, { ready: false, target: "library", action: "去资产库查看 →" }),
    { type: "library" },
    "去资产库查看 →",
  ],
  [
    "重复 · 标着收录但 ready 为假",
    of(data.duplicate, { ready: false }),
    { type: "library" },
    "去资产库查看 →",
  ],
  ["重复 · 多个仓库", data.duplicateRepos, { type: "library" }, "去资产库查看 →"],
  [
    "可更新",
    data.update,
    { type: "modal", modal: "upgrade", asset: "review", projects: [ALPHA, BETA] },
    "审阅更新",
  ],
  [
    "不一致",
    data.inconsistent,
    { type: "global", tool: undefined, projects: [] },
    "去全局页查看 →",
  ],
  ["脱节", data.detached, { type: "global", tool: undefined, projects: [] }, "去全局页查看 →"],
  ["全局税", data.globalTax, { type: "global", tool: "codex", projects: [] }, "去全局页清理"],
];

describe("收件箱入口表", () => {
  it.each(CASES)("%s", (_name, input, expected, label) => {
    const entry = entryFor(input);
    expect(entry).toEqual(expected);
    expect(actionLabel(input, entry)).toBe(label);
  });

  it("表里覆盖了全部 11 类", () => {
    const all: Record<FindingCategory, true> = {
      secret: true,
      conflict: true,
      unreadable: true,
      "invalid-rule": true,
      truncated: true,
      drift: true,
      duplicate: true,
      update: true,
      inconsistent: true,
      detached: true,
      "global-tax": true,
    };
    const covered = new Set(CASES.map(([, f]) => f.category));
    expect([...covered].sort()).toEqual(Object.keys(all).sort());
    expect(CATEGORIES.map((c) => c.id).sort()).toEqual(Object.keys(all).sort());
  });

  it("组按影响排序，标签用固定术语", () => {
    expect(CATEGORIES.map((c) => c.label)).toEqual([
      "明文密钥",
      "同名冲突",
      "读不出来",
      "规则配置有误",
      "超长截断",
      "本地已改",
      "重复",
      "可更新",
      "不一致",
      "脱节",
      "全局税",
    ]);
  });

  it("MCP 的同名冲突不进冲突弹窗，给项目页和全局页", () => {
    const entry = entryFor(data.conflictMcp);
    expect(entry).toMatchObject({ type: "project", projects: [ALPHA], alsoGlobal: true });
    expect(actionLabel(data.conflictMcp, entry)).toBe("去项目查看 →");
  });

  it.each([
    ["没有 target", of(data.drift, { target: undefined })],
    ["弹窗缺资产", of(data.drift, { asset: undefined })],
    ["弹窗缺项目", of(data.drift, none)],
    ["项目页缺项目", of(data.secretInline, none)],
  ])("信息不够时不给按钮：%s", (_name, input) => {
    expect(entryFor(input).type).toBe("none");
  });

  it("不从 id 里猜资产和项目", () => {
    const f = finding({
      id: "drift:/Users/dev/code/alpha:tdd",
      category: "drift",
      target: "drift",
    });
    expect(entryFor(f).type).toBe("none");
  });

  it("量化只写内核给的", () => {
    expect(impactOf(data.globalTax)).toBe("每个项目 −0.6k");
    expect(impactOf(data.drift)).toBe("本地已改");
    expect(impactOf(data.detached)).toBeNull();
    expect(impactOf(of(data.detached, { metric: "3", metricNote: "项对不上" }))).toBe("3 项对不上");
  });

  it("搜索匹配标题、位置、类别和项目名", () => {
    expect(matches(data.secretMcp, "stripe_api", [])).toBe(true);
    expect(matches(data.secretMcp, "明文密钥", [])).toBe(true);
    expect(matches(data.update, "beta", ["alpha", "beta"])).toBe(true);
    expect(matches(data.secretMcp, "没有这个", [])).toBe(false);
  });
});
