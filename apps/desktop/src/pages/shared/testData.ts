/** 测试数据。形状与内核的 DTO 一致（`ipc/bindings`），只给本目录和添加资产弹窗的测试用。 */
import type {
  AssetHit,
  ChangePlan,
  GlobalOverview,
  GlobalRow,
  LibraryOverview,
  LibraryRow,
  ProjectSummary,
  SettingsForm,
} from "@/ipc/types";

export const DEMO = "/work/demo";
export const OTHER = "/work/other";

export function project(id: string, name: string, extra: Partial<ProjectSummary> = {}) {
  return {
    id,
    name,
    path: id,
    state: null,
    lastSeen: null,
    sessions: 0,
    tools: ["claude-code"],
    registered: true,
    missing: false,
    pending: 0,
    ...extra,
  } satisfies ProjectSummary;
}

export const SETTINGS: SettingsForm = {
  readOnly: false,
  snapshotDays: 30,
  snapshotKeep: 10,
  notifyDrift: false,
};

export function libraryRow(name: string, extra: Partial<LibraryRow> = {}): LibraryRow {
  const kind = extra.kind ?? "skill";
  return {
    id: `${kind}:${name}:github:acme/skills`,
    name,
    kind,
    source: "github:acme/skills",
    group: "github",
    status: "synced",
    drift: 0,
    usedBy: 1,
    versions: [],
    resident: 300,
    hasScripts: false,
    store: "~/.fangcun/library/objects/aaa",
    summary: "",
    recent: [],
    adoptable: false,
    canBindSource: false,
    ...extra,
  };
}

export function libraryOverview(rows: LibraryRow[]): LibraryOverview {
  return {
    projectTotal: 1,
    kinds: { skill: rows.length, mcp: 0, instruction: 0 },
    sources: [],
    multiVersion: 0,
    drift: 0,
    updatable: 0,
    unknown: 0,
    rows,
    projects: ["demo"],
  };
}

export function globalRow(name: string, extra: Partial<GlobalRow> = {}): GlobalRow {
  const kind = extra.kind ?? "skill";
  return {
    id: `${kind}:${name}`,
    name,
    kind,
    count: 1,
    members: [name],
    location: `~/.claude/skills/${name}`,
    source: "github:acme/skills",
    version: "aaaaaaa",
    resident: 300,
    usedBy: 0,
    status: "never-used",
    overridden: 0,
    conflicts: 0,
    hasScripts: false,
    command: null,
    usage: [],
    distribution: [],
    summary: "名称与描述常驻每个项目的上下文，近 30 天没有项目触发过。",
    advice: "",
    actions: [],
    inLibrary: false,
    recent: [],
    ...extra,
  };
}

export function globalOverview(tool: string, rows: GlobalRow[]): GlobalOverview {
  return {
    tool,
    budget: { limit: 20000, instructions: 0, skills: 0, mcp: 0, mcpUnestimated: 0 },
    projectTotal: 1,
    hasUsage: true,
    kinds: { skill: rows.length, mcp: 0, instruction: 0 },
    rarelyUsed: 0,
    neverUsed: 0,
    rows,
    otherTools: [],
  };
}

export function plan(id: number, title: string, extra: Partial<ChangePlan> = {}): ChangePlan {
  return {
    id,
    title,
    changes: [{ op: "modify", path: `fangcun.toml#${id}`, detail: title }],
    notes: [],
    blocked: false,
    writesKeychain: false,
    irrevocable: false,
    ...extra,
  };
}

export function marketHit(name: string, repo = "acme/skills"): AssetHit {
  return {
    name,
    kind: "skill",
    source: `github:${repo}`,
    origin: "market",
    add: `${repo}@${name}`,
    installs: 1200,
  };
}
