import { describe, expect, it } from "vitest";
import type { EffectiveItemExt, Finding, ToolId } from "@/ipc/types";
import { isItemPendingIssue, mergeConflictItems } from "./itemModel";
import { makeItem } from "./testKit";

const finding = (patch: Partial<Finding> & Pick<Finding, "category">) =>
  ({ id: "f", status: "pending", projects: [], locations: [], ...patch }) as unknown as Finding;

/** 合并同名两份之后，「待处理」里有没有这个名字的行。 */
const flagged = (items: EffectiveItemExt[], f: Finding, tool: ToolId = "claude-code") =>
  mergeConflictItems(items, tool).filter((i) => isItemPendingIssue(i, [f]));

describe("「待处理」按行本身的状态核对", () => {
  const conflict = finding({ category: "conflict", asset: "tdd", kind: "skill" });
  const pair = (project: "overridden" | null, global: "overridden" | null) => [
    makeItem({ name: "tdd", state: project }),
    makeItem({ name: "tdd", scope: "global", state: global }),
  ];

  it("全局那一份生效、或两份都加载，算同名冲突", () => {
    expect(flagged(pair("overridden", null), conflict)).toHaveLength(1);
    expect(flagged(pair(null, null), conflict, "codex")).toHaveLength(1);
  });

  it("项目那一份生效（Antigravity）不算冲突", () => {
    expect(flagged(pair(null, "overridden"), conflict, "antigravity")).toHaveLength(0);
  });

  it("超长截断只算被截断的那一份，同名没截断的、全局的不算", () => {
    const f = finding({ category: "truncated", asset: "AGENTS.md", kind: "instruction" });
    const file = (id: string, truncated: boolean, scope: "project" | "global" = "project") =>
      makeItem({ name: "AGENTS.md", kind: "instruction", id, truncated, scope });
    const rows = flagged([file("root", true), file("sub", false), file("home", true, "global")], f);
    expect(rows.map((r) => r.id)).toEqual(["root"]);
  });

  it("本地已改、可更新只算带着那个状态的行", () => {
    const drift = finding({ category: "drift", asset: "tdd", kind: "skill" });
    const update = finding({ category: "update", asset: "tdd", kind: "skill" });
    const clean = makeItem({ name: "tdd" });
    expect(flagged([clean], drift)).toHaveLength(0);
    expect(flagged([clean], update)).toHaveLength(0);
    expect(flagged([{ ...clean, drift: { summary: "改了" } as never }], drift)).toHaveLength(1);
    expect(flagged([{ ...clean, update: { to: "b7e9f0" } as never }], update)).toHaveLength(1);
  });
});
