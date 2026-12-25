/**
 * 方案 B Round 2 状态化交互示例数据引擎（仅在 `fixtures` 模式下加载）。
 *
 * 严格遵循 `fangcun-core` 导出的 DTO 结构，完整覆盖三工具（Claude Code / Codex / Antigravity），
 * 所有写操作都会真实变更内存状态并即时反映在上下文、预算条、收件箱、全局页与时光机中。
 */
import { looksLikePlaintextSecret } from "@/lib/format";
import type { ErrorPayload } from "../bindings/ErrorPayload";
import type { GlobalStatus } from "../bindings/GlobalStatus";
import type {
  ActivityRecordExt,
  Applied,
  AssetHit,
  AssetKind,
  ChangeExt,
  ChangePlanExt,
  CheckupReport,
  CustomMcpInput,
  DriftChoice,
  EffectiveContextExt,
  EffectiveItemExt,
  FindingExt,
  GlobalItemRef,
  GlobalOverviewExt,
  GlobalRemoveScope,
  GlobalRowExt,
  HistoryEntry,
  LibraryOverviewExt,
  LibraryRowExt,
  LocalDirScan,
  LocalDirSkill,
  LocalSourceInfo,
  ManifestEditExt,
  ManifestView,
  ObservedInspection,
  ObservedItem,
  Overview,
  ProjectSummaryExt,
  RecordFilter,
  SecretFindingItem,
  SecretInfo,
  SecretMigrateOverride,
  SettingsForm,
  SyncMode,
  ToolId,
  ToolInfo,
} from "../types";

interface FixtureProjectItem {
  id: string;
  name: string;
  kind: AssetKind;
  scope: "project" | "global" | "personal";
  agents: ToolId[];
  version: string | null;
  source: string | null;
  resident: number | null;
  enabled: boolean;
  disableable: boolean;
  agyNoProjectDisable?: boolean;
  agyManualOnly?: boolean;
  touchesOutsideProject?: boolean;
  members?: string[];
  command?: string | null;
  files: string[];
  location: string;
  ruleTrigger?: "always-on" | "model-decision" | "glob" | "manual" | "invalid" | null;
  ruleGlobs?: string | null;
  aboveRoot?: boolean;
  truncated?: boolean;
  byteSizeLabel?: string;
  hasPlaintextSecret?: boolean;
  unadopted?: boolean;
  isConflict?: boolean;
  conflictGlobalVer?: string;
  conflictProjectVer?: string;
  usage?: Record<string, number>;
  statusByAgent?: Partial<Record<ToolId, string>>;
  statusText: string;
  state:
    | "synced"
    | "drifted"
    | "updatable"
    | "script-changed"
    | "unknown-source"
    | "overridden"
    | null;
  reason: string;
  secrets?: string[];
  policy?: { policy: "pin" | "track"; value: string } | null;
  drift?: {
    active: boolean;
    locked: string;
    add: number;
    del: number;
    concurrentUpstream?: string;
    sharedAffected: string[];
    diffLines: Array<{ kind: "hunk" | "context" | "add" | "remove"; text: string }>;
  };
  update?: {
    active: boolean;
    from: string;
    to: string;
    hasScripts: boolean;
    scriptPath: string;
    diffLines: Array<{ kind: "hunk" | "context" | "add" | "remove"; text: string }>;
  };
}

interface FixtureObserved extends ObservedItem {
  agents: ToolId[];
  preview: string;
}

interface FixtureProject {
  id: string;
  name: string;
  path: string;
  registered: boolean;
  ignored?: boolean;
  mode: SyncMode;
  committers: number;
  targets: ToolId[];
  budget: number;
  codexUntrusted?: boolean;
  items: FixtureProjectItem[];
  observed: FixtureObserved[];
}

interface FixtureGlobalItem {
  id: string;
  kind: AssetKind;
  name: string;
  count: number;
  members: string[];
  usedBy: string[];
  resident: number | null;
  inLibrary: boolean;
  source: string | null;
  version: string | null;
  location: string;
  sharedDir?: string | null;
  sharedTools?: string[];
  externalWarning?: string | null;
  status: GlobalStatus;
  statusLabel: string;
  agents: ToolId[];
}

interface PendingPlanAction {
  plan: ChangePlanExt;
  execute: () => {
    project: string | null;
    projectLabel: string;
    title: string;
    revert?: () => void;
    irrevocableReason?: string;
    revertHint?: string;
  };
}

/** `writesKeychain` 只给示例里的回滚计划用，不随记录给界面（内核的记录没有它）。 */
type FixtureRecord = ActivityRecordExt & { writesKeychain?: boolean };

interface FixtureState {
  settings: SettingsForm;
  projects: FixtureProject[];
  globalItems: FixtureGlobalItem[];
  libraryRows: LibraryRowExt[];
  localSources: LocalSourceInfo[];
  secrets: SecretInfo[];
  secretFindingActive: boolean;
  secretFindingConflict: boolean;
  records: FixtureRecord[];
  revertActions: Record<string, () => void>;
  pendingPlans: Map<number, PendingPlanAction>;
  nextPlanId: number;
  /** 「换回实体文件」做过了。 */
  released: boolean;
  nextRecordSeq: number;
}

const LARK_SKILLS: Array<{ name: string; resident: number }> = [
  { name: "lark-doc", resident: 1200 },
  { name: "lark-im", resident: 1100 },
  { name: "lark-base", resident: 1100 },
  { name: "lark-calendar", resident: 1000 },
  { name: "lark-sheets", resident: 1000 },
  { name: "lark-drive", resident: 1000 },
];

function makeLarkProjectItems(
  idPrefix: string,
  agents: ToolId[],
  usage: Record<string, number>,
  statusText: string,
  itemState: FixtureProjectItem["state"],
  reason: string,
): FixtureProjectItem[] {
  return LARK_SKILLS.map((sk) => ({
    id: `${idPrefix}-${sk.name}`,
    name: sk.name,
    kind: "skill" as const,
    scope: "global" as const,
    agents,
    version: "2026-10",
    source: "local:lark-skills",
    resident: sk.resident,
    enabled: true,
    disableable: true,
    members: [sk.name],
    files: [`~/.agents/skills/${sk.name}`],
    location: `~/.agents/skills/${sk.name}`,
    usage,
    statusText,
    state: itemState,
    reason,
  }));
}

function makeLarkGlobalItems(): FixtureGlobalItem[] {
  return LARK_SKILLS.map((sk) => ({
    id: `g-${sk.name}`,
    kind: "skill" as const,
    name: sk.name,
    count: 1,
    members: [sk.name],
    usedBy: ["client-acme"],
    resident: sk.resident,
    inLibrary: true,
    source: "local:lark-skills",
    version: "2026-10",
    location: `~/.agents/skills/${sk.name}`,
    sharedDir: "~/.agents/skills/",
    sharedTools: ["Codex", "Antigravity"],
    externalWarning: `Cursor (~/.cursor/skills/${sk.name})`,
    status: "suggest-bundle" as const,
    statusLabel: "仅 1 个项目在用",
    agents: ["claude-code", "codex", "antigravity"],
  }));
}

function detectScenarioFromEnv(): "daily" | "empty" | "readonly" {
  if (typeof window === "undefined") return "daily";
  const w = window as { __FANGCUN_FIXTURE_SCENARIO__?: string };
  if (w.__FANGCUN_FIXTURE_SCENARIO__ === "empty") return "empty";
  if (w.__FANGCUN_FIXTURE_SCENARIO__ === "readonly") return "readonly";
  const query = `${window.location.search}&${window.location.hash}`;
  if (query.includes("scenario=empty")) return "empty";
  if (query.includes("scenario=readonly")) return "readonly";
  return "daily";
}

function createInitialState(scenario: "daily" | "empty" | "readonly"): FixtureState {
  if (scenario === "empty") {
    return {
      settings: { readOnly: false, snapshotDays: 30, snapshotKeep: 20, notifyDrift: false },
      projects: [],
      globalItems: [],
      libraryRows: [],
      localSources: [],
      secrets: [],
      secretFindingActive: false,
      secretFindingConflict: false,
      records: [],
      revertActions: {},
      pendingPlans: new Map(),
      nextPlanId: 1,
      released: false,
      nextRecordSeq: 1,
    };
  }

  return {
    settings: {
      readOnly: scenario === "readonly",
      snapshotDays: 30,
      snapshotKeep: 20,
      notifyDrift: false,
    },
    projects: [
      {
        id: "/Users/dev/code/evals_studio",
        name: "evals_studio",
        path: "~/code/evals_studio",
        registered: true,
        mode: "link",
        committers: 1,
        targets: ["claude-code", "codex", "antigravity"],
        budget: 20000,
        items: [
          {
            id: "inst-agents",
            name: "AGENTS.md",
            kind: "instruction",
            scope: "project",
            agents: ["claude-code", "codex", "antigravity"],
            version: null,
            source: "项目根目录",
            resident: 2400,
            enabled: true,
            disableable: false,
            files: ["AGENTS.md"],
            location: "AGENTS.md",
            statusText: "始终加载",
            state: "synced",
            reason: "Claude Code、Codex 与 Antigravity 均直接读取项目根 AGENTS.md。",
          },
          {
            id: "inst-claude",
            name: "CLAUDE.md",
            kind: "instruction",
            scope: "project",
            agents: ["claude-code"],
            version: null,
            source: "项目根目录",
            resident: 100,
            enabled: true,
            disableable: false,
            files: ["CLAUDE.md"],
            location: "CLAUDE.md",
            statusText: "镜像自 AGENTS.md",
            state: "synced",
            reason: "通过引用同步指向 AGENTS.md，避免两份指令分叉。",
          },
          {
            id: "inst-parent",
            name: "~/code/CLAUDE.md",
            kind: "instruction",
            scope: "global",
            agents: ["claude-code"],
            version: null,
            source: "上层目录（只读）",
            resident: 300,
            enabled: true,
            disableable: false,
            aboveRoot: true,
            files: ["~/code/CLAUDE.md"],
            location: "~/code/CLAUDE.md",
            statusText: "继承自上层工作区目录",
            state: null,
            reason: "Claude Code 启动时会向上查找并拼接上层目录指令，方寸仅只读展示。",
          },
          {
            id: "agy-rule-always",
            name: "code-style.md",
            kind: "instruction",
            scope: "project",
            agents: ["antigravity"],
            version: null,
            source: ".agents/rules/code-style.md",
            resident: 600,
            enabled: true,
            disableable: false,
            ruleTrigger: "always-on",
            files: [".agents/rules/code-style.md"],
            location: ".agents/rules/code-style.md",
            statusText: "始终生效 · 常驻全文",
            state: "synced",
            reason: "规则声明为 always_on，每轮会话全文注入。",
          },
          {
            id: "agy-rule-model",
            name: "db-migrations.md",
            kind: "instruction",
            scope: "project",
            agents: ["antigravity"],
            version: null,
            source: ".agents/rules/db-migrations.md",
            resident: 100,
            enabled: true,
            disableable: false,
            ruleTrigger: "model-decision",
            files: [".agents/rules/db-migrations.md"],
            location: ".agents/rules/db-migrations.md",
            statusText: "智能按需 · 仅索引常驻",
            state: "synced",
            reason: "仅每轮注入路径与描述，正文由模型按需读取。",
          },
          {
            id: "agy-rule-glob",
            name: "frontend-css.md",
            kind: "instruction",
            scope: "project",
            agents: ["antigravity"],
            version: null,
            source: ".agents/rules/frontend-css.md",
            resident: 0,
            enabled: true,
            disableable: false,
            ruleTrigger: "glob",
            ruleGlobs: "**/*.css",
            files: [".agents/rules/frontend-css.md"],
            location: ".agents/rules/frontend-css.md",
            statusText: "按文件触发（**/*.css）",
            state: null,
            reason: "仅在编辑匹配文件时加载，不占常驻。",
          },
          {
            id: "agy-rule-manual",
            name: "release-notes.md",
            kind: "instruction",
            scope: "project",
            agents: ["antigravity"],
            version: null,
            source: ".agents/rules/release-notes.md",
            resident: 0,
            enabled: true,
            disableable: false,
            ruleTrigger: "manual",
            files: [".agents/rules/release-notes.md"],
            location: ".agents/rules/release-notes.md",
            statusText: "手动引用（@ 提及加载）",
            state: null,
            reason: "仅手动提及时加载，不占常驻。",
          },
          {
            id: "agy-rule-invalid",
            name: "legacy-draft.md",
            kind: "instruction",
            scope: "project",
            agents: ["antigravity"],
            version: null,
            source: ".agents/rules/legacy-draft.md",
            resident: 0,
            enabled: true,
            disableable: false,
            ruleTrigger: "invalid",
            files: [".agents/rules/legacy-draft.md"],
            location: ".agents/rules/legacy-draft.md",
            statusText: "配置有误 · 未加载",
            state: "drifted",
            reason: "缺少合法 trigger 声明，Antigravity 已静默跳过此规则文件。",
          },
          {
            id: "skill-harness",
            name: "project-harness",
            kind: "skill",
            scope: "project",
            agents: ["claude-code", "codex", "antigravity"],
            version: "4d9b1eb",
            source: "local:luyao-skills",
            resident: 400,
            enabled: true,
            disableable: false,
            files: [".agents/skills/project-harness", ".claude/skills/project-harness"],
            location: ".agents/skills/project-harness",
            policy: { policy: "pin", value: "4d9b1eb" },
            statusText: "本地有修改 (+3 −1) · 上游有新版",
            state: "drifted",
            reason: "工作目录文件与锁定版本 4d9b1eb 不一致，且源仓库另有新提交 9c1f2a。",
            drift: {
              active: true,
              locked: "4d9b1eb",
              add: 3,
              del: 1,
              concurrentUpstream: "9c1f2a（源仓库另有 1 个新提交）",
              sharedAffected: ["agent-lab", "fangcun", "blog-site", "notes-kit"],
              diffLines: [
                { kind: "context", text: "  ## 收尾检查" },
                { kind: "remove", text: "- 运行全部测试后再提交。" },
                { kind: "add", text: "+ 先运行受影响的测试，再运行全部测试。" },
                { kind: "add", text: "+ 提交前确认没有未写回源仓库的本地修改。" },
                { kind: "add", text: "+ 新增依赖时同步更新项目清单。" },
              ],
            },
          },
          {
            id: "skill-tdd",
            name: "tdd",
            kind: "skill",
            scope: "project",
            agents: ["claude-code", "codex", "antigravity"],
            version: "a1b2c3",
            source: "github:obra/superpowers",
            resident: 200,
            enabled: true,
            disableable: false,
            files: [".agents/skills/tdd", ".claude/skills/tdd", "fangcun.lock"],
            location: ".agents/skills/tdd",
            policy: { policy: "track", value: "main" },
            statusText: "有新版 b7e9f0 · 含脚本变更",
            state: "script-changed",
            reason:
              "上游发布新版 b7e9f0，包含新增可执行脚本 scripts/run-tests.sh，升级前需先审阅代码。",
            update: {
              active: true,
              from: "a1b2c3",
              to: "b7e9f0",
              hasScripts: true,
              scriptPath: "scripts/run-tests.sh",
              diffLines: [
                { kind: "add", text: "+ #!/bin/sh" },
                { kind: "add", text: "+ set -e" },
                { kind: "add", text: '+ echo "Running scoped test suite..."' },
                { kind: "add", text: "+ pnpm test -- --run" },
              ],
            },
          },
          {
            id: "skill-frontend-conflict",
            name: "frontend-design",
            kind: "skill",
            scope: "project",
            agents: ["claude-code", "codex", "antigravity"],
            version: "v1.3.0",
            source: "github:acme/skills",
            resident: 200,
            enabled: true,
            disableable: false,
            isConflict: true,
            conflictGlobalVer: "v1.1.0",
            conflictProjectVer: "v1.3.0",
            files: [
              "~/.claude/skills/frontend-design",
              "~/.agents/skills/frontend-design",
              ".agents/skills/frontend-design",
            ],
            location: ".agents/skills/frontend-design",
            statusText: "被全局 v1.1.0 覆盖",
            state: "overridden",
            reason: "全局层与项目层存在同名技能，不同工具的覆盖顺序不一致。",
          },
          ...makeLarkProjectItems(
            "skill",
            ["claude-code", "codex", "antigravity"],
            { "claude-code": 0, codex: 0, antigravity: 0 },
            "所有工具近 30 天均未使用",
            "drifted",
            "全局默认加载，近 30 天在本项目各工具均未触发，可按项目停用或从全局移出。",
          ),
          {
            id: "skill-grill",
            name: "grill-me",
            kind: "skill",
            scope: "global",
            agents: ["claude-code", "codex", "antigravity"],
            version: "v1.2.0",
            source: "github:obra/superpowers",
            resident: 400,
            agyManualOnly: true,
            enabled: true,
            disableable: true,
            files: ["~/.agents/skills/grill-me"],
            location: "~/.agents/skills/grill-me",
            usage: { "claude-code": 0, codex: 18, antigravity: 6 },
            statusByAgent: {
              "claude-code": "Claude 未使用 · Codex 18 次 / Antigravity 6 次",
              codex: "近 30 天触发 18 次 · Antigravity 6 次",
              antigravity: "仅手动触发（/grill-me）· 不占常驻",
            },
            statusText: "Claude 未使用 · Codex 18 次 / Antigravity 6 次",
            state: "updatable",
            reason:
              "位于 ~/.agents/skills/，由 Codex 与 Antigravity 共享；Antigravity 识别为仅手动触发，不占常驻。",
          },
          {
            id: "skill-pr-review",
            name: "pr-review",
            kind: "skill",
            scope: "global",
            agents: ["claude-code", "codex", "antigravity"],
            version: null,
            source: null,
            unadopted: true,
            resident: 300,
            enabled: true,
            disableable: false,
            files: ["~/.agents/skills/pr-review"],
            location: "~/.agents/skills/pr-review",
            usage: { "claude-code": 12, codex: 4, antigravity: 9 },
            statusText: "未收录",
            state: "unknown-source",
            reason: "直接存在于全局目录，备份纳入管理后可安全追踪与撤销。",
          },
          {
            id: "mcp-github",
            name: "github",
            kind: "mcp",
            scope: "project",
            agents: ["claude-code", "codex", "antigravity"],
            version: "server-github",
            source: "npm:@modelcontextprotocol/server-github",
            command: "npx -y @modelcontextprotocol/server-github",
            resident: null,
            enabled: true,
            disableable: false,
            files: [".mcp.json", ".codex/config.toml", ".agents/mcp_config.json"],
            location: ".mcp.json",
            secrets: ["GITHUB_TOKEN → 钥匙串 github-token"],
            statusByAgent: {
              "claude-code": "密钥已托管钥匙串",
              codex: "需在终端导出 GITHUB_TOKEN",
              antigravity: "默认按需加载 · 仅支持 OAuth 或全局手动配密钥",
            },
            statusText: "密钥已托管钥匙串",
            state: "synced",
            reason: "项目声明的 MCP 服务，工具定义按需加载，不预估常驻大小。",
          },
          {
            id: "mcp-stripe",
            name: "stripe",
            kind: "mcp",
            scope: "project",
            agents: ["claude-code", "codex", "antigravity"],
            version: "server-stripe",
            source: "npm:@stripe/mcp",
            command: "npx -y @stripe/mcp",
            resident: null,
            enabled: true,
            disableable: false,
            hasPlaintextSecret: true,
            files: [".mcp.json"],
            location: ".mcp.json",
            statusText: "发现明文密钥（STRIPE_API_KEY）",
            state: "script-changed",
            reason: ".mcp.json 中存在直接写入的 STRIPE_API_KEY，建议迁入本机钥匙串。",
          },
          {
            id: "mcp-context7",
            name: "context7",
            kind: "mcp",
            scope: "global",
            agents: ["claude-code", "codex", "antigravity"],
            version: "global",
            source: "npm:@upstash/context7-mcp",
            command: "npx -y @upstash/context7-mcp",
            resident: null,
            enabled: true,
            disableable: true,
            agyNoProjectDisable: true,
            touchesOutsideProject: true,
            files: ["~/.claude.json", "~/.codex/config.toml", "~/.gemini/config/mcp_config.json"],
            location: "~/.claude.json",
            usage: { "claude-code": 0, codex: 0, antigravity: 0 },
            statusByAgent: {
              "claude-code": "近 30 天未使用",
              codex: "近 30 天未使用",
              antigravity: "默认按需加载 · 仅可在全局停用",
            },
            statusText: "近 30 天未使用",
            state: null,
            reason: "全局 MCP 服务；Antigravity 不支持按项目单独停用全局 MCP。",
          },
        ],
        observed: [
          {
            agents: ["claude-code"],
            kind: "hook",
            name: "PostToolUse · 格式化代码",
            scope: "project",
            note: "会执行脚本 · 点开查看",
            location: ".claude/settings.json → hooks.PostToolUse[0]",
            preview:
              '{\n  "matcher": "Edit|Write",\n  "hooks": [\n    {\n      "type": "command",\n      "command": "pnpm biome check --write $CLAUDE_FILE_PATHS"\n    }\n  ]\n}\n// 只读预览（敏感值已自动打码，方寸不会修改 Hook）',
          },
          {
            agents: ["claude-code"],
            kind: "plugin",
            name: "code-review-kit",
            scope: "global",
            note: "含 2 个斜杠命令",
            location: "~/.claude/plugins/code-review-kit/plugin.json",
            preview:
              '{\n  "name": "code-review-kit",\n  "version": "1.4.0",\n  "commands": ["/review-pr", "/audit-diff"]\n}',
          },
          {
            agents: ["antigravity"],
            kind: "hook",
            name: "orca-status",
            scope: "global",
            note: "已启用（PreToolUse / Stop）",
            location: "~/.gemini/config/hooks.json",
            preview:
              '{\n  "orca-status": {\n    "enabled": true,\n    "PreToolUse": [{ "command": "notify-status running" }],\n    "Stop": [{ "command": "notify-status idle" }]\n  }\n}',
          },
          {
            agents: ["antigravity"],
            kind: "subagent",
            name: "reviewer",
            scope: "project",
            note: "自定义子代理",
            location: ".agents/agents/reviewer/agent.md",
            preview: "---\nname: reviewer\ndescription: 代码审查只读子代理\nsubagent: true\n---",
          },
          {
            agents: ["antigravity"],
            kind: "slash-command",
            name: "/deploy",
            scope: "project",
            note: "旧版工作流 · 建议转为技能",
            location: ".agents/workflows/deploy.md",
            preview:
              "# 旧版工作流（官方建议迁移为技能）\n在 Antigravity 中运行 /migrate-workflows 可转为标准技能。",
          },
        ],
      },
      {
        id: "/Users/dev/code/fangcun",
        name: "fangcun",
        path: "~/code/fangcun",
        registered: true,
        mode: "vendor",
        committers: 3,
        targets: ["claude-code", "codex", "antigravity"],
        budget: 20000,
        codexUntrusted: true,
        items: [
          {
            id: "fc-inst-agents",
            name: "AGENTS.md",
            kind: "instruction",
            scope: "project",
            agents: ["claude-code", "codex", "antigravity"],
            version: null,
            source: "项目根目录",
            resident: 8600,
            enabled: true,
            disableable: false,
            truncated: true,
            byteSizeLabel: "38.4 KiB",
            files: ["AGENTS.md"],
            location: "AGENTS.md",
            statusByAgent: {
              "claude-code": "始终加载 · 8.6k",
              codex: "超过 32 KiB 上限 · 尾部已截断",
              antigravity: "超过单文件 24 KB 上限 · 已截断",
            },
            statusText: "超过指令大小上限 · 已截断",
            state: "script-changed",
            reason: "当前 38.4 KiB：Codex 超 32 KiB 截断；Antigravity 单文件超 24 KB 截断。",
          },
          {
            id: "fc-skill-tdd",
            name: "tdd",
            kind: "skill",
            scope: "project",
            agents: ["claude-code", "codex", "antigravity"],
            version: "a1b2c3",
            source: "github:obra/superpowers",
            resident: 200,
            enabled: true,
            disableable: false,
            policy: { policy: "pin", value: "a1b2c3" },
            files: [".agents/skills/tdd", "fangcun.toml", "fangcun.lock"],
            location: ".agents/skills/tdd",
            statusText: "已固定 a1b2c3（生产锁定）",
            state: "synced",
            reason: "拷入项目仓库，随 Git 共享给 3 位队友。",
          },
          ...makeLarkProjectItems(
            "fc-skill",
            ["claude-code", "codex", "antigravity"],
            { "claude-code": 0, codex: 0, antigravity: 0 },
            "所有工具近 30 天均未使用",
            "drifted",
            "全局默认加载，近 30 天未触发。",
          ),
        ],
        observed: [],
      },
      {
        id: "/Users/dev/code/client-acme",
        name: "client-acme",
        path: "~/code/client-acme",
        registered: true,
        mode: "vendor",
        committers: 4,
        targets: ["claude-code", "antigravity"],
        budget: 24000,
        items: [
          ...makeLarkProjectItems(
            "acme",
            ["claude-code", "antigravity"],
            { "claude-code": 42, codex: 0, antigravity: 15 },
            "高频使用 · Claude 42 次 / Antigravity 15 次",
            "synced",
            "本项目高频使用该全局技能，建议下沉到本项目专属清单。",
          ),
        ],
        observed: [],
      },
      {
        id: "/Users/dev/code/agent-lab",
        name: "agent-lab",
        path: "~/code/agent-lab",
        registered: true,
        mode: "link",
        committers: 1,
        targets: ["claude-code", "codex", "antigravity"],
        budget: 20000,
        items: [
          {
            id: "lab-tdd",
            name: "tdd",
            kind: "skill",
            scope: "personal",
            agents: ["claude-code", "codex", "antigravity"],
            version: "dev",
            source: "local:superpowers",
            resident: 200,
            enabled: true,
            disableable: false,
            files: ["fangcun.local.toml"],
            location: ".agents/skills/tdd",
            statusText: "开发模式 · 直连本地源目录",
            state: "synced",
            reason: "通过个人覆盖直连本地开发目录，不改团队锁文件。",
          },
        ],
        observed: [],
      },
      {
        id: "/Users/dev/code/luyao-skills",
        name: "luyao-skills",
        path: "~/code/luyao-skills",
        registered: false,
        mode: "link",
        committers: 1,
        targets: ["claude-code", "antigravity"],
        budget: 20000,
        items: [
          {
            id: "ls-inst",
            name: "AGENTS.md",
            kind: "instruction",
            scope: "project",
            agents: ["claude-code", "codex", "antigravity"],
            version: null,
            source: "项目根目录",
            resident: 800,
            enabled: true,
            disableable: false,
            files: ["AGENTS.md"],
            location: "AGENTS.md",
            statusText: "始终加载",
            state: "synced",
            reason: "项目根目录指令文件。",
          },
        ],
        observed: [],
      },
    ],

    globalItems: [
      ...makeLarkGlobalItems(),
      {
        id: "g-claude-md",
        kind: "instruction",
        name: "~/.claude/CLAUDE.md",
        count: 1,
        members: ["CLAUDE.md"],
        usedBy: ["全部 Claude 项目"],
        resident: 1200,
        inLibrary: true,
        source: "全局指令",
        version: null,
        location: "~/.claude/CLAUDE.md",
        status: "always-loaded",
        statusLabel: "全文加载",
        agents: ["claude-code"],
      },
      {
        id: "g-gemini-md",
        kind: "instruction",
        name: "~/.gemini/GEMINI.md",
        count: 1,
        members: ["GEMINI.md"],
        usedBy: ["全部 Antigravity 项目"],
        resident: 900,
        inLibrary: true,
        source: "全局指令",
        version: null,
        location: "~/.gemini/GEMINI.md",
        status: "always-loaded",
        statusLabel: "全文加载",
        agents: ["antigravity"],
      },
      {
        id: "g-pptx",
        kind: "skill",
        name: "pptx",
        count: 1,
        members: ["pptx"],
        usedBy: [],
        resident: 300,
        inLibrary: true,
        source: "github:anthropics/skills",
        version: "v1.0.2",
        location: "~/.agents/skills/pptx",
        sharedDir: "~/.agents/skills/",
        sharedTools: ["Codex", "Antigravity"],
        status: "never-used",
        statusLabel: "近 30 天从未使用",
        agents: ["claude-code", "codex", "antigravity"],
      },
      {
        id: "g-pr-review",
        kind: "skill",
        name: "pr-review",
        count: 1,
        members: ["pr-review"],
        usedBy: ["evals_studio", "fangcun", "client-acme", "agent-lab", "blog-site", "notes-kit"],
        resident: 300,
        inLibrary: false,
        source: null,
        version: null,
        location: "~/.agents/skills/pr-review",
        sharedDir: "~/.agents/skills/",
        sharedTools: ["Codex", "Antigravity"],
        status: "every-project",
        statusLabel: "全部项目在用 · 未收录",
        agents: ["claude-code", "codex", "antigravity"],
      },
      {
        id: "g-context7",
        kind: "mcp",
        name: "context7",
        count: 1,
        members: ["context7"],
        usedBy: [],
        resident: null,
        inLibrary: false,
        source: null,
        version: null,
        location: "~/.claude.json",
        status: "never-used",
        statusLabel: "从未使用 · 未收录",
        agents: ["claude-code", "codex", "antigravity"],
      },
      {
        id: "g-remote-linear",
        kind: "mcp",
        name: "linear-remote（远程地址）",
        count: 1,
        members: ["linear-remote"],
        usedBy: [],
        resident: null,
        inLibrary: false,
        source: "https://mcp.linear.app/sse",
        version: null,
        location: "~/.gemini/config/mcp_config.json",
        status: "always-loaded",
        statusLabel: "远程地址 · 需手动管理",
        agents: ["claude-code", "antigravity"],
      },
      {
        id: "g-agy-builtin",
        kind: "skill",
        name: "agy-customizations 等内置技能",
        count: 18,
        members: ["agy-customizations"],
        usedBy: ["Antigravity 内置"],
        resident: 0,
        inLibrary: false,
        source: "builtin:antigravity",
        version: null,
        location: "~/.gemini/antigravity/builtin/skills/",
        status: "always-loaded",
        statusLabel: "应用内置 · 不可移出",
        agents: ["antigravity"],
      },
      {
        id: "g-codex-sys",
        kind: "skill",
        name: "codex-system（系统内置）",
        count: 1,
        members: ["codex-system"],
        usedBy: ["Codex 内置"],
        resident: 100,
        inLibrary: false,
        source: "builtin:codex",
        version: null,
        location: "~/.codex/skills/.system/",
        status: "always-loaded",
        statusLabel: "系统内置 · 不可移出",
        agents: ["codex"],
      },
    ],

    libraryRows: [
      {
        id: "lib-harness",
        name: "project-harness",
        kind: "skill",
        source: "local:luyao-skills",
        group: "local",
        status: "drift",
        drift: 1,
        usedBy: 4,
        resident: 400,
        hasScripts: false,
        store: "~/.fangcun/library/objects/4d9b1eb",
        summary: "项目工作流与自检规则",
        recent: [],
        adoptable: false,
        canBindSource: false,
        versions: [
          {
            label: "4d9b1eb",
            hash: "4d9b1eb",
            tag: "locked",
            note: "锁定中",
            users: [
              {
                name: "evals_studio",
                path: "/Users/dev/code/evals_studio",
                mode: "链接本机库",
                drift: true,
              },
              {
                name: "agent-lab",
                path: "/Users/dev/code/agent-lab",
                mode: "链接本机库",
                drift: false,
              },
              { name: "fangcun", path: "/Users/dev/code/fangcun", mode: "拷入仓库", drift: false },
            ],
          },
          {
            label: "e81c55a",
            hash: "e81c55a",
            tag: "fork",
            note: "已分化",
            users: [
              {
                name: "blog-site",
                path: "/Users/dev/code/blog-site",
                mode: "拷入仓库",
                drift: false,
              },
            ],
          },
        ],
      },
      {
        id: "lib-tdd",
        name: "tdd",
        kind: "skill",
        source: "github:obra/superpowers",
        group: "github",
        status: "updatable",
        drift: 0,
        usedBy: 4,
        resident: 200,
        hasScripts: true,
        store: "~/.fangcun/library/objects/a1b2c3",
        summary: "测试驱动开发工作流（含测试脚本）",
        recent: [],
        adoptable: false,
        canBindSource: false,
        versions: [
          {
            label: "b7e9f0",
            hash: "b7e9f0",
            tag: "latest",
            note: "上游最新（含脚本）",
            users: [],
          },
          {
            label: "a1b2c3",
            hash: "a1b2c3",
            tag: "locked",
            note: "在用",
            users: [
              {
                name: "evals_studio",
                path: "/Users/dev/code/evals_studio",
                mode: "跟随 main",
                drift: false,
              },
              {
                name: "fangcun",
                path: "/Users/dev/code/fangcun",
                mode: "固定 a1b2c3",
                drift: false,
              },
              {
                name: "blog-site",
                path: "/Users/dev/code/blog-site",
                mode: "拷入仓库",
                drift: true,
              },
              { name: "notes-kit", path: "/Users/dev/code/notes-kit", mode: "套装", drift: false },
            ],
          },
        ],
      },
      {
        id: "lib-skill-b",
        name: "skill-b",
        kind: "skill",
        source: "github:acme/skills",
        group: "github",
        status: "synced",
        drift: 0,
        usedBy: 1,
        resident: 300,
        hasScripts: false,
        store: "~/.fangcun/library/objects/v210",
        summary: "通用代码重构规范",
        recent: [],
        adoptable: false,
        canBindSource: false,
        versions: [
          {
            label: "v2.1.0",
            hash: "v210",
            tag: "latest",
            note: "最新",
            users: [
              {
                name: "agent-lab",
                path: "/Users/dev/code/agent-lab",
                mode: "链接本机库",
                drift: false,
              },
            ],
          },
        ],
      },
      {
        id: "lib-pr-review",
        name: "pr-review",
        kind: "skill",
        source: "~/.agents/skills/pr-review",
        group: "unknown",
        status: "unknown-source",
        drift: 0,
        usedBy: 6,
        resident: 300,
        hasScripts: false,
        store: null,
        summary: "未收录的全局技能，绑定来源后可加入项目清单",
        recent: [],
        adoptable: true,
        canBindSource: true,
        versions: [
          {
            label: "d4410e2",
            hash: "d4410e2",
            tag: "unadopted",
            note: "未绑定来源",
            users: [{ name: "全局层", path: null, mode: "6 个项目", drift: false }],
          },
        ],
      },
      {
        id: "lib-github",
        name: "github",
        kind: "mcp",
        source: "npm:@modelcontextprotocol/server-github",
        group: "local",
        status: "synced",
        drift: 0,
        usedBy: 1,
        resident: null,
        hasScripts: false,
        store: "~/.fangcun/library/mcp/github.toml",
        summary: "GitHub 仓库与 PR 工具服务",
        recent: [],
        adoptable: false,
        canBindSource: false,
        versions: [
          {
            label: "npx -y",
            hash: "github-mcp",
            tag: "locked",
            note: "已托管",
            users: [
              {
                name: "evals_studio",
                path: "/Users/dev/code/evals_studio",
                mode: "钥匙串密钥",
                drift: false,
              },
            ],
          },
        ],
      },
      {
        id: "lib-context7",
        name: "context7",
        kind: "mcp",
        source: "npm:@upstash/context7-mcp",
        group: "local",
        status: "unknown-source",
        drift: 0,
        usedBy: 0,
        resident: null,
        hasScripts: false,
        store: null,
        summary: "全局未收录的文档查询 MCP",
        recent: [],
        adoptable: true,
        canBindSource: false,
        versions: [
          {
            label: "全局未收录",
            hash: "context7-mcp",
            tag: "unadopted",
            note: "外部安装",
            users: [{ name: "全局层", path: null, mode: "0 项目触发", drift: false }],
          },
        ],
      },
    ],

    localSources: [
      { name: "luyao-skills", path: "~/code/luyao-skills", exists: true },
      { name: "lark-skills", path: "~/code/lark-skills", exists: true },
    ],

    secrets: [
      {
        name: "github-token",
        stored: true,
        usedBy: [
          {
            project: "/Users/dev/code/evals_studio",
            projectName: "evals_studio",
            server: "github",
            var: "GITHUB_TOKEN",
          },
        ],
      },
      {
        name: "stripe-api-key",
        stored: true,
        usedBy: [
          {
            project: "/Users/dev/code/billing-service",
            projectName: "billing-service",
            server: "stripe",
            var: "STRIPE_API_KEY",
          },
        ],
      },
    ],

    secretFindingActive: true,
    secretFindingConflict: true,

    records: [
      {
        id: "rec-128",
        at: "今天 10:42",
        kind: "sync",
        title: "调整 evals_studio 上下文预算为 20k",
        project: "/Users/dev/code/evals_studio",
        projectLabel: "evals_studio",
        trigger: "desktop",
        snapshot: 128,
        snapshots: [{ project: "/Users/dev/code/evals_studio", id: 128 }],
        reverts: null,
        status: "applied",
        summary: "更新 fangcun.toml 常驻预算上限为 20000 tokens。",
        files: [{ op: "modify", path: "fangcun.toml", note: "预算调整为 20000" }],
        command: "fangcun sync",
        output: null,
      },
      {
        id: "rec-127",
        at: "昨天 18:05",
        kind: "upgrade",
        title: "接入 github MCP 并迁入密钥至钥匙串",
        project: "/Users/dev/code/evals_studio",
        projectLabel: "evals_studio",
        trigger: "desktop",
        snapshot: 127,
        snapshots: [{ project: "/Users/dev/code/evals_studio", id: 127 }],
        reverts: null,
        status: "applied",
        summary: "替换明文为安全引用，并同步更新本机个人配置。",
        writesKeychain: true,
        files: [
          { op: "modify", path: ".mcp.json", note: "明文替换为环境变量引用" },
          { op: "modify", path: "~/.claude.json", note: "写入本机个人配置" },
        ],
        command: null,
        output: null,
      },
      {
        id: "rec-126",
        at: "11-12 18:05",
        kind: "sync",
        title: "升级 frontend-design v1.1.0 → v1.3.0",
        project: "/Users/dev/code/evals_studio",
        projectLabel: "evals_studio",
        trigger: "desktop",
        snapshot: 126,
        snapshots: [{ project: "/Users/dev/code/evals_studio", id: 126 }],
        reverts: null,
        status: "applied",
        summary: "锁定 frontend-design 至 v1.3.0。",
        files: [{ op: "modify", path: "fangcun.lock", note: "锁定 frontend-design v1.3.0" }],
        command: null,
        output: null,
      },
      {
        id: "rec-125",
        at: "11-11 09:30",
        kind: "upgrade",
        title: "推送 agent-helper 本地修改回 local:luyao-skills",
        project: "/Users/dev/code/agent-lab",
        projectLabel: "agent-lab",
        trigger: "desktop",
        snapshot: 125,
        snapshots: [],
        reverts: null,
        status: "applied",
        summary: "已在外部源仓库生成提交 7a91c04，无法通过方寸一键回滚。",
        irrevocableReason: "该操作已在外部源仓库生成真实 Git 提交，需在源仓库中执行回退。",
        revertHint: "git -C ~/code/luyao-skills revert 7a91c04",
        files: [
          {
            op: "modify",
            path: "~/code/luyao-skills/agent-helper/SKILL.md",
            note: "已生成源仓库提交 7a91c04",
          },
        ],
        command: null,
        output: null,
      },
    ],
    revertActions: {},
    pendingPlans: new Map(),
    nextPlanId: 100,
    released: false,
    nextRecordSeq: 129,
  };
}

let state: FixtureState = createInitialState(detectScenarioFromEnv());

export function resetFixtures(scenario: "daily" | "empty" | "readonly" = "daily"): void {
  state = createInitialState(scenario);
}

function assertWritable(): void {
  if (state.settings.readOnly) {
    throw {
      code: "read-only",
      message: "当前处于只读模式，已拦截写入与联网检查更新。",
    } satisfies ErrorPayload;
  }
}

function itemResidentForTool(item: FixtureProjectItem, tool: ToolId): number | null {
  if (item.kind === "mcp") return null;
  if (tool === "antigravity" && item.agyManualOnly) return 0;
  return item.resident;
}

function isItemEffectivelyEnabled(item: FixtureProjectItem, tool: ToolId): boolean {
  if (tool === "antigravity" && item.agyNoProjectDisable) return true;
  return item.enabled;
}

function computeFindings(): FindingExt[] {
  const list: FindingExt[] = [];
  for (const p of state.projects) {
    if (!p.registered) continue;
    for (const it of p.items) {
      if (it.drift?.active) {
        list.push({
          id: `drift:${p.id}:${it.name}`,
          category: "drift",
          title: `${it.name} 本地有修改${it.drift.concurrentUpstream ? "（上游另有新版）" : ""}`,
          status: "pending",
          intro: `改动 +${it.drift.add} −${it.drift.del} 行 · 共享正本波及 ${it.drift.sharedAffected.length} 个项目`,
          locations: [{ path: p.name, detail: it.location, note: "本地有修改", tone: "warn" }],
          action: "处理改动",
          foot: "",
          ready: false,
          record: null,
          metric: null,
          metricNote: null,
          impact: `+${it.drift.add} −${it.drift.del}`,
          brief: `${p.name} · 共享正本波及 ${it.drift.sharedAffected.length} 个项目`,
          target: "drift",
          asset: it.name,
          kind: "skill",
          project: p.id,
          projects: [p.id],
          command: `cd ${p.id} && fangcun drift ${it.name}`,
        });
      }
      if (it.update?.active) {
        list.push({
          id: `update:${p.id}:${it.name}`,
          category: "update",
          title: `${it.name} 上游发布新版 ${it.update.to}${it.update.hasScripts ? "（含脚本变更）" : ""}`,
          status: "pending",
          intro: "可按各项目版本策略逐一勾选升级，绝不误动其他未处理的本地改动。",
          locations: [
            {
              path: p.name,
              detail: `${it.update.from} → ${it.update.to}`,
              note: "有新版",
              tone: "info",
            },
          ],
          action: "审阅更新",
          foot: "",
          ready: false,
          record: null,
          metric: null,
          metricNote: null,
          impact: `${it.update.from} → ${it.update.to}`,
          brief: `${p.name} · 可按项目逐一勾选`,
          target: "upgrade",
          asset: it.name,
          kind: "skill",
          project: p.id,
          projects: [p.id],
          command: `fangcun update ${it.name} --dry-run`,
        });
      }
      if (it.isConflict) {
        list.push({
          id: `conflict:${p.id}:${it.name}`,
          category: "conflict",
          title: `${it.name} 同名冲突（全局 ${it.conflictGlobalVer} vs 项目 ${it.conflictProjectVer}）`,
          status: "pending",
          intro: "Claude Code 全局盖项目；Codex 双份加载；Antigravity 项目优先。",
          locations: [{ path: p.name, detail: it.location, note: "本地有修改", tone: "warn" }],
          action: "解决冲突",
          foot: "",
          ready: false,
          record: null,
          metric: null,
          metricNote: null,
          impact: "同名双份",
          brief: `${p.name} · 三工具覆盖顺序不同`,
          target: "conflict",
          asset: it.name,
          kind: "skill",
          project: p.id,
          projects: [p.id],
          command: `cd ${p.id} && fangcun why ${it.name}`,
        });
      }
      if (it.ruleTrigger === "invalid") {
        list.push({
          id: `invalid-rule:${p.id}:${it.name}`,
          category: "invalid-rule",
          title: `${it.name} 触发配置有误（Antigravity 未加载）`,
          status: "pending",
          intro: "缺少合法 trigger 声明，Antigravity 已静默跳过此规则文件。",
          locations: [{ path: p.name, detail: it.location, note: "本地有修改", tone: "warn" }],
          action: "去查看",
          foot: "",
          ready: false,
          record: null,
          metric: null,
          metricNote: null,
          impact: "未加载",
          brief: `${p.name} · 缺少合法 trigger 声明`,
          target: "project",
          kind: "instruction",
          tool: "antigravity",
          project: p.id,
          projects: [p.id],
        });
      }
      if (it.truncated) {
        list.push({
          id: `trunc:${p.id}:${it.name}`,
          category: "truncated",
          title: `${it.name} 超过指令大小上限将被截断`,
          status: "pending",
          intro: `当前 ${it.byteSizeLabel ?? "38.4 KiB"}（Codex 上限 32 KiB · Antigravity 单文件上限 24 KB）`,
          locations: [{ path: p.name, detail: it.location, note: "本地有修改", tone: "warn" }],
          action: "去项目查看",
          foot: "",
          ready: false,
          record: null,
          metric: null,
          metricNote: null,
          impact: "尾部截断",
          brief: `${p.name} · 建议拆分为按需规则或技能`,
          target: "project",
          asset: it.name,
          kind: "instruction",
          project: p.id,
          projects: [p.id],
        });
      }
    }
  }
  const secret = secretFinding();
  if (secret) list.push(secret);
  return list;
}

/** 明文密钥和内核一样：全部项目合成一条。 */
function secretFinding(): FindingExt | null {
  if (!state.secretFindingActive) return null;
  const hits = state.projects
    .filter((p) => p.registered)
    .flatMap((p) => p.items.filter((it) => it.hasPlaintextSecret).map((it) => ({ p, it })));
  const [first] = hits;
  if (!first) return null;
  const projects = [...new Set(hits.map(({ p }) => p.id))];
  const only = projects.length === 1 ? first.p.id : undefined;
  return {
    id: "secret:mcp",
    category: "secret",
    title: `${first.it.location} 发现 ${hits.length} 处明文密钥（STRIPE_API_KEY）`,
    status: "pending",
    intro: "由本机直接读取文件迁入 macOS 钥匙串并改为安全引用。",
    locations: hits.map(({ p, it }) => ({
      path: p.name,
      detail: `${it.location} · ${it.name}`,
      note: "明文风险",
      tone: "warn" as const,
    })),
    action: "迁入钥匙串",
    foot: "",
    ready: true,
    record: null,
    metric: null,
    metricNote: null,
    impact: "明文风险",
    brief: `${first.p.name} · 可一键安全迁入钥匙串`,
    target: "secret-migrate",
    kind: "mcp",
    project: only,
    projects,
  };
}

function projectPendingCount(project: FixtureProject): number {
  if (!project.registered) return 0;
  return computeFindings().filter((f) => f.projects?.includes(project.id)).length;
}

function buildEffectiveItem(
  project: FixtureProject,
  it: FixtureProjectItem,
  tool: ToolId,
): EffectiveItemExt {
  const enabled = isItemEffectivelyEnabled(it, tool);
  const resident = itemResidentForTool(it, tool);
  const usageArr = it.usage
    ? (Object.entries(it.usage).map(([t, triggers]) => ({
        tool: t as ToolId,
        toolName: t === "claude-code" ? "Claude Code" : t === "codex" ? "Codex" : "Antigravity",
        triggers,
      })) as EffectiveItemExt["toolUsage"])
    : [];

  let label = it.statusByAgent?.[tool] ?? it.statusText;
  if (tool === "antigravity" && it.agyNoProjectDisable && !it.enabled) {
    label = "默认按需加载 · 仅可在全局停用（其他工具已停用）";
  } else if (!enabled) {
    label = "已在本项目停用";
  }

  let stateVal = it.state;
  if (!enabled) {
    stateVal = null;
  } else if (it.isConflict) {
    stateVal = tool === "antigravity" ? "synced" : tool === "codex" ? null : "overridden";
    label =
      tool === "antigravity"
        ? `项目 ${it.conflictProjectVer} 生效（自动覆盖全局 ${it.conflictGlobalVer}）`
        : tool === "codex"
          ? `双份同时加载（${it.conflictGlobalVer} + ${it.conflictProjectVer}）`
          : `被全局 ${it.conflictGlobalVer} 覆盖（项目 ${it.conflictProjectVer} 未生效）`;
  }

  const counted =
    enabled &&
    it.kind !== "mcp" &&
    resident !== null &&
    resident > 0 &&
    it.ruleTrigger !== "invalid";

  const disable =
    it.scope === "global" && it.disableable
      ? {
          names: it.members ?? [it.name],
          active: !it.enabled,
          idle: !it.usage || Object.values(it.usage).every((v) => v === 0),
          unsupported:
            tool === "antigravity" && it.agyNoProjectDisable
              ? "Antigravity 不支持按项目单独关闭全局 MCP；如需关闭，请前往全局默认统一管理。"
              : null,
          note: it.touchesOutsideProject ? "停用全局 MCP 会同步修改项目外的 ~/.claude.json" : null,
        }
      : null;

  return {
    id: it.id,
    name: it.name,
    kind: it.kind,
    version: it.version,
    scope: it.scope,
    bundle: null,
    state: stateVal,
    label,
    resident,
    counted,
    location: it.location,
    linkTarget:
      project.mode === "link" && it.scope === "project" ? `~/.fangcun/library/${it.name}` : null,
    source: it.source,
    hasScripts: Boolean(it.update?.hasScripts),
    members: it.members ?? [],
    command: it.command ?? null,
    declared: it.isConflict
      ? [
          {
            scope: "project",
            location: `.agents/skills/${it.name} (${it.conflictProjectVer})`,
            effective: tool !== "claude-code",
          },
          {
            scope: "global",
            location: `~/.claude/skills & ~/.agents/skills (${it.conflictGlobalVer})`,
            effective: tool !== "antigravity",
          },
        ]
      : [{ scope: it.scope, location: it.reason, effective: enabled }],
    reason: it.reason,
    triggers: it.usage ? (it.usage[tool] ?? 0) : null,
    files: it.files,
    secrets: it.secrets ?? [],
    recent: [],
    drift: it.drift?.active
      ? {
          locked: it.drift.locked,
          summary: `改动 +${it.drift.add} −${it.drift.del} 行${it.drift.concurrentUpstream ? ` · 上游新版 ${it.drift.concurrentUpstream}` : ""}`,
          files: [
            {
              path: `.agents/skills/${it.name}/SKILL.md`,
              op: "modify",
              added: it.drift.add,
              removed: it.drift.del,
              script: false,
              binary: false,
              truncated: 0,
              lines: it.drift.diffLines,
            },
          ],
          shared: project.mode === "link",
          original: true,
          promoteBlocked: null,
          others: it.drift.sharedAffected,
        }
      : null,
    update: it.update?.active
      ? {
          from: it.update.from,
          to: it.update.to,
          scripts: it.update.hasScripts,
          files: [
            {
              path: it.update.scriptPath,
              op: "add",
              added: it.update.diffLines.length,
              removed: 0,
              script: true,
              binary: false,
              truncated: 0,
              lines: it.update.diffLines,
            },
          ],
          others: [
            {
              project: "/Users/dev/code/fangcun",
              name: "fangcun",
              note: "固定版本 · 本机软链",
            },
            {
              project: "/Users/dev/code/blog-site",
              name: "blog-site",
              note: "跟随 main · 本机软链",
              blocked: "local-changes",
            },
            {
              project: "/Users/dev/code/notes-kit",
              name: "notes-kit",
              note: "固定版本 · 拷入仓库",
              blocked: "bundle",
            },
            {
              project: "/Users/dev/code/agent-lab",
              name: "agent-lab",
              note: "跟随 main · 本机软链",
              blocked: "dev-mode",
            },
          ],
        }
      : null,
    overriddenBy: it.isConflict && tool === "claude-code" ? `${it.id}-global` : null,
    disable,
    ruleTrigger: it.ruleTrigger ?? null,
    ruleGlobs: it.ruleGlobs ?? null,
    truncated: Boolean(it.truncated && (tool === "codex" || tool === "antigravity")),
    aboveRoot: Boolean(it.aboveRoot),
    manualOnly: Boolean(tool === "antigravity" && it.agyManualOnly),
    lazy: Boolean(it.kind === "mcp" && tool === "antigravity"),
    toolUsage: usageArr,
    hasPlaintextSecret: Boolean(it.hasPlaintextSecret && state.secretFindingActive),
  };
}

/** 同名两份时内核给两行。全局那一行由项目那一行推出来。 */
function buildEffectiveItems(
  project: FixtureProject,
  it: FixtureProjectItem,
  tool: ToolId,
): EffectiveItemExt[] {
  const mine = buildEffectiveItem(project, it, tool);
  if (!it.isConflict) return [mine];
  // 三工具的覆盖顺序不同：Claude Code 全局生效，Antigravity 项目生效，Codex 两份都加载。
  const globalLoses = tool === "antigravity";
  const theirs: EffectiveItemExt = {
    ...mine,
    id: `${it.id}-global`,
    scope: "global",
    version: it.conflictGlobalVer ?? null,
    location: `~/.claude/skills/${it.name}`,
    linkTarget: null,
    state: globalLoses ? "overridden" : null,
    label: globalLoses ? "被项目层同名项覆盖" : "全局层加载",
    counted: !globalLoses && mine.counted,
    overriddenBy: globalLoses ? it.id : null,
    declared: [],
  };
  return [{ ...mine, counted: tool !== "claude-code" && mine.counted }, theirs];
}

/** 这一项在三个完整支持的工具里各放在哪。共享目录那几项，Codex 与 Antigravity 读同一处。 */
function globalDistribution(g: FixtureGlobalItem): GlobalRowExt["distribution"] {
  if (g.kind !== "skill") return [];
  return fixtureStore
    .tools()
    .filter((t) => t.support === "full")
    .map((t) => {
      const present = g.agents.includes(t.id);
      const path =
        g.sharedDir && t.id === "claude-code" ? `~/.claude/skills/${g.name}` : g.location;
      return {
        tool: t.id,
        toolName: t.name,
        path: present ? path : null,
        label: present ? "实体文件" : "未分发",
        present,
      };
    });
}

function registerPlan(
  plan: Omit<ChangePlanExt, "id" | "writesKeychain" | "irrevocable"> & {
    writesKeychain?: boolean;
    irrevocable?: boolean;
  },
  execute: PendingPlanAction["execute"],
): ChangePlanExt {
  const id = state.nextPlanId++;
  const full: ChangePlanExt = {
    id,
    writesKeychain: false,
    irrevocable: false,
    ...plan,
  };
  state.pendingPlans.set(id, { plan: full, execute });
  return full;
}

/** 示例里任何本机目录都有这几个技能：两个能加，一个名字不合规。 */
const LOCAL_DIR_SKILLS: LocalDirSkill[] = [
  {
    name: "release-notes",
    description: "按提交记录整理发布说明",
    path: "skills/release-notes",
    blocked: null,
  },
  {
    name: "sql-review",
    description: "检查 SQL 改动的索引与锁表风险",
    path: "skills/sql-review",
    blocked: null,
  },
  {
    name: "",
    description: null,
    path: "",
    blocked: "SKILL.md 里没有写 name，不能加入",
  },
];

export const fixtureStore = {
  tools(): ToolInfo[] {
    return [
      { id: "claude-code", name: "Claude Code", support: "full", detected: true },
      { id: "codex", name: "Codex", support: "full", detected: true },
      { id: "antigravity", name: "Antigravity", support: "full", detected: true },
      { id: "copilot", name: "Copilot CLI", support: "scan-only", detected: false },
      { id: "cursor", name: "Cursor", support: "scan-only", detected: false },
      { id: "gemini", name: "Gemini CLI", support: "scan-only", detected: false },
      { id: "opencode", name: "opencode", support: "scan-only", detected: false },
      { id: "trae", name: "Trae", support: "scan-only", detected: false },
      { id: "windsurf", name: "Windsurf", support: "scan-only", detected: false },
    ];
  },

  overview(): Overview {
    const reg = state.projects.filter((p) => p.registered);
    return {
      projects: reg.length,
      library: state.libraryRows.length,
      bundles: 0,
      global: state.globalItems.filter((g) => g.agents.includes("claude-code")).length,
      pending: computeFindings().length,
    };
  },

  projects(): ProjectSummaryExt[] {
    return state.projects
      .filter((p) => !p.ignored)
      .map((p) => {
        const pending = projectPendingCount(p);
        const hasSevere = p.items.some(
          (i) => i.truncated || (i.hasPlaintextSecret && state.secretFindingActive),
        );
        return {
          id: p.id,
          name: p.name,
          path: p.path,
          state: !p.registered
            ? null
            : pending === 0
              ? "synced"
              : hasSevere
                ? "script-changed"
                : "drifted",
          lastSeen: "今天",
          sessions: 12,
          tools: p.targets,
          registered: p.registered,
          missing: false,
          pending,
        };
      });
  },

  checkup(): CheckupReport {
    const findings = computeFindings();
    return {
      scannedAt: "刚刚",
      toolsScanned: 3,
      projectDirsScanned: state.projects.filter((p) => p.registered).length,
      sessionsRead: 42,
      assetsFound: state.libraryRows.length,
      duplicateCopies: 1,
      unknownSource: state.libraryRows.filter((r) => r.status === "unknown-source").length,
      findings,
      progress: { handled: 0, total: findings.length },
    };
  },

  effectiveContext(projectRoot: string, tool: ToolId): EffectiveContextExt {
    const p = state.projects.find((x) => x.id === projectRoot) ?? state.projects[0];
    if (!p) {
      throw { code: "not-found", message: "未找到项目" } satisfies ErrorPayload;
    }
    const items = p.items
      .filter((i) => i.agents.includes(tool))
      .flatMap((i) => buildEffectiveItems(p, i, tool))
      // 不受信任时内核把原因写在各项的说明里，没有单独的字段。
      .map((item) =>
        tool === "codex" && p.codexUntrusted && item.disable
          ? { ...item, disable: { ...item.disable, note: "项目没有标为受信任" } }
          : item,
      );

    let instructions = 0;
    let skills = 0;
    let mcpUnestimated = 0;
    for (const item of items) {
      if (!item.counted) {
        if (item.kind === "mcp" && (!item.disable?.active || tool === "antigravity")) {
          mcpUnestimated++;
        }
        continue;
      }
      if (item.kind === "instruction") instructions += item.resident ?? 0;
      if (item.kind === "skill") skills += item.resident ?? 0;
    }

    return {
      tool,
      projectName: p.name,
      projectPath: p.path,
      hasManifest: p.registered,
      mode: p.registered ? p.mode : null,
      targets: p.targets,
      budget: {
        limit: p.budget,
        instructions,
        skills,
        mcp: 0,
        mcpUnestimated,
      },
      items,
      observed: p.observed
        .filter((o) => o.agents.includes(tool))
        .map(({ agents: _, preview: __, ...rest }) => rest),
      observedMissing: [],
    };
  },

  globalOverview(tool: ToolId): GlobalOverviewExt {
    const visible = state.globalItems.filter((g) => g.agents.includes(tool));
    let instructions = 0;
    let skills = 0;
    let mcpUnestimated = 0;
    let skillCount = 0;
    let mcpCount = 0;
    let instCount = 0;

    for (const g of visible) {
      if (g.kind === "instruction") {
        instCount += g.count;
        instructions += g.resident ?? 0;
      } else if (g.kind === "skill") {
        skillCount += g.count;
        skills += g.resident ?? 0;
      } else {
        mcpCount += g.count;
        mcpUnestimated += g.count;
      }
    }

    const rows: GlobalRowExt[] = visible.map((g) => ({
      id: g.id,
      name: g.name,
      kind: g.kind,
      count: g.count,
      members: g.members,
      location: g.location,
      source: g.source,
      version: g.version,
      resident: g.resident,
      usedBy: g.kind === "instruction" ? null : g.usedBy.length,
      status: g.status,
      overridden: 0,
      conflicts: 0,
      hasScripts: false,
      command: g.kind === "mcp" ? g.source : null,
      usage: g.usedBy.map((proj) => ({
        name: proj,
        path: `~/code/${proj}`,
        mark: "used",
        triggers: 12,
      })),
      distribution: globalDistribution(g),
      summary: g.statusLabel,
      advice: "",
      actions: [],
      inLibrary: g.inLibrary,
      recent: [],
    }));

    return {
      tool,
      budget: {
        limit: 20000,
        instructions,
        skills,
        mcp: 0,
        mcpUnestimated,
      },
      projectTotal: state.projects.filter((p) => p.registered).length,
      hasUsage: true,
      kinds: { skill: skillCount, mcp: mcpCount, instruction: instCount },
      rarelyUsed: visible.filter((g) => g.status === "suggest-bundle").length,
      neverUsed: visible.filter((g) => g.status === "never-used").length,
      rows,
      otherTools: [],
    };
  },

  libraryOverview(): LibraryOverviewExt {
    return {
      projectTotal: state.projects.filter((p) => p.registered).length,
      kinds: {
        skill: state.libraryRows.filter((r) => r.kind === "skill").length,
        mcp: state.libraryRows.filter((r) => r.kind === "mcp").length,
        instruction: 0,
      },
      sources: [],
      multiVersion: state.libraryRows.filter((r) => r.versions.length > 1).length,
      drift: state.libraryRows.filter((r) => r.drift > 0).length,
      updatable: state.libraryRows.filter((r) => r.status === "updatable").length,
      unknown: state.libraryRows.filter((r) => r.status === "unknown-source").length,
      rows: state.libraryRows,
      projects: state.projects.filter((p) => p.registered).map((p) => p.name),
    };
  },

  activity(filter: RecordFilter): ActivityRecordExt[] {
    const matched = state.records.filter((r) => {
      if (filter.project && r.project !== filter.project) return false;
      if (filter.kind) {
        if (filter.kind === "upgrade" && r.kind !== "upgrade" && r.kind !== "updatable") {
          return false;
        }
        if (filter.kind !== "upgrade" && r.kind !== filter.kind) return false;
      }
      return true;
    });
    return matched.map(({ writesKeychain: _, ...record }) => record);
  },

  manifestView(projectRoot: string): ManifestView | null {
    const p = state.projects.find((x) => x.id === projectRoot);
    if (!p?.registered) return null;
    const skillLines = p.items
      .filter((i) => i.scope === "project" && i.kind === "skill")
      .map(
        (i) =>
          `${i.name} = { source = "${i.source ?? "local:unknown"}", ${i.policy?.policy === "track" ? `track = "${i.policy.value}"` : `pin = "${i.version ?? "latest"}"`} }`,
      )
      .join("\n");
    const disableSkills = p.items
      .filter((i) => i.scope === "global" && i.kind === "skill" && !i.enabled)
      .flatMap((i) => i.members ?? [i.name])
      .map((n) => `"${n}"`)
      .join(", ");
    const toml = [
      `# ${p.path}/fangcun.toml`,
      "[project]",
      `name = "${p.name}"`,
      `mode = "${p.mode}"`,
      `targets = [${p.targets.map((t) => `"${t}"`).join(", ")}]`,
      `budget = ${p.budget}`,
      "",
      "[skills]",
      skillLines || "# 暂无项目级技能",
      "",
      "[mcp]",
      'github = { command = "npx", args = ["-y", "@modelcontextprotocol/server-github"], env = { GITHUB_TOKEN = "secret:github-token" } }',
      "",
      "[disable]",
      `skills = [${disableSkills}]`,
    ].join("\n");

    return {
      files: [
        {
          name: "fangcun.toml",
          role: "项目清单",
          tag: "提交到 git",
          committed: true,
          exists: true,
          description: `${p.path}/fangcun.toml · 纯文本声明，提交进 Git`,
          sections: [],
          lines: toml.split("\n"),
        },
      ],
    };
  },

  history(projectRoot: string): HistoryEntry[] {
    return state.records
      .filter((r) => r.project === projectRoot && r.snapshot !== null)
      .map((r, idx) => ({
        snapshot: r.snapshot ?? 0,
        record: r.id,
        title: r.title,
        at: r.at,
        kind: r.kind,
        status: r.status,
        current: idx === 0,
      }));
  },

  suggestMode(projectRoot: string) {
    const p = state.projects.find((x) => x.id === projectRoot);
    const hasAgy = !p || p.targets.includes("antigravity");
    return {
      mode: (p?.committers ?? 1) > 1 || hasAgy ? ("vendor" as const) : ("link" as const),
      committers: p?.committers ?? 1,
    };
  },

  planSync(projectRoot: string, edits: ManifestEditExt[]): ChangePlanExt {
    assertWritable();
    const p = state.projects.find((x) => x.id === projectRoot);
    if (!p) throw { code: "not-found", message: "未找到项目" } satisfies ErrorPayload;

    const changes: ChangeExt[] = [{ op: "modify", path: "fangcun.toml", detail: "更新项目清单" }];
    const notes: ChangePlanExt["notes"] = [];
    const externalPaths: string[] = [];

    for (const edit of edits) {
      if (edit.op === "disable" || edit.op === "enable") {
        const enable = edit.op === "enable";
        const first = edit.names[0] ?? "";
        if (edit.kind === "skill") {
          changes.push({
            op: "modify",
            path: ".claude/settings.json",
            detail: `${enable ? "恢复" : "停用"} ${first}`,
          });
          if (p.targets.includes("codex")) {
            changes.push({
              op: "modify",
              path: ".codex/config.toml",
              detail: `${enable ? "恢复" : "停用"} ${first}`,
            });
          }
          if (p.targets.includes("antigravity")) {
            changes.push({
              op: "modify",
              path: ".agents/skills.json",
              detail: `${enable ? "移出" : "加入"} exclude 列表`,
            });
          }
        } else if (edit.kind === "mcp") {
          externalPaths.push("~/.claude.json");
          changes.push({
            op: "modify",
            path: "~/.claude.json",
            detail: `在 Claude Code 中仅本机${enable ? "恢复" : "停用"} ${first}`,
          });
          if (p.targets.includes("codex")) {
            changes.push({
              op: "modify",
              path: ".codex/config.toml",
              detail: `在 Codex 中${enable ? "恢复" : "停用"} ${first}（随 Git 提交）`,
            });
          }
          notes.push({
            tone: "warning",
            text: `${enable ? "恢复" : "停用"}全局 MCP「${first}」会修改项目目录外的 ~/.claude.json，请核对明细后写入。`,
          });
          if (!enable && p.targets.includes("antigravity")) {
            notes.push({
              tone: "warning",
              text: `Antigravity 不支持按项目停用全局 MCP，写入后「${first}」在 Antigravity 中仍会保持加载。`,
            });
          }
        }
      } else if (edit.op === "setBudget") {
        changes.push({
          op: "modify",
          path: "fangcun.toml",
          detail: `调整常驻预算为 ${edit.budget ?? 20000}`,
        });
      } else if (edit.op === "setMode") {
        changes.push({
          op: "modify",
          path: ".gitignore",
          detail: edit.mode === "link" ? "忽略本机软链目录" : "取消忽略以随仓库提交",
        });
      } else if (edit.op === "setTargets") {
        changes.push({
          op: "modify",
          path: "fangcun.toml",
          detail: `目标工具更新为 ${edit.targets.join(", ")}`,
        });
      } else if (edit.op === "remove") {
        changes.push({
          op: "remove",
          path: edit.kind === "mcp" ? ".mcp.json" : `.agents/skills/${edit.name}`,
          detail: `移除 ${edit.name}`,
        });
      } else if (edit.op === "upgrade") {
        changes.push({
          op: "modify",
          path: "fangcun.lock",
          detail: `升级 ${edit.asset} 至最新审阅版本`,
        });
        changes.push({
          op: "add",
          path: `.agents/skills/${edit.asset}/scripts/run-tests.sh`,
          detail: "写入已审阅脚本",
        });
      } else if (edit.op === "setVersion") {
        changes.push({
          op: "modify",
          path: "fangcun.toml",
          detail: `更新 ${edit.name} 版本策略`,
        });
      }
    }

    return registerPlan(
      {
        title: `写入 ${p.name} 的 ${edits.length} 项改动`,
        changes,
        notes,
        blocked: false,
        writesKeychain: false,
        irrevocable: false,
        externalPaths,
      },
      () => {
        const prevBudget = p.budget;
        const prevMode = p.mode;
        const prevTargets = [...p.targets];
        const prevItems = p.items.map((x) => ({
          id: x.id,
          enabled: x.enabled,
          version: x.version,
          statusText: x.statusText,
          state: x.state,
          policy: x.policy ? { ...x.policy } : null,
          updateActive: x.update?.active,
        }));
        const removedItems: FixtureProjectItem[] = [];

        const parts: string[] = [];
        for (const edit of edits) {
          if (edit.op === "disable" || edit.op === "enable") {
            const nextOn = edit.op === "enable";
            for (const it of p.items) {
              if (
                it.kind === edit.kind &&
                (edit.names.includes(it.name) || it.members?.some((m) => edit.names.includes(m)))
              ) {
                it.enabled = nextOn;
                parts.push(`${nextOn ? "恢复" : "停用"} ${it.name.split(" ")[0]}`);
              }
            }
          } else if (edit.op === "setBudget") {
            p.budget = edit.budget ?? 20000;
            parts.push(`预算改为 ${(p.budget / 1000).toFixed(1)}k`);
          } else if (edit.op === "setMode") {
            p.mode = edit.mode;
            parts.push(`切换为${edit.mode === "link" ? "链接本机库" : "拷入项目仓库"}`);
          } else if (edit.op === "setTargets") {
            p.targets = edit.targets;
            parts.push("更新目标工具");
          } else if (edit.op === "remove") {
            const idx = p.items.findIndex((i) => i.name === edit.name && i.kind === edit.kind);
            if (idx >= 0) {
              const [removed] = p.items.splice(idx, 1);
              if (removed) removedItems.push(removed);
              parts.push(`移除 ${edit.name}`);
            }
          } else if (edit.op === "upgrade") {
            const it = p.items.find((i) => i.name === edit.asset);
            if (it?.update) {
              it.update.active = false;
              it.version = it.update.to;
              it.statusText = `已升级至 ${it.update.to}`;
              it.state = "synced";
              parts.push(`升级 ${edit.asset} 至 ${it.update.to}`);
            }
          } else if (edit.op === "setVersion") {
            const it = p.items.find((i) => i.name === edit.name && i.kind === edit.kind);
            if (it) {
              it.policy = { policy: edit.policy.policy, value: edit.policy.value };
              parts.push(`更新 ${edit.name} 版本策略`);
            }
          }
        }

        return {
          project: p.id,
          projectLabel: p.name,
          title: `${p.name}：${parts.join("、") || "同步项目配置"}`,
          revert: () => {
            p.budget = prevBudget;
            p.mode = prevMode;
            p.targets = prevTargets;
            for (const rem of removedItems) p.items.push(rem);
            for (const snap of prevItems) {
              const target = p.items.find((x) => x.id === snap.id);
              if (target) {
                target.enabled = snap.enabled;
                target.version = snap.version;
                target.statusText = snap.statusText;
                target.state = snap.state;
                target.policy = snap.policy;
                if (target.update && snap.updateActive !== undefined) {
                  target.update.active = snap.updateActive;
                }
              }
            }
          },
        };
      },
    );
  },

  planInit(projectRoot: string, mode: SyncMode): ChangePlanExt {
    assertWritable();
    const existing = state.projects.find((p) => p.id === projectRoot);
    const name = existing?.name ?? projectRoot.split("/").pop() ?? "fresh-app";
    const path = existing?.path ?? projectRoot.replace(/^\/Users\/[^/]+/, "~");
    return registerPlan(
      {
        title: `接入项目 · ${name}`,
        changes: [
          { op: "add", path: `${path}/fangcun.toml`, detail: "生成项目清单" },
          { op: "add", path: `${path}/fangcun.lock`, detail: "生成版本锁" },
        ],
        notes: [],
        blocked: false,
      },
      () => {
        const wasExisting = Boolean(existing);
        if (existing) {
          existing.registered = true;
          existing.ignored = false;
          existing.mode = mode;
        } else {
          state.projects.unshift({
            id: projectRoot,
            name,
            path,
            registered: true,
            mode,
            committers: 1,
            targets: ["claude-code", "codex", "antigravity"],
            budget: 20000,
            items: [
              {
                id: `inst-${Date.now()}`,
                name: "AGENTS.md",
                kind: "instruction",
                scope: "project",
                agents: ["claude-code", "codex", "antigravity"],
                version: null,
                source: "项目根目录",
                resident: 800,
                enabled: true,
                disableable: false,
                files: ["AGENTS.md"],
                location: "AGENTS.md",
                statusText: "始终加载",
                state: "synced",
                reason: "项目根目录指令文件。",
              },
            ],
            observed: [],
          });
        }
        return {
          project: projectRoot,
          projectLabel: name,
          title: `接入项目 ${name}`,
          revert: () => {
            if (wasExisting && existing) existing.registered = false;
            else state.projects = state.projects.filter((x) => x.id !== projectRoot);
          },
        };
      },
    );
  },

  planUnregisterProject(projectRoot: string): ChangePlanExt {
    assertWritable();
    const p = state.projects.find((x) => x.id === projectRoot);
    if (!p) throw { code: "not-found", message: "未找到项目" } satisfies ErrorPayload;
    return registerPlan(
      {
        title: `将 ${p.name} 移出管理列表`,
        changes: [
          {
            op: "modify",
            path: "~/.fangcun/projects.toml",
            detail: "移出已接入列表并标记不再自动扫描提示",
          },
        ],
        notes: [],
        blocked: false,
      },
      () => {
        p.registered = false;
        p.ignored = true;
        return {
          project: p.id,
          projectLabel: p.name,
          title: `移出项目 ${p.name}`,
          revert: () => {
            p.registered = true;
            p.ignored = false;
          },
        };
      },
    );
  },

  planDrift(projectRoot: string, asset: string, choice: DriftChoice): ChangePlanExt {
    assertWritable();
    const p = state.projects.find((x) => x.id === projectRoot);
    const it = p?.items.find((i) => i.name === asset);
    if (!p || !it) throw { code: "not-found", message: "未找到修改项" } satisfies ErrorPayload;

    const irrevocable = choice === "promote";
    const changes: ChangeExt[] =
      choice === "promote"
        ? [
            {
              op: "modify",
              path: `~/code/luyao-skills/${asset}/SKILL.md`,
              detail: "在本地源仓库生成新提交 9c1f2a",
            },
            { op: "modify", path: "fangcun.lock", detail: "更新锁定提交至 9c1f2a" },
          ]
        : choice === "discard"
          ? [
              {
                op: "modify",
                path: `.agents/skills/${asset}/SKILL.md`,
                detail: `恢复为锁定版本 ${it.version ?? ""}`,
              },
            ]
          : [
              { op: "modify", path: "fangcun.toml", detail: "转为本项目专属文件，脱离上游跟随" },
              { op: "add", path: `.agents/skills/${asset}/SKILL.md`, detail: "保留本项目修改" },
            ];

    return registerPlan(
      {
        title:
          choice === "promote"
            ? `推送 ${asset} 本地修改回源仓库`
            : choice === "discard"
              ? `恢复 ${asset} 为锁定版本`
              : `将 ${asset} 转为本项目专属文件`,
        changes,
        notes: irrevocable
          ? [{ tone: "warning", text: "将在外部源仓库生成真实提交，无法通过方寸一键回滚。" }]
          : [],
        blocked: false,
        irrevocable,
      },
      () => {
        const prev = {
          version: it.version,
          statusText: it.statusText,
          state: it.state,
          active: it.drift?.active,
        };
        if (it.drift) it.drift.active = false;
        if (choice === "promote") {
          it.version = "9c1f2a";
          it.statusText = "已推送回源仓库 (9c1f2a)";
          it.state = "synced";
        } else if (choice === "discard") {
          it.statusText = `已恢复为锁定版 (${it.version})`;
          it.state = "synced";
        } else {
          it.statusText = "已转为本项目专属文件";
          it.state = "synced";
        }
        return {
          project: p.id,
          projectLabel: p.name,
          title:
            choice === "promote"
              ? `推送 ${asset} 修改回 ${it.source ?? "源仓库"}`
              : choice === "discard"
                ? `恢复 ${asset} 为锁定版本`
                : `将 ${asset} 转为项目专属文件`,
          irrevocableReason: irrevocable
            ? "外部源仓库提交不可一键撤销，请在源仓库回退。"
            : undefined,
          revertHint: irrevocable ? "git -C ~/code/luyao-skills revert 9c1f2a" : undefined,
          revert: irrevocable
            ? undefined
            : () => {
                it.version = prev.version;
                it.statusText = prev.statusText;
                it.state = prev.state;
                if (it.drift && prev.active !== undefined) it.drift.active = prev.active;
              },
        };
      },
    );
  },

  planAdopt(asset: string, globalOnly?: boolean): ChangePlanExt {
    assertWritable();
    const g = state.globalItems.find((x) => x.name === asset || x.members.includes(asset));
    const notes: ChangePlanExt["notes"] = g?.sharedDir
      ? [
          {
            tone: "warning",
            text: `该项位于 ${g.sharedDir}${asset}（由 ${(g.sharedTools ?? ["Codex", "Antigravity"]).join(" 与 ")} 共同读取）。纳入管理后仍保留在原路径，各工具照常加载。`,
          },
        ]
      : [];
    return registerPlan(
      {
        title: `备份「${asset}」纳入管理${globalOnly ? "（保留在全局）" : ""}`,
        changes: [
          { op: "add", path: `~/.fangcun/library/${asset}`, detail: "备份完整正本进本机技能库" },
          {
            op: "modify",
            path: `${g?.sharedDir ?? "~/.agents/skills/"}${asset}`,
            detail: "原目录换为指向本机技能库的受管软链",
          },
        ],
        notes,
        blocked: false,
      },
      () => {
        if (g) {
          g.inLibrary = true;
          g.statusLabel = "全部项目在用 · 已备份纳入管理";
        }
        for (const p of state.projects) {
          for (const it of p.items) {
            if (it.name === asset) {
              it.unadopted = false;
              it.statusText = "已备份纳入管理";
              it.state = "synced";
            }
          }
        }
        const lib = state.libraryRows.find((r) => r.name === asset);
        if (lib) {
          lib.adoptable = false;
          lib.store = `~/.fangcun/library/objects/${asset}`;
        }
        return {
          project: null,
          projectLabel: "全局层",
          title: `备份 ${asset} 纳入管理（保留全局）`,
          revert: () => {
            if (g) {
              g.inLibrary = false;
              g.statusLabel = "全部项目在用 · 未收录";
            }
            for (const p of state.projects) {
              for (const it of p.items) {
                if (it.name === asset) {
                  it.unadopted = true;
                  it.statusText = "未收录";
                  it.state = "unknown-source";
                }
              }
            }
          },
        };
      },
    );
  },

  planAdoptAndRemoveGlobal(scope: GlobalRemoveScope, items: GlobalItemRef[]): ChangePlanExt {
    assertWritable();
    const names = new Set(items.map((i) => i.name));
    const matched = state.globalItems.filter(
      (g) => names.has(g.name) || g.members.some((m) => names.has(m)),
    );
    const conflictMatches = state.projects.flatMap((p) =>
      p.items
        .filter((it) => Boolean(it.conflictGlobalVer) && names.has(it.name))
        .map((it) => ({ project: p, item: it })),
    );
    const hasShared =
      matched.some((g) => Boolean(g.sharedDir)) ||
      conflictMatches.some(({ item }) => item.files.some((f) => f.includes("~/.agents/skills")));
    const changes: ChangeExt[] = [];
    for (const g of matched) {
      if (!g.inLibrary) {
        changes.push({
          op: "add",
          path: `~/.fangcun/library/${g.name}`,
          detail: "先备份完整正本进技能库",
        });
      }
      changes.push({
        op: "remove",
        path: g.location,
        detail: scope.type === "all-full-tools" ? "从全部受支持工具全局层移出" : "从全局层移出",
      });
    }
    if (matched.length === 0 && conflictMatches.length > 0) {
      for (const name of names) {
        changes.push({
          op: "add",
          path: `~/.fangcun/library/${name}`,
          detail: "先备份完整正本进技能库",
        });
        changes.push({
          op: "remove",
          path: `~/.claude/skills/${name}`,
          detail: "移出全局旧版，让项目新版生效",
        });
      }
    }
    const itemCount = Math.max(matched.length, conflictMatches.length);
    return registerPlan(
      {
        title: `移出全局 · ${itemCount} 项`,
        changes,
        notes: hasShared
          ? [
              {
                tone: "warning",
                text: "共享目录警告：~/.agents/skills 同时被 Antigravity、Codex 直接读取。移出后，这些工具都将失去这些全局技能",
              },
            ]
          : [],
        blocked: false,
      },
      () => {
        const removedIds = new Set(matched.map((m) => m.id));
        const backupGlobal = [...state.globalItems];
        const prevConflicts = conflictMatches.map(({ item }) => ({
          item,
          conflictGlobalVer: item.conflictGlobalVer,
          state: item.state,
          statusText: item.statusText,
        }));
        state.globalItems = state.globalItems.filter((g) => !removedIds.has(g.id));
        if (removedIds.has("g-context7")) {
          for (const p of state.projects) {
            p.items = p.items.filter((i) => i.id !== "mcp-context7");
          }
        }
        for (const { item } of conflictMatches) {
          item.conflictGlobalVer = undefined;
          item.state = "synced";
          item.statusText = "已同步";
        }
        return {
          project: null,
          projectLabel: "全局层",
          title: `清理全局层 ${itemCount} 项`,
          revert: () => {
            state.globalItems = backupGlobal;
            for (const saved of prevConflicts) {
              saved.item.conflictGlobalVer = saved.conflictGlobalVer;
              saved.item.state = saved.state;
              saved.item.statusText = saved.statusText;
            }
          },
        };
      },
    );
  },

  planReleaseAll(): ChangePlanExt {
    assertWritable();
    if (state.released) {
      return registerPlan(
        { title: "换回实体文件", changes: [], notes: [], blocked: false },
        () => ({ project: null, projectLabel: "全局", title: "换回实体文件", revert: () => {} }),
      );
    }
    const title = "换回实体文件：全局层 1 处、evals_studio 1 处";
    return registerPlan(
      {
        title,
        changes: [
          {
            op: "modify",
            path: "~/.claude/skills/tdd",
            detail: "删掉指向资产库的软链，换回实体目录（1 个文件）",
          },
          { op: "add", path: "~/.claude/skills/tdd/SKILL.md", detail: "从资产库拷出" },
          {
            op: "modify",
            path: "evals_studio/.agents/skills/project-harness",
            detail: "删掉指向资产库的软链，换回实体目录（1 个文件）",
          },
          {
            op: "add",
            path: "evals_studio/.agents/skills/project-harness/SKILL.md",
            detail: "从资产库拷出",
          },
        ],
        notes: [],
        blocked: false,
      },
      () => {
        state.released = true;
        return {
          project: null,
          projectLabel: "全局",
          title,
          revert: () => {
            state.released = false;
          },
        };
      },
    );
  },

  planDemoteGlobal(assets: string[], targetProjects: string[]): ChangePlanExt {
    assertWritable();
    const g = state.globalItems.find(
      (x) => assets.includes(x.name) || x.members.some((m) => assets.includes(m)),
    );
    const count = g ? g.count : assets.length;
    const targetNames = targetProjects.map(
      (tp) => state.projects.find((p) => p.id === tp || p.name === tp)?.name ?? tp,
    );
    const changes: ChangeExt[] = [
      ...targetNames.map((tn) => ({
        op: "modify" as const,
        path: `${tn}/fangcun.toml`,
        detail: `完整加入全部 ${count} 项`,
      })),
      {
        op: "remove",
        path: g?.location ?? `~/.agents/skills/${assets[0] ?? ""}`,
        detail: `移出全局层（${count} 项）`,
      },
    ];
    const notes: ChangePlanExt["notes"] = [];
    if (g?.sharedDir || g?.externalWarning) {
      notes.push({
        tone: "warning",
        text: `共享目录警告：${(g.sharedDir ?? "~/.agents/skills").replace(/\/$/, "")} 同时被 Antigravity、Codex${g.externalWarning ? `、${g.externalWarning}` : ""} 直接读取。移出后，这些工具都将失去这些全局技能`,
      });
    }
    return registerPlan(
      {
        title: `将 ${g?.name ?? assets.join("、")} 移出全局，仅留给 ${targetNames.join("、")}`,
        changes,
        notes,
        blocked: false,
      },
      () => {
        const backupGlobal = [...state.globalItems];
        if (g) {
          state.globalItems = state.globalItems.filter((x) => x.id !== g.id);
        }
        for (const p of state.projects) {
          const isTarget = targetProjects.includes(p.id) || targetProjects.includes(p.name);
          const matchItem = p.items.find(
            (i) => assets.includes(i.name) || i.members?.some((m) => assets.includes(m)),
          );
          if (matchItem) {
            if (isTarget) {
              matchItem.scope = "project";
              matchItem.disableable = false;
              matchItem.statusText = `已转为本项目专属（${count} 项）`;
              matchItem.state = "synced";
            } else {
              p.items = p.items.filter((i) => i.id !== matchItem.id);
            }
          }
        }
        return {
          project: null,
          projectLabel: "全局层",
          title: `将 ${g?.name ?? `${count} 项`} 移出全局并写入 ${targetNames.join("、")}`,
          revert: () => {
            state.globalItems = backupGlobal;
          },
        };
      },
    );
  },

  planFinding(findingId: string): ChangePlanExt {
    assertWritable();
    if (findingId.startsWith("conflict:")) {
      const parts = findingId.split(":");
      const projId = parts[1] ?? "";
      const asset = parts[2] ?? "frontend-design";
      const p = state.projects.find((x) => x.id === projId);
      const it = p?.items.find((i) => i.name === asset);
      return registerPlan(
        {
          title: `解决 ${asset} 同名冲突`,
          changes: [
            { op: "remove", path: `~/.claude/skills/${asset}`, detail: "移出全局旧版" },
            { op: "modify", path: "blog-site/fangcun.toml", detail: "为在用项目保留原版" },
          ],
          notes: [],
          blocked: false,
        },
        () => {
          if (it) {
            it.isConflict = false;
            it.statusText = `已生效（${it.conflictProjectVer ?? it.version}）`;
            it.state = "synced";
          }
          return {
            project: p?.id ?? null,
            projectLabel: p?.name ?? "全局层",
            title: `解决 ${asset} 同名冲突`,
            revert: () => {
              if (it) {
                it.isConflict = true;
                it.state = "overridden";
              }
            },
          };
        },
      );
    }
    return this.planSecretMigrate(findingId, [
      { id: findingId, refName: "evals-stripe-api-key", overwrite: false },
    ]);
  },

  secretFindingStatus(findingId: string): SecretFindingItem[] {
    if (!state.secretFindingActive) return [];
    return [
      {
        id: findingId,
        projectRoot: "/Users/dev/code/evals_studio",
        projectName: "evals_studio",
        registered: true,
        file: ".mcp.json",
        server: "stripe",
        field: "env.STRIPE_API_KEY",
        tool: "claude-code",
        suggestedRef: "stripe-api-key",
        collision: state.secretFindingConflict,
        alreadyStoredSame: false,
        toolNote: "Claude Code 自动写入本机个人配置立即生效。",
      },
    ];
  },

  planSecretMigrate(_findingId: string, overrides: SecretMigrateOverride[]): ChangePlanExt {
    assertWritable();
    const first = overrides[0];
    const refName = first?.refName?.trim() || "evals-stripe-api-key";
    if (looksLikePlaintextSecret(refName)) {
      throw {
        code: "invalid-input",
        message: "钥匙串引用名不得包含明文密钥。",
      } satisfies ErrorPayload;
    }
    return registerPlan(
      {
        title: `迁入明文密钥至钥匙串（${refName}）`,
        changes: [
          { op: "modify", path: ".mcp.json", detail: `明文替换为 secret:${refName} 引用` },
          { op: "modify", path: "~/.claude.json", detail: "写入 Claude Code 本机个人配置" },
        ],
        notes: [
          {
            tone: "warning",
            text: "钥匙串条目不随文件回滚自动删除。",
          },
        ],
        blocked: false,
        writesKeychain: true,
      },
      () => {
        state.secretFindingActive = false;
        const p = state.projects.find((x) => x.id === "/Users/dev/code/evals_studio");
        const stripe = p?.items.find((i) => i.id === "mcp-stripe");
        if (stripe) {
          stripe.hasPlaintextSecret = false;
          stripe.statusText = `密钥已托管钥匙串 (${refName})`;
          stripe.state = "synced";
          stripe.secrets = [`STRIPE_API_KEY → 钥匙串 ${refName}`];
        }
        if (!state.secrets.some((s) => s.name === refName)) {
          state.secrets.push({
            name: refName,
            stored: true,
            usedBy: [
              {
                project: "/Users/dev/code/evals_studio",
                projectName: "evals_studio",
                server: "stripe",
                var: "STRIPE_API_KEY",
              },
            ],
          });
        }
        return {
          project: "/Users/dev/code/evals_studio",
          projectLabel: "evals_studio",
          title: `迁入 STRIPE_API_KEY 至钥匙串（${refName}）`,
          revert: () => {
            state.secretFindingActive = true;
            if (stripe) {
              stripe.hasPlaintextSecret = true;
              stripe.statusText = "发现明文密钥（STRIPE_API_KEY）";
              stripe.state = "script-changed";
            }
          },
        };
      },
    );
  },

  searchAssets(query: string, market: boolean): AssetHit[] {
    const q = query.trim().toLowerCase();
    const localHits: AssetHit[] = state.libraryRows
      .filter((r) => r.kind !== "instruction")
      .filter((r) => !q || r.name.toLowerCase().includes(q) || r.source.toLowerCase().includes(q))
      .map((r) => ({
        name: r.name,
        kind: r.kind,
        source: r.canBindSource ? null : r.source,
        origin: "library",
        add: r.canBindSource && r.kind === "skill" ? null : r.name,
        installs: null,
      }));
    if (!market) return localHits;
    const marketName = q
      ? q.includes("/")
        ? (q.split("/").pop() ?? "playwright-cli")
        : `${q}-cli`
      : "playwright-cli";
    return [
      {
        name: marketName,
        kind: "skill",
        source: q.startsWith("github:") ? q : "github:anthropics/skills",
        origin: "market",
        add: q.startsWith("github:") ? q : `github:anthropics/skills/${marketName}`,
        installs: 12400,
      },
    ];
  },

  planAdd(projectRoot: string, asset: string, kind?: AssetKind): ChangePlanExt {
    assertWritable();
    const p = state.projects.find((x) => x.id === projectRoot);
    const shortName = asset.includes("/") ? (asset.split("/").pop() ?? asset) : asset;
    return registerPlan(
      {
        title: p ? `安装 ${shortName} 到 ${p.name}` : `将 ${shortName} 存入本机技能库`,
        changes: p
          ? [
              { op: "modify", path: "fangcun.toml", detail: `加入 ${shortName}` },
              { op: "add", path: `.agents/skills/${shortName}`, detail: "同步技能文件" },
            ]
          : [{ op: "add", path: `~/.fangcun/library/${shortName}`, detail: "存入本机技能库" }],
        notes: [],
        blocked: false,
      },
      () => {
        if (p && !p.items.some((i) => i.name === shortName)) {
          p.items.push({
            id: `added-${Date.now()}`,
            name: shortName,
            kind: kind ?? "skill",
            scope: "project",
            agents: ["claude-code", "codex", "antigravity"],
            version: "v2.1.0",
            source: asset.includes(":") ? asset : "github:acme/skills",
            resident: 300,
            enabled: true,
            disableable: false,
            policy: { policy: "track", value: "main" },
            files: [`.agents/skills/${shortName}`, "fangcun.toml", "fangcun.lock"],
            location: `.agents/skills/${shortName}`,
            statusText: "已安装",
            state: "synced",
            reason: "刚安装进项目清单。",
          });
        }
        if (!state.libraryRows.some((r) => r.name === shortName)) {
          state.libraryRows.unshift({
            id: `lib-${Date.now()}`,
            name: shortName,
            kind: "skill",
            source: asset.includes(":") ? asset : "github:anthropics/skills",
            group: "github",
            status: "synced",
            drift: 0,
            usedBy: p ? 1 : 0,
            resident: 300,
            hasScripts: false,
            store: `~/.fangcun/library/objects/${shortName}`,
            summary: "新安装的技能",
            recent: [],
            adoptable: false,
            canBindSource: false,
            versions: [
              {
                label: "latest",
                hash: "latest",
                tag: "latest",
                note: "最新",
                users: p ? [{ name: p.name, path: p.id, mode: "链接本机库", drift: false }] : [],
              },
            ],
          });
        }
        return {
          project: p?.id ?? null,
          projectLabel: p?.name ?? "技能库",
          title: p ? `向 ${p.name} 安装 ${shortName}` : `存入技能库 ${shortName}`,
          revert: () => {
            if (p) p.items = p.items.filter((i) => i.name !== shortName);
          },
        };
      },
    );
  },

  planAddCustomMcp(projectRoot: string, mcp: CustomMcpInput): ChangePlanExt {
    assertWritable();
    if (
      looksLikePlaintextSecret(mcp.name) ||
      Object.values(mcp.env).some((v) => looksLikePlaintextSecret(v))
    ) {
      throw {
        code: "secret-rejected",
        message: "检测到疑似明文密钥，请改用钥匙串引用名并在本机终端安全存入。",
      } satisfies ErrorPayload;
    }
    const p = state.projects.find((x) => x.id === projectRoot);
    return registerPlan(
      {
        title: `新增自定义 MCP · ${mcp.name}`,
        changes: [
          { op: "modify", path: "fangcun.toml", detail: `声明 MCP 服务 ${mcp.name}` },
          { op: "modify", path: ".mcp.json", detail: `写入 ${mcp.name} 配置` },
        ],
        notes: [],
        blocked: false,
      },
      () => {
        if (p && !p.items.some((i) => i.name === mcp.name && i.kind === "mcp")) {
          p.items.push({
            id: `mcp-${Date.now()}`,
            name: mcp.name,
            kind: "mcp",
            scope: "project",
            agents: ["claude-code", "codex", "antigravity"],
            version: "mcp",
            source: "自定义 MCP",
            command: [mcp.command, ...mcp.args].join(" ").trim(),
            resident: null,
            enabled: true,
            disableable: false,
            files: [".mcp.json", "fangcun.toml"],
            location: ".mcp.json",
            statusText: "已安装 · 密钥引用托管",
            state: "synced",
            reason: "通过自定义 MCP 向导加入项目清单。",
          });
        }
        return {
          project: p?.id ?? null,
          projectLabel: p?.name ?? "技能库",
          title: `向 ${p?.name ?? "技能库"} 新增 MCP ${mcp.name}`,
          revert: () => {
            if (p) p.items = p.items.filter((i) => !(i.name === mcp.name && i.kind === "mcp"));
          },
        };
      },
    );
  },

  planRollbackRecord(recordId: string): ChangePlanExt {
    assertWritable();
    const rec = state.records.find((r) => r.id === recordId);
    if (!rec) throw { code: "not-found", message: "未找到历史记录" } satisfies ErrorPayload;
    if (rec.irrevocableReason) {
      return registerPlan(
        {
          title: `无法回滚 · ${rec.title}`,
          changes: [],
          notes: [{ tone: "danger", text: rec.irrevocableReason }],
          blocked: true,
          irrevocable: true,
        },
        () => ({ project: rec.project, projectLabel: rec.projectLabel, title: rec.title }),
      );
    }
    return registerPlan(
      {
        title: `回滚快照 #${rec.snapshot ?? rec.id}`,
        changes: rec.files.map((f) => ({
          op: "modify",
          path: f.path,
          detail: f.note ?? "恢复快照前内容",
        })),
        notes: rec.writesKeychain
          ? [
              {
                tone: "warning",
                text: "回滚仅恢复磁盘文件，不会自动删除已存入 macOS 钥匙串的密钥条目。",
              },
            ]
          : [],
        blocked: false,
        writesKeychain: Boolean(rec.writesKeychain),
      },
      () => {
        rec.status = "rolled-back";
        const fn = state.revertActions[rec.id];
        if (fn) fn();
        return {
          project: rec.project,
          projectLabel: rec.projectLabel,
          title: `回滚快照 #${rec.snapshot ?? rec.id}：${rec.title}`,
        };
      },
    );
  },

  applyPlan(plan: ChangePlanExt): Applied {
    assertWritable();
    const pending = state.pendingPlans.get(plan.id);
    if (!pending) {
      throw {
        code: "stale-plan",
        message: "配置文件已在外部被修改，请按最新配置重算。",
      } satisfies ErrorPayload;
    }
    state.pendingPlans.delete(plan.id);
    const result = pending.execute();
    const seq = state.nextRecordSeq++;
    const recId = `rec-${seq}`;
    if (result.revert) {
      state.revertActions[recId] = result.revert;
    }
    const newRecord: FixtureRecord = {
      id: recId,
      at: "刚刚",
      kind: plan.title.includes("回滚")
        ? "rollback"
        : plan.title.includes("升级") || plan.title.includes("推送")
          ? "upgrade"
          : "sync",
      title: result.title,
      project: result.project,
      projectLabel: result.projectLabel,
      trigger: "desktop",
      snapshot: seq,
      snapshots: result.irrevocableReason ? [] : [{ project: result.project, id: seq }],
      reverts: null,
      status: "applied",
      summary: result.title,
      files: plan.changes.map((c) => ({
        op: c.op,
        path: c.path,
        note: c.detail,
      })),
      command: null,
      output: null,
      writesKeychain: Boolean(plan.writesKeychain),
      irrevocableReason: result.irrevocableReason ?? null,
      revertHint: result.revertHint ?? null,
    };
    state.records.unshift(newRecord);
    return {
      record: recId,
      snapshots: [seq],
    };
  },

  secrets(): SecretInfo[] {
    return state.secrets;
  },

  localSources(): LocalSourceInfo[] {
    return state.localSources;
  },

  addLocalSource(name: string, dir: string): LocalSourceInfo {
    assertWritable();
    const item: LocalSourceInfo = { name, path: dir, exists: true };
    state.localSources.push(item);
    return item;
  },

  scanLocalDir(dir: string): LocalDirScan {
    const base = dir.replace(/\/+$/, "").split("/").pop() || "skills";
    const known = state.localSources.find((s) => s.path === dir);
    return {
      dir,
      source: known?.name ?? base,
      registered: known !== undefined,
      skills: LOCAL_DIR_SKILLS,
    };
  },

  planAddFromDir(projectRoot: string, dir: string, source: string, paths: string[]): ChangePlanExt {
    assertWritable();
    const p = state.projects.find((x) => x.id === projectRoot);
    const names = LOCAL_DIR_SKILLS.filter((s) => paths.includes(s.path)).map((s) => s.name);
    const known = state.localSources.some((s) => s.path === dir);
    return registerPlan(
      {
        title: `把 ${names.join("、")} 加进 ${p?.name ?? projectRoot}`,
        changes: [
          ...(known
            ? []
            : [
                {
                  op: "modify" as const,
                  path: "~/.fangcun/sources.toml",
                  detail: `记下本机来源 ${source}（${dir}）`,
                },
              ]),
          { op: "modify", path: "fangcun.toml", detail: `[skills] 加入 ${names.join("、")}` },
          { op: "modify", path: "fangcun.lock", detail: `锁定 ${names.length} 项` },
          ...names.map((name) => ({
            op: "add" as const,
            path: `.agents/skills/${name}`,
            detail: "同步技能文件",
          })),
        ],
        notes: [],
        blocked: false,
      },
      () => {
        if (!known) state.localSources.push({ name: source, path: dir, exists: true });
        for (const name of names) {
          if (!p || p.items.some((i) => i.name === name)) continue;
          p.items.push({
            id: `added-${name}`,
            name,
            kind: "skill",
            scope: "project",
            agents: ["claude-code", "codex", "antigravity"],
            version: null,
            source: `local:${source}`,
            resident: 300,
            enabled: true,
            disableable: false,
            policy: null,
            files: [`.agents/skills/${name}`, "fangcun.toml", "fangcun.lock"],
            location: `.agents/skills/${name}`,
            statusText: "已安装",
            state: "synced",
            reason: "刚安装进项目清单。",
          });
        }
        return {
          project: p?.id ?? null,
          projectLabel: p?.name ?? "本机技能库",
          title: `安装 ${names.join("、")}`,
        };
      },
    );
  },

  bindAssetSource(asset: string, _kind: AssetKind, source: string): null {
    assertWritable();
    const row = state.libraryRows.find((r) => r.name === asset);
    if (row) {
      row.source = source;
      row.group = source.startsWith("local:") ? "local" : "github";
      row.status = "synced";
      row.canBindSource = false;
      if (row.versions[0]) row.versions[0].note = "已绑定来源";
    }
    return null;
  },

  inspectObserved(path: string): ObservedInspection {
    for (const p of state.projects) {
      const hit = p.observed.find((o) => o.location === path);
      if (hit) {
        return { path, content: hit.preview, truncated: false, redactedCount: 0 };
      }
    }
    return {
      path,
      content: `// 只读脱敏预览：${path}\n// 未发现敏感明文字段`,
      truncated: false,
      redactedCount: 0,
    };
  },

  checkUpstream() {
    assertWritable();
    return { items: [], errors: [] };
  },

  settings(): SettingsForm {
    return state.settings;
  },

  saveSettings(form: SettingsForm): SettingsForm {
    state.settings = { ...form };
    return state.settings;
  },

  pickDirectory(): string | null {
    const unreg = state.projects.find((p) => !p.registered && !p.ignored);
    return unreg?.id ?? `/Users/dev/code/fresh-app-${Date.now().toString().slice(-3)}`;
  },
};
