/**
 * 一项资产能不能加进项目清单，以及输入框里的字该拿去做什么。
 * 「技能库」页签和「添加资产」弹窗共用一套判断。
 */
import type { AssetKind, LibraryRow } from "@/ipc/types";
import { looksLikePlaintextSecret } from "@/lib/format";

/**
 * `plan_add` 只收名称，同名时内核取 Skill。资产库里有同名 Skill 时，
 * 那个 MCP 按名称加不进去，选它会装上另一项。
 */
export const SHADOWED_BY_SKILL = "资产库里有同名的 Skill，按名称添加会装上那个 Skill。";

export function isShadowedMcp(
  item: { kind: AssetKind; name: string },
  skillNames: ReadonlySet<string>,
): boolean {
  return item.kind === "mcp" && skillNames.has(item.name);
}

/** 资产库里（已收录）的 Skill 名称。 */
export function librarySkillNames(rows: readonly LibraryRow[]): Set<string> {
  return new Set(
    rows.filter((r) => r.kind === "skill" && r.group !== "unknown").map((r) => r.name),
  );
}

/** 加不进项目的原因；能加时为空。 */
export function addBlockReason(row: LibraryRow, skillNames: ReadonlySet<string>): string | null {
  if (row.canBindSource) return "来源未知：在「技能库」绑定来源后才能加入项目。";
  if (row.adoptBlocked) return row.adoptBlocked;
  if (row.kind === "instruction") return "指令文件不能从这里加入项目。";
  if (row.group === "unknown") {
    return row.kind === "mcp"
      ? "还没收录：在「技能库」收录后才能加入项目。"
      : "还没收录：在「技能库」收录并绑定来源后才能加入项目。";
  }
  return isShadowedMcp(row, skillNames) ? SHADOWED_BY_SKILL : null;
}

export type SourceInput =
  | { type: "empty" }
  /** 像密钥，不发出去。 */
  | { type: "secret" }
  /** 本机路径，不联网。 */
  | { type: "path" }
  /** `来源@名称`，可以直接出计划。 */
  | { type: "ref"; ref: string; name: string }
  /** 只写了来源没写名称。 */
  | { type: "incomplete" }
  | { type: "keyword"; query: string };

/** 和内核 `library::market::looks_like_path` 同一条规则。 */
function looksLikePath(value: string): boolean {
  return /^[/~.\\]/.test(value) || /^file:/i.test(value);
}

export function classifySource(input: string): SourceInput {
  const value = input.trim();
  if (!value) return { type: "empty" };
  if (looksLikePlaintextSecret(value)) return { type: "secret" };
  if (looksLikePath(value)) return { type: "path" };
  // 内核按最后一个 `@` 分来源和名称。
  const at = value.lastIndexOf("@");
  if (at > 0 && at < value.length - 1)
    return { type: "ref", ref: value, name: value.slice(at + 1) };
  if (/^(github|local):/i.test(value)) return { type: "incomplete" };
  return { type: "keyword", query: value };
}
