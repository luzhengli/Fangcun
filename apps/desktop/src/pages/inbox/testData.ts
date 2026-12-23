/** 测试用的发现，形状照 `scanner/checkup.rs` 和 `kernel/pending.rs` 给出的。 */
import type { Finding, ProjectSummaryExt } from "@/ipc/types";

export const ALPHA = "/Users/dev/code/alpha";
export const BETA = "/Users/dev/code/beta";

export function finding(over: Partial<Finding> & Pick<Finding, "id" | "category">): Finding {
  return {
    title: over.id,
    status: "pending",
    intro: `${over.id} 的说明`,
    locations: [],
    action: "",
    foot: "",
    ready: false,
    record: null,
    metric: null,
    metricNote: null,
    impact: null,
    brief: "",
    projects: [],
    ...over,
  };
}

export function project(id: string): ProjectSummaryExt {
  const name = id.split("/").pop() ?? id;
  return {
    id,
    name,
    path: `~/code/${name}`,
    state: null,
    lastSeen: null,
    sessions: 0,
    tools: [],
    registered: true,
    missing: false,
    pending: 0,
  };
}

const at = (path: string, detail: string, note: string) => ({ path, detail, note, tone: null });

export const secretMcp = finding({
  id: "secret:mcp",
  category: "secret",
  target: "secret-migrate",
  title: "1 处已提交的 MCP 配置里有明文密钥",
  action: "迁入钥匙串",
  ready: true,
  kind: "mcp",
  impact: "1 处",
  project: ALPHA,
  projects: [ALPHA],
  locations: [at("alpha/.mcp.json", "stripe.env.STRIPE_API_KEY", "明文 · 已提交")],
});

export const secretInline = finding({
  id: "secret-inline:mcp",
  category: "secret",
  target: "project",
  title: "1 处 MCP 启动参数或地址里有明文凭据",
  action: "查看配置所在项目 →",
  foot: "不能一键迁移：手动改成环境变量引用。",
  kind: "mcp",
  project: BETA,
  projects: [BETA],
  locations: [at("beta/.mcp.json", "linear.args.1", "明文 · 未提交")],
});

export const conflictSkill = finding({
  id: "conflict:abc1234:tdd",
  category: "conflict",
  target: "conflict",
  title: "tdd 同名冲突：全局与 alpha",
  action: "解决冲突",
  asset: "tdd",
  kind: "skill",
  project: ALPHA,
  projects: [ALPHA],
  tool: "codex",
});

export const conflictMcp = finding({
  ...conflictSkill,
  id: "conflict:abc1234:linear",
  asset: "linear",
  kind: "mcp",
  title: "linear 同名冲突：全局与 alpha",
});

export const unreadable = finding({
  id: "unreadable:files",
  category: "unreadable",
  target: "global",
  title: "1 个文件读不出来",
  action: "查看文件位置",
  locations: [at("~/.claude/settings.json", "无法解析", "读不出来")],
});

export const invalidRuleMixed = finding({
  id: "invalid-rule:antigravity",
  category: "invalid-rule",
  target: "global",
  title: "2 份规则文件配置有误，不会被加载",
  action: "查看规则文件",
  tool: "antigravity",
  kind: "instruction",
  projects: [ALPHA],
});

export const truncated = finding({
  id: "trunc:abc1234:AGENTS.md",
  category: "truncated",
  target: "project",
  title: "AGENTS.md 超过指令大小上限",
  action: "查看指令文件",
  asset: "AGENTS.md",
  kind: "instruction",
  tool: "codex",
  project: ALPHA,
  projects: [ALPHA],
});

export const drift = finding({
  id: "drift:abc1234:tdd",
  category: "drift",
  target: "drift",
  title: "tdd 的本地文件被修改",
  action: "处理本地改动",
  asset: "tdd",
  kind: "skill",
  impact: "本地已改",
  project: ALPHA,
  projects: [ALPHA],
  locations: [at("alpha/.agents/skills/tdd", "1a2b3c4", "本地已改")],
});

export const duplicate = finding({
  id: "duplicate:pdf",
  category: "duplicate",
  target: "adopt",
  title: "pdf 有 2 份副本",
  action: "收录到资产库",
  foot: "原位置换为受管软链，Agent 读取不变，事前自动备份。",
  ready: true,
  asset: "pdf",
  kind: "skill",
  impact: "2 份 → 1 份",
  brief: "2 份内容相同",
  locations: [
    at("~/.claude/skills/pdf", "1a2b3c4", "相同"),
    at("~/.codex/skills/pdf", "1a2b3c4", "相同"),
  ],
});

export const duplicateRepos = finding({
  id: "duplicate:repos",
  category: "duplicate",
  target: "library",
  title: "2 个仓库存放着相同的 skill",
  action: "去资产库查看 →",
  kind: "skill",
  projects: [ALPHA, BETA],
});

export const update = finding({
  id: "update:def5678:review",
  category: "update",
  target: "upgrade",
  title: "review 有新版本，2 个项目可更新",
  action: "审阅更新",
  asset: "review",
  kind: "skill",
  impact: "2 个项目",
  brief: "alpha、beta",
  projects: [ALPHA, BETA],
});

export const inconsistent = finding({
  id: "inconsistent:global-skills",
  category: "inconsistent",
  target: "global",
  title: "3 个全局 skill 在各工具间分发不齐",
  action: "去全局页查看 →",
  kind: "skill",
  impact: "Codex 缺 2",
});

export const detached = finding({
  id: "detached:/Users/dev/.agents/.skill-lock.json",
  category: "detached",
  target: "global",
  title: "全局锁文件与实际目录不一致",
  action: "去全局页查看 →",
});

export const globalTax = finding({
  id: "global-tax:codex:lark-*",
  category: "global-tax",
  target: "global",
  title: "Codex：5 个 lark-* skill 加载进了每一个项目",
  action: "去全局页清理",
  tool: "codex",
  kind: "skill",
  impact: "每个项目 −0.6k",
});

export const EVERY = [
  globalTax,
  detached,
  inconsistent,
  update,
  duplicate,
  drift,
  truncated,
  invalidRuleMixed,
  unreadable,
  conflictSkill,
  secretMcp,
];
