/** 项目页测试用的内核返回值构造器，字段与 `ipc/bindings` 一致。 */
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { render } from "@testing-library/react";
import { createMemoryRouter, RouterProvider } from "react-router";
import { vi } from "vitest";
import { routes } from "@/app/router";
import { kernel } from "@/ipc/commands";
import type {
  ChangePlan,
  CheckupReport,
  EffectiveContext,
  EffectiveItem,
  Finding,
  ManifestView,
  ProjectSummary,
  SettingsForm,
} from "@/ipc/types";
import { useDrafts } from "@/state/drafts";
import { useModals } from "@/state/modals";
import { useToast } from "@/state/toast";
import { useUi } from "@/state/ui";

export const ROOT = "/Users/dev/code/demo";

export function makeProject(patch: Partial<ProjectSummary> = {}): ProjectSummary {
  return {
    id: ROOT,
    name: "demo",
    path: "~/code/demo",
    state: "synced",
    lastSeen: null,
    sessions: 3,
    tools: ["claude-code"],
    registered: true,
    missing: false,
    pending: 0,
    ...patch,
  };
}

export function makeItem(
  patch: Partial<EffectiveItem> & Pick<EffectiveItem, "name">,
): EffectiveItem {
  const kind = patch.kind ?? "skill";
  const scope = patch.scope ?? "project";
  return {
    id: `${kind}:${patch.name}:${scope}`,
    kind,
    version: "c0ffee1",
    scope,
    bundle: null,
    state: null,
    label: "近 30 天触发 2 次",
    resident: kind === "mcp" ? null : 400,
    counted: true,
    location:
      kind === "mcp"
        ? `~/code/demo/.mcp.json · mcpServers.${patch.name}`
        : `~/skills/${patch.name}`,
    linkTarget: null,
    source: null,
    hasScripts: false,
    members: [],
    command: null,
    declared: [],
    reason: "Claude Code 在项目层读到它。",
    triggers: 2,
    toolUsage: [],
    files: [],
    secrets: [],
    recent: [],
    drift: null,
    update: null,
    overriddenBy: null,
    disable: null,
    ruleTrigger: null,
    ruleGlobs: null,
    truncated: false,
    aboveRoot: false,
    manualOnly: false,
    lazy: false,
    hasPlaintextSecret: false,
    ...patch,
  };
}

export function makeContext(
  items: EffectiveItem[],
  patch: Partial<EffectiveContext> = {},
): EffectiveContext {
  return {
    tool: "claude-code",
    projectName: "demo",
    projectPath: "~/code/demo",
    hasManifest: true,
    mode: "link",
    targets: ["claude-code"],
    budget: { limit: 20000, instructions: 0, skills: 0, mcp: 0, mcpUnestimated: 0 },
    items,
    observed: [],
    observedMissing: [],
    ...patch,
  };
}

export function makePlan(patch: Partial<ChangePlan> = {}): ChangePlan {
  return {
    id: 1,
    title: "改版本策略",
    changes: [{ op: "modify", path: "fangcun.toml", detail: "改版本策略", diff: null }],
    notes: [],
    blocked: false,
    writesKeychain: false,
    irrevocable: false,
    externalPaths: [],
    ...patch,
  };
}

/** 内核 `manifest_view` 的形状：三张文件卡，锁里写解析到的提交。 */
export function makeManifest(opts: {
  skill?: string;
  policy?: string;
  resolved?: string;
}): ManifestView {
  const name = opts.skill ?? "tdd";
  const file = {
    role: "",
    tag: "",
    committed: true,
    exists: true,
    description: "",
    lines: ["[project]"],
  };
  return {
    files: [
      {
        ...file,
        name: "fangcun.toml",
        sections: [
          {
            title: "Skills",
            headers: ["名称", "来源", "版本策略"],
            rows: [
              {
                cells: [name, "github:a/b", opts.policy ?? "默认分支最新"],
                mono: [true, true, false],
                note: null,
                warn: false,
              },
            ],
          },
        ],
      },
      {
        ...file,
        name: "fangcun.lock",
        sections: [
          {
            title: "已解析的版本",
            headers: ["资产", "解析到", "内容哈希"],
            rows: [
              {
                cells: [name, opts.resolved ?? "abc1234", "sha256:0000…0000"],
                mono: [true, true, true],
                note: null,
                warn: false,
              },
            ],
          },
        ],
      },
    ],
  };
}

export const SETTINGS: SettingsForm = {
  readOnly: false,
  snapshotDays: 30,
  snapshotKeep: 10,
  notifyDrift: false,
};

export function makeCheckup(findings: Finding[] = []): CheckupReport {
  return {
    scannedAt: "2026-12-24T00:00:00Z",
    toolsScanned: 1,
    projectDirsScanned: 1,
    sessionsRead: 0,
    assetsFound: 0,
    duplicateCopies: 0,
    unknownSource: 0,
    findings,
    progress: { handled: 0, total: findings.length },
  };
}

/** 挂上页面要用的查询。传 `null` 表示不挂，测试自己控制。 */
export function mockKernel(opts: {
  projects?: ProjectSummary[] | null;
  context?: EffectiveContext | null;
  settings?: Partial<SettingsForm>;
  /** 体检发现，「待处理」按它算。 */
  findings?: Finding[];
}) {
  const { projects = [makeProject()], context = makeContext([]) } = opts;
  if (projects) vi.spyOn(kernel, "projects").mockResolvedValue(projects);
  if (context) vi.spyOn(kernel, "effectiveContext").mockResolvedValue(context);
  vi.spyOn(kernel, "checkup").mockResolvedValue(makeCheckup(opts.findings));
  vi.spyOn(kernel, "settings").mockResolvedValue({ ...SETTINGS, ...opts.settings });
  vi.spyOn(kernel, "tools").mockResolvedValue([]);
  vi.spyOn(kernel, "recheckProject").mockResolvedValue([]);
}

export function resetStores() {
  useUi.setState({ theme: "light", tool: "claude-code", settingsOpen: false, paletteOpen: false });
  useDrafts.setState({ byProject: {} });
  useModals.setState({ drawer: null, modal: null });
  useToast.setState({ toast: null, errors: [] });
}

export function renderProject(path = "/projects") {
  const router = createMemoryRouter(routes, { initialEntries: [path] });
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  render(
    <QueryClientProvider client={client}>
      <RouterProvider router={router} />
    </QueryClientProvider>,
  );
  return { router, client };
}

export function row(name: string): HTMLElement {
  const el = document.querySelector(`[data-item-row="${name}"]`);
  if (!el) throw new Error(`没有 ${name} 这一行`);
  return el as HTMLElement;
}
