import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { MemoryRouter } from "react-router";
import { afterEach, beforeEach, describe, expect, it, type MockInstance, vi } from "vitest";
import { IpcError } from "@/ipc/client";
import { kernel } from "@/ipc/commands";
import type {
  ChangePlanExt,
  GlobalOverviewExt,
  ProjectSummaryExt,
  ToolId,
  ToolInfo,
} from "@/ipc/types";
import { useUi } from "@/state/ui";
import { ConflictModal } from "./ConflictModal";

const PLAN: ChangePlanExt = {
  id: 1,
  title: "计划",
  changes: [{ op: "modify", path: "fangcun.toml", detail: "改内容" }],
  notes: [],
  blocked: false,
  writesKeychain: false,
  irrevocable: false,
  externalPaths: [],
};

const TOOLS: ToolInfo[] = [
  { id: "claude-code", name: "Claude Code", support: "full", detected: true },
  { id: "codex", name: "Codex", support: "full", detected: true },
  { id: "antigravity", name: "Antigravity", support: "full", detected: false },
];

const project = (name: string, extra: Partial<ProjectSummaryExt> = {}): ProjectSummaryExt => ({
  id: `/p/${name}`,
  name,
  path: `~/p/${name}`,
  state: null,
  lastSeen: null,
  sessions: 0,
  tools: [],
  registered: true,
  missing: false,
  pending: 0,
  ...extra,
});

/** 某个工具的全局层：`design` 被这些项目用过。 */
const overview = (tool: ToolId, users: string[], hasUsage = true) =>
  ({
    tool,
    hasUsage,
    rows: [
      {
        kind: "skill",
        name: "design",
        members: ["design"],
        count: 1,
        version: "v1",
        status: "same-name-conflict",
        usage: users.map((name) => ({ name, path: `~/p/${name}`, mark: "used", triggers: 1 })),
      },
    ],
  }) as unknown as GlobalOverviewExt;

function open(
  usage: Partial<Record<ToolId, string[] | Error>>,
  projects: ProjectSummaryExt[],
  hasUsage: Partial<Record<ToolId, boolean>> = {},
) {
  vi.spyOn(kernel, "globalOverview").mockImplementation(async (tool) => {
    const found = usage[tool] ?? [];
    if (found instanceof Error) throw found;
    return overview(tool, found, hasUsage[tool]);
  });
  vi.spyOn(kernel, "projects").mockResolvedValue(projects);
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  render(
    <QueryClientProvider client={client}>
      <MemoryRouter>
        <ConflictModal projectRoot="/p/demo" asset="design" itemName="design" onClose={vi.fn()} />
      </MemoryRouter>
    </QueryClientProvider>,
  );
}

const primary = () => document.querySelector("[data-dialog-primary]") as HTMLButtonElement;
const dialog = () => screen.getByRole("dialog");
let demote: MockInstance<typeof kernel.planDemoteGlobal>;
let adopt: MockInstance<typeof kernel.planAdoptAndRemoveGlobal>;

describe("同名冲突：移出全局会影响哪些项目", () => {
  beforeEach(() => {
    useUi.setState({ tool: "claude-code" });
    vi.spyOn(kernel, "settings").mockResolvedValue({
      readOnly: false,
      notifyDrift: false,
      snapshotDays: 30,
      snapshotKeep: 10,
    });
    vi.spyOn(kernel, "tools").mockResolvedValue(TOOLS);
    demote = vi.spyOn(kernel, "planDemoteGlobal").mockResolvedValue(PLAN);
    adopt = vi.spyOn(kernel, "planAdoptAndRemoveGlobal").mockResolvedValue(PLAN);
    vi.spyOn(kernel, "planSync").mockResolvedValue(PLAN);
  });
  afterEach(() => vi.restoreAllMocks());

  it("合并全部检测到的工具的使用记录，同一项目只写一次", async () => {
    open({ "claude-code": ["other"], codex: ["other", "third"] }, [
      project("demo"),
      project("other"),
      project("third"),
    ]);
    await waitFor(() => expect(demote).toHaveBeenCalled());
    expect(demote).toHaveBeenLastCalledWith(["design"], ["/p/other", "/p/third"]);
    expect(dialog()).toHaveTextContent("2 个已接入项目");
    expect(dialog()).toHaveTextContent("按 Claude Code、Codex 的记录合起来判断");
    expect(kernel.globalOverview).not.toHaveBeenCalledWith("antigravity");
  });

  it("有工具的记录读不到：写明并禁止移出，移除项目那一份照常", async () => {
    open({ "claude-code": ["other"], codex: new IpcError({ code: "io", message: "扫描失败" }) }, [
      project("demo"),
      project("other"),
    ]);
    expect(await screen.findByText(/读不到 Codex 的使用记录/)).toHaveTextContent("扫描失败");
    expect(primary()).toBeDisabled();
    expect(demote).not.toHaveBeenCalled();
    expect(adopt).not.toHaveBeenCalled();
    fireEvent.click(screen.getByRole("radio", { name: /移除本项目那一份/ }));
    await waitFor(() => expect(primary()).toBeEnabled());
  });

  it("目录已不存在的项目不写进清单，单独写明", async () => {
    open({ "claude-code": ["other", "gone"] }, [
      project("demo"),
      project("other"),
      project("gone", { missing: true }),
    ]);
    await waitFor(() => expect(demote).toHaveBeenCalled());
    expect(demote).toHaveBeenLastCalledWith(["design"], ["/p/other"]);
    expect(dialog()).toHaveTextContent("目录已不存在，不写入：gone（~/p/gone）");
    expect(dialog()).not.toHaveTextContent("没接入的项目不会写入");
  });

  it("在用的只有目录已不存在的项目时，直接收录并移出", async () => {
    open({ "claude-code": ["gone"] }, [project("demo"), project("gone", { missing: true })]);
    await waitFor(() => expect(adopt).toHaveBeenCalled());
    expect(demote).not.toHaveBeenCalled();
    await waitFor(() => expect(primary()).toBeEnabled());
  });

  it("某个工具没有使用记录时写明名单不含它", async () => {
    // 全局层的行全是同名冲突：行状态盖过了「没有使用数据」，只有内核给的 `hasUsage` 说得清。
    open({}, [project("demo")], { codex: false });
    expect(await screen.findByText(/Codex 没有近 30 天的使用记录/)).toBeInTheDocument();
    expect(dialog()).not.toHaveTextContent("Claude Code 没有近 30 天的使用记录");
  });
});
