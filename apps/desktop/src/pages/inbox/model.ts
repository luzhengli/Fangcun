/**
 * 收件箱的判断部分：分组顺序、固定术语、每条发现的入口。
 * 只看内核给的结构化字段（target / asset / kind / project / projects / tool / ready），
 * 不从 id、标题、路径里猜。
 */
import type { SemanticTone } from "@/components/ui/Badge";
import type { Finding, FindingCategory, ToolId } from "@/ipc/types";

/** 数组顺序就是组的顺序：按影响从大到小。 */
export const CATEGORIES: readonly { id: FindingCategory; label: string; tone: SemanticTone }[] = [
  { id: "secret", label: "明文密钥", tone: "danger" },
  { id: "conflict", label: "同名冲突", tone: "warn" },
  { id: "unreadable", label: "读不出来", tone: "unk" },
  { id: "invalid-rule", label: "规则配置有误", tone: "warn" },
  { id: "truncated", label: "超长截断", tone: "danger" },
  { id: "drift", label: "本地已改", tone: "warn" },
  { id: "duplicate", label: "重复", tone: "warn" },
  { id: "update", label: "可更新", tone: "info" },
  { id: "inconsistent", label: "不一致", tone: "info" },
  { id: "detached", label: "脱节", tone: "warn" },
  { id: "global-tax", label: "全局税", tone: "warn" },
];

const RANK = new Map(CATEGORIES.map((c, i) => [c.id, i]));

export function categoryRank(category: FindingCategory): number {
  return RANK.get(category) ?? CATEGORIES.length;
}

export function categoryMeta(category: FindingCategory) {
  return CATEGORIES[categoryRank(category)] ?? { id: category, label: category, tone: "unk" };
}

/** 受影响的项目。 */
export function projectIdsOf(f: Finding): string[] {
  if (f.projects && f.projects.length > 0) return f.projects;
  return f.project ? [f.project] : [];
}

export type ProjectModal = "drift" | "upgrade" | "conflict";

export type Entry =
  /** 收录到资产库（`plan_finding`）。 */
  | { type: "adopt"; asset: string }
  /** 明文密钥迁移弹窗。 */
  | { type: "secret" }
  /** 一个项目一份计划的弹窗；多个项目时先选。 */
  | { type: "modal"; modal: ProjectModal; asset: string; projects: string[] }
  | { type: "library" }
  /** 没有页面能看到它（读不出来的文件）：就地展开位置和原因。 */
  | { type: "expand" }
  /** 全局页。`projects` 非空时这条也涉及项目，让用户选去哪。 */
  | { type: "global"; tool?: ToolId; projects: string[] }
  | { type: "project"; tool?: ToolId; projects: string[]; alsoGlobal: boolean; note?: string }
  | { type: "none"; reason: string };

export function entryFor(f: Finding): Entry {
  const projects = projectIdsOf(f);
  // 读不出来的文件在项目页和全局页都不出现，跳过去看不到。
  if (f.category === "unreadable") return { type: "expand" };
  switch (f.target) {
    case "adopt":
      return f.ready && f.asset ? { type: "adopt", asset: f.asset } : { type: "library" };
    case "library":
      return { type: "library" };
    case "secret-migrate":
      return { type: "secret" };
    case "drift":
    case "upgrade":
    case "conflict":
      if (f.target === "conflict" && f.kind === "mcp") {
        return {
          type: "project",
          tool: f.tool,
          projects,
          alsoGlobal: true,
          note: "同名冲突弹窗只处理技能。MCP 服务到项目页或全局页处理。",
        };
      }
      return f.asset && projects.length > 0
        ? { type: "modal", modal: f.target, asset: f.asset, projects }
        : { type: "none", reason: "这条没有给出是哪项资产或哪个项目，打不开处理弹窗。" };
    case "global":
      return { type: "global", tool: f.tool, projects };
    case "project":
      return projects.length > 0
        ? { type: "project", tool: f.tool, projects, alsoGlobal: false }
        : { type: "none", reason: "这条没有给出是哪个项目。" };
    default:
      return { type: "none", reason: "这条没有给出处理入口。" };
  }
}

export function writes(entry: Entry): boolean {
  return entry.type === "adopt" || entry.type === "secret" || entry.type === "modal";
}

/** 行上按钮的字：内核给的优先；入口和内核按钮对不上时用实际要去的地方。 */
export function actionLabel(f: Finding, entry: Entry): string {
  if (entry.type === "library" && f.target === "adopt") return "去技能库查看 →";
  if (entry.type === "project" && f.target === "conflict") return "去项目查看 →";
  if (f.action) return f.action;
  switch (entry.type) {
    case "adopt":
      return "收录到资产库";
    case "secret":
      return "迁入钥匙串";
    case "modal":
      return { drift: "处理本地改动", upgrade: "审阅更新", conflict: "解决冲突" }[entry.modal];
    case "library":
      return "去技能库查看 →";
    case "global":
      return "去全局页查看 →";
    default:
      return "去项目查看 →";
  }
}

/** 量化：内核给了才有。 */
export function impactOf(f: Finding): string | null {
  if (f.impact) return f.impact;
  if (!f.metric) return null;
  return f.metricNote ? `${f.metric} ${f.metricNote}` : f.metric;
}

export function matches(f: Finding, query: string, projectNames: readonly string[]): boolean {
  const q = query.trim().toLowerCase();
  if (!q) return true;
  return [
    f.title,
    f.intro,
    f.brief,
    categoryMeta(f.category).label,
    ...projectNames,
    ...f.locations.flatMap((l) => [l.path, l.detail, l.note]),
  ]
    .join("\n")
    .toLowerCase()
    .includes(q);
}
