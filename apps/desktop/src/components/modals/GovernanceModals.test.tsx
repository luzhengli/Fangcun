import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { MemoryRouter } from "react-router";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { IpcError } from "@/ipc/client";
import { kernel } from "@/ipc/commands";
import type { Change, ChangePlan, ProjectSummary, SettingsForm, ToolId } from "@/ipc/types";
import { globalOverview, globalRow } from "@/pages/shared/testData";
import { useDrafts } from "@/state/drafts";
import { type ActiveModalState, useModals } from "@/state/modals";
import { useToast } from "@/state/toast";
import { ModalHost } from "./ModalHost";

const SETTINGS: SettingsForm = {
  readOnly: false,
  snapshotDays: 30,
  snapshotKeep: 20,
  notifyDrift: false,
};

function project(name: string, extra: Partial<ProjectSummary> = {}): ProjectSummary {
  return {
    id: `/w/${name}`,
    name,
    path: `~/w/${name}`,
    state: null,
    lastSeen: null,
    sessions: 0,
    tools: ["claude-code"],
    registered: true,
    missing: false,
    pending: 0,
    ...extra,
  };
}

let nextId = 1;
function plan(changes: Change[], extra: Partial<ChangePlan> = {}): ChangePlan {
  return {
    id: nextId++,
    title: "计划",
    changes,
    notes: [],
    blocked: false,
    writesKeychain: false,
    irrevocable: false,
    externalPaths: [],
    ...extra,
  };
}

const change = (op: Change["op"], path: string, detail = ""): Change => ({ op, path, detail });

/** 某个工具的全局层：`tdd` 被这些项目用过。 */
function usedIn(tool: ToolId, users: string[]) {
  const usage = users.map((name) => ({
    name,
    path: `~/w/${name}`,
    mark: "used" as const,
    triggers: 1,
  }));
  return globalOverview(tool, [globalRow("tdd", { status: "suggest-bundle", usage })]);
}

function open(modal: Exclude<ActiveModalState, null>) {
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  render(
    <QueryClientProvider client={client}>
      <MemoryRouter>
        <ModalHost />
      </MemoryRouter>
    </QueryClientProvider>,
  );
  act(() => useModals.getState().openModal(modal));
  return screen.findByRole("dialog");
}

const primary = (dialog: HTMLElement) =>
  dialog.querySelector("[data-dialog-primary]") as HTMLButtonElement;

beforeEach(() => {
  useModals.setState({ drawer: null, modal: null });
  useToast.setState({ toast: null, errors: [] });
  useDrafts.setState({ byProject: {} });
  vi.spyOn(kernel, "settings").mockResolvedValue(SETTINGS);
  vi.spyOn(kernel, "tools").mockResolvedValue([]);
  vi.spyOn(kernel, "globalOverview").mockImplementation(async (tool) => usedIn(tool, []));
  vi.spyOn(kernel, "projects").mockResolvedValue([]);
  vi.spyOn(kernel, "unregisteredTargets").mockResolvedValue([]);
  vi.spyOn(kernel, "localSources").mockResolvedValue([]);
  vi.spyOn(kernel, "applyPlan").mockResolvedValue({ record: "rec-9", snapshots: [12] });
});

afterEach(() => {
  vi.restoreAllMocks();
});

describe("下沉到在用项目（D-43、J-03）", () => {
  const demote = { kind: "demote" as const, assets: ["tdd"], title: "tdd" };

  function three() {
    vi.spyOn(kernel, "globalOverview").mockImplementation(async (tool) =>
      usedIn(tool, ["alpha", "beta"]),
    );
    vi.spyOn(kernel, "projects").mockResolvedValue([
      project("alpha"),
      project("beta", { registered: false }),
      project("gamma"),
    ]);
    vi.spyOn(kernel, "unregisteredTargets").mockImplementation(async (targets) =>
      targets.filter((t) => t === "/w/beta"),
    );
    return vi
      .spyOn(kernel, "planDemoteGlobal")
      .mockImplementation(async (_a, roots) =>
        plan(roots.map((r) => change("modify", `${r}/fangcun.toml`, "加入 tdd"))),
      );
  }

  it("没接入的项目进不了下沉计划，单列说明并给「先接入」", async () => {
    const planDemote = three();
    const dialog = await open(demote);
    await within(dialog).findByText("/w/alpha/fangcun.toml");

    expect(planDemote).toHaveBeenCalledTimes(1);
    expect(planDemote).toHaveBeenCalledWith(["tdd"], ["/w/alpha"]);
    expect(within(dialog).getByRole("checkbox", { name: /alpha/ })).toBeChecked();
    expect(within(dialog).getByRole("checkbox", { name: /gamma/ })).not.toBeChecked();
    expect(within(dialog).queryByRole("checkbox", { name: /beta/ })).not.toBeInTheDocument();
    expect(within(dialog).getByText(/没接入方寸/)).toBeInTheDocument();

    fireEvent.click(within(dialog).getByRole("button", { name: "先接入 beta" }));
    expect(useModals.getState().modal).toMatchObject({ kind: "onboard", projectRoot: "/w/beta" });
  });

  it("勾选变了就重出计划，应用的是屏幕上那一份；一个都不勾时不能点", async () => {
    const planDemote = three();
    const apply = vi.spyOn(kernel, "applyPlan");
    const dialog = await open(demote);
    await within(dialog).findByText("/w/alpha/fangcun.toml");

    fireEvent.click(within(dialog).getByRole("checkbox", { name: /gamma/ }));
    await within(dialog).findByText("/w/gamma/fangcun.toml");
    expect(planDemote).toHaveBeenLastCalledWith(["tdd"], ["/w/alpha", "/w/gamma"]);
    await waitFor(() => expect(primary(dialog)).toBeEnabled());
    fireEvent.click(primary(dialog));
    await waitFor(() => expect(apply).toHaveBeenCalledTimes(1));
    expect(apply.mock.calls[0]?.[0].changes).toHaveLength(2);
    await waitFor(() => expect(useToast.getState().toast?.message).toMatch(/快照 #12/));
  });

  it("全部取消勾选后不出计划，按钮禁用并写原因", async () => {
    three();
    const dialog = await open(demote);
    await within(dialog).findByText("/w/alpha/fangcun.toml");
    fireEvent.click(within(dialog).getByRole("checkbox", { name: /alpha/ }));
    expect(primary(dialog)).toBeDisabled();
    expect(within(dialog).getByText("至少勾选一个项目")).toBeInTheDocument();
    expect(within(dialog).queryByText("/w/alpha/fangcun.toml")).not.toBeInTheDocument();
  });

  it("项目列表读取失败时写原因，不出计划", async () => {
    vi.spyOn(kernel, "projects").mockRejectedValue(new Error("登记表读不了"));
    const planDemote = vi.spyOn(kernel, "planDemoteGlobal");
    const dialog = await open(demote);
    expect(await within(dialog).findByText(/登记表读不了/)).toBeInTheDocument();
    expect(primary(dialog)).toBeDisabled();
    expect(planDemote).not.toHaveBeenCalled();
  });

  it("一个已接入的项目都没有时写结论", async () => {
    const planDemote = vi.spyOn(kernel, "planDemoteGlobal");
    const dialog = await open(demote);
    expect(await within(dialog).findByText("还没有已接入的项目")).toBeInTheDocument();
    expect(planDemote).not.toHaveBeenCalled();
  });

  it("出计划失败时写内核原因", async () => {
    three();
    vi.spyOn(kernel, "planDemoteGlobal").mockRejectedValue(
      new IpcError({ code: "source", message: "以下资产尚未绑定来源：tdd" }),
    );
    const dialog = await open(demote);
    expect(await within(dialog).findByText(/以下资产尚未绑定来源/)).toBeInTheDocument();
    expect(primary(dialog)).toBeDisabled();
  });

  it("共享目录提醒照内核给的那一条显示，界面不另补", async () => {
    three();
    vi.spyOn(kernel, "planDemoteGlobal").mockResolvedValue(
      plan([change("remove", "~/.agents/skills/tdd")], {
        notes: [{ tone: "warning", text: "共享目录警告：~/.agents/skills 同时被别的工具读取" }],
      }),
    );
    const dialog = await open(demote);
    await within(dialog).findByText("~/.agents/skills/tdd");
    expect(within(dialog).getAllByText(/共享目录/)).toHaveLength(1);
  });

  describe("移出全局影响所有工具：合并每个检测到的工具的使用记录", () => {
    function two(codex: () => Promise<ReturnType<typeof usedIn>>, claude: string[] = ["alpha"]) {
      vi.spyOn(kernel, "tools").mockResolvedValue([
        { id: "claude-code", name: "Claude Code", support: "full", detected: true },
        { id: "codex", name: "Codex", support: "full", detected: true },
        { id: "antigravity", name: "Antigravity", support: "full", detected: false },
      ]);
      vi.spyOn(kernel, "projects").mockResolvedValue([
        project("alpha"),
        project("beta"),
        project("gamma"),
      ]);
      const overview = vi
        .spyOn(kernel, "globalOverview")
        .mockImplementation(async (tool) => (tool === "codex" ? codex() : usedIn(tool, claude)));
      const planDemote = vi
        .spyOn(kernel, "planDemoteGlobal")
        .mockImplementation(async (_a, roots) =>
          plan(roots.map((r) => change("modify", `${r}/fangcun.toml`, "加入 tdd"))),
        );
      return { overview, planDemote };
    }
    const checkbox = (dialog: HTMLElement, name: string) =>
      within(dialog).getByRole("checkbox", { name: new RegExp(name) });

    it("默认勾选合并后的名单，没检测到的工具不读", async () => {
      const { overview, planDemote } = two(async () => usedIn("codex", ["alpha", "beta"]));
      const dialog = await open(demote);
      await within(dialog).findByText("/w/beta/fangcun.toml");
      expect(planDemote.mock.calls).toEqual([[["tdd"], ["/w/alpha", "/w/beta"]]]);
      expect(dialog).toHaveTextContent("按 Claude Code、Codex 的记录合起来判断");
      expect(checkbox(dialog, "gamma")).not.toBeChecked();
      expect(overview).not.toHaveBeenCalledWith("antigravity");
    });

    it("有工具的记录读不到：写明并禁止下沉，重试读到后放开", async () => {
      let fail = true;
      const { planDemote } = two(async () => {
        if (fail) throw new IpcError({ code: "io", message: "扫描失败" });
        return usedIn("codex", ["beta"]);
      });
      const dialog = await open(demote);
      const alert = await within(dialog).findByRole("alert");
      expect(alert).toHaveTextContent("读不到 Codex 的使用记录（扫描失败）");
      expect(primary(dialog)).toBeDisabled();
      expect(within(dialog).getByText("有工具的使用记录读不到，不能移出全局")).toBeInTheDocument();
      expect(planDemote).not.toHaveBeenCalled();

      fail = false;
      fireEvent.click(within(alert).getByRole("button", { name: "重试" }));
      await within(dialog).findByText("/w/beta/fangcun.toml");
      expect(planDemote.mock.calls).toEqual([[["tdd"], ["/w/alpha", "/w/beta"]]]);
      await waitFor(() => expect(primary(dialog)).toBeEnabled());
    });

    it("某个工具没有使用记录时写明名单不含它", async () => {
      two(async () => ({ ...usedIn("codex", []), hasUsage: false }));
      const dialog = await open(demote);
      expect(await within(dialog).findByText(/Codex 没有近 30 天的使用记录/)).toBeInTheDocument();
    });

    it("人改过的勾选不被后到的记录冲掉，没改过的跟着名单走", async () => {
      let arrive: () => void = () => {};
      const { planDemote } = two(
        () =>
          new Promise((resolve) => {
            arrive = () => resolve(usedIn("codex", ["alpha", "beta"]));
          }),
      );
      const dialog = await open(demote);
      await waitFor(() => expect(checkbox(dialog, "alpha")).toBeChecked());
      fireEvent.click(checkbox(dialog, "alpha"));
      fireEvent.click(checkbox(dialog, "gamma"));
      expect(within(dialog).getByText("使用记录还没读到")).toBeInTheDocument();
      expect(planDemote).not.toHaveBeenCalled();

      await act(async () => arrive());
      await within(dialog).findByText("/w/beta/fangcun.toml");
      expect(checkbox(dialog, "alpha")).not.toBeChecked();
      expect(checkbox(dialog, "beta")).toBeChecked();
      expect(checkbox(dialog, "gamma")).toBeChecked();
      expect(planDemote.mock.calls).toEqual([[["tdd"], ["/w/beta", "/w/gamma"]]]);
    });

    it("下沉 MCP 服务时按 MCP 行的记录勾选", async () => {
      vi.spyOn(kernel, "projects").mockResolvedValue([project("alpha"), project("beta")]);
      vi.spyOn(kernel, "globalOverview").mockImplementation(async (tool) =>
        globalOverview(tool, [
          globalRow("github", {
            kind: "mcp",
            usage: [{ name: "beta", path: "~/w/beta", mark: "used", triggers: 1 }],
          }),
        ]),
      );
      const planDemote = vi.spyOn(kernel, "planDemoteGlobal").mockResolvedValue(plan([]));
      await open({ kind: "demote", assets: ["github"], title: "github" });
      await waitFor(() => expect(planDemote).toHaveBeenCalledWith(["github"], ["/w/beta"]));
    });
  });
});

describe("收录到资产库（C-3）", () => {
  const mcpPlan = () =>
    plan(
      [
        change("add", "~/.fangcun/library/objects/ab12", "备份 MCP github@ab12 进本机技能库"),
        change("add", "钥匙串 · fangcun / github-token", "存入 · 值不记录"),
      ],
      {
        title: "收录 MCP github：1 处配置归并为 1 份正本",
        writesKeychain: true,
        notes: [{ tone: "info", text: "应用后将存入本机技能库：github。工具的配置原样不动" }],
      },
    );

  it("MCP 不说换成软链", async () => {
    vi.spyOn(kernel, "planAdopt").mockImplementation(async () => mcpPlan());
    const dialog = await open({
      kind: "backup-keep",
      asset: "github",
      location: "~/.claude.json",
      assetKind: "mcp",
    });
    await within(dialog).findByText("钥匙串 · fangcun / github-token");
    expect(within(dialog).getByText("收录 github 到资产库")).toBeInTheDocument();
    expect(dialog).not.toHaveTextContent("软链");
    expect(dialog).toHaveTextContent("配置文件里原来的明文还在");
    expect(dialog).toHaveTextContent("工具的配置原样不动");
  });

  it("从收件箱按发现收录的 MCP 按发现带的类型判断，也不说换成软链", async () => {
    vi.spyOn(kernel, "planFinding").mockImplementation(async () => mcpPlan());
    const dialog = await open({
      kind: "backup-keep",
      asset: "github",
      location: "",
      findingId: "duplicate:github",
      assetKind: "mcp",
    });
    await within(dialog).findByText("钥匙串 · fangcun / github-token");
    expect(dialog).not.toHaveTextContent("软链");
  });

  it("skill 计划里有软链时才说换成软链", async () => {
    vi.spyOn(kernel, "planAdopt").mockResolvedValue(
      plan([change("modify", "~/.claude/skills/tdd", "改为资产库软链，指向 tdd@ab12")]),
    );
    const dialog = await open({ kind: "backup-keep", asset: "tdd", location: "x" });
    await within(dialog).findByText("~/.claude/skills/tdd");
    expect(dialog).toHaveTextContent("换成指向资产库的软链");
  });

  it("保留实体文件的 skill 不说换成软链", async () => {
    vi.spyOn(kernel, "planAdoptInProject").mockResolvedValue(
      plan([change("add", "~/.fangcun/adopted.toml", "收录台账")]),
    );
    const dialog = await open({
      kind: "backup-keep",
      asset: "tdd",
      location: "x",
      projectRoot: "/w/alpha",
    });
    await within(dialog).findByText("~/.fangcun/adopted.toml");
    expect(dialog).not.toHaveTextContent("软链");
    expect(dialog).toHaveTextContent("原有文件保留在原位置");
    expect(kernel.planAdoptInProject).toHaveBeenCalledWith("tdd", "/w/alpha");
  });

  it("findingId 优先于 projectRoot", async () => {
    const finding = vi.spyOn(kernel, "planFinding").mockResolvedValue(plan([]));
    const inProject = vi.spyOn(kernel, "planAdoptInProject");
    const dialog = await open({
      kind: "backup-keep",
      asset: "tdd",
      location: "x",
      findingId: "duplicate:tdd",
      projectRoot: "/w/alpha",
    });
    await waitFor(() => expect(finding).toHaveBeenCalledWith("duplicate:tdd"));
    expect(inProject).not.toHaveBeenCalled();
    await within(dialog).findByText("没有要写入的内容");
    expect(primary(dialog)).toBeDisabled();
  });
});

describe("计划弹窗的统一流程", () => {
  const modeSwitch = {
    kind: "mode-switch" as const,
    projectRoot: "/w/alpha",
    projectName: "alpha",
    currentMode: "link" as const,
  };

  it("切换方式列内核计划，计算中不显示假清单，应用同一份", async () => {
    let release: (p: ChangePlan) => void = () => {};
    const planSync = vi.spyOn(kernel, "planSync").mockImplementation(
      () =>
        new Promise((resolve) => {
          release = resolve;
        }),
    );
    const apply = vi.spyOn(kernel, "applyPlan");
    const dialog = await open(modeSwitch);
    expect(await within(dialog).findByText("正在计算会改哪些文件")).toBeInTheDocument();
    expect(dialog).not.toHaveTextContent(".gitignore");
    expect(primary(dialog)).toBeDisabled();
    const real = plan([change("modify", ".claude/skills/tdd", "改为实体文件")]);
    await act(async () => release(real));
    expect(await within(dialog).findByText(".claude/skills/tdd")).toBeInTheDocument();
    expect(planSync).toHaveBeenCalledWith("/w/alpha", [{ op: "setMode", mode: "vendor" }]);
    fireEvent.click(primary(dialog));
    await waitFor(() => expect(apply).toHaveBeenCalledWith(real));
  });

  it("文件在预览之后变了：留在弹窗里重出计划，不自动应用", async () => {
    let n = 0;
    vi.spyOn(kernel, "planSync").mockImplementation(async () =>
      plan([change("modify", `v${++n}.toml`)]),
    );
    const apply = vi
      .spyOn(kernel, "applyPlan")
      .mockRejectedValueOnce(new IpcError({ code: "stale-plan", message: "过期" }));
    const dialog = await open(modeSwitch);
    await within(dialog).findByText("v1.toml");
    fireEvent.click(primary(dialog));
    expect(await within(dialog).findByText(/文件在预览之后变了/)).toBeInTheDocument();
    expect(await within(dialog).findByText("v2.toml")).toBeInTheDocument();
    expect(apply).toHaveBeenCalledTimes(1);
    expect(useModals.getState().modal).not.toBeNull();
  });

  it("写入失败留在弹窗里写原因，再点用新计划", async () => {
    vi.spyOn(kernel, "planSync").mockImplementation(async () => plan([change("modify", "a.toml")]));
    const apply = vi
      .spyOn(kernel, "applyPlan")
      .mockRejectedValueOnce(new IpcError({ code: "blocked", message: "文件被锁住" }));
    const dialog = await open(modeSwitch);
    await within(dialog).findByText("a.toml");
    fireEvent.click(primary(dialog));
    expect(await within(dialog).findByText(/文件被锁住。磁盘没有变化/)).toBeInTheDocument();
    await waitFor(() => expect(primary(dialog)).toBeEnabled());
    fireEvent.click(primary(dialog));
    await waitFor(() => expect(apply).toHaveBeenCalledTimes(2));
    expect(apply.mock.calls[1]?.[0].id).not.toBe(apply.mock.calls[0]?.[0].id);
  });

  it("计划不能应用时禁用并写原因", async () => {
    vi.spyOn(kernel, "planSync").mockResolvedValue(
      plan([], { blocked: true, notes: [{ tone: "warning", text: "清单有语法错误" }] }),
    );
    const dialog = await open(modeSwitch);
    expect(await within(dialog).findByText("清单有语法错误")).toBeInTheDocument();
    expect(primary(dialog)).toBeDisabled();
    expect(within(dialog).getByText(/当前变更不能写入/)).toBeInTheDocument();
  });

  it("不可撤销的计划写在按钮旁，成功提示不给撤销", async () => {
    vi.spyOn(kernel, "planSync").mockResolvedValue(
      plan([change("modify", "a.toml")], { irrevocable: true }),
    );
    const dialog = await open(modeSwitch);
    await within(dialog).findByText("a.toml");
    expect(dialog).toHaveTextContent("不能用快照撤销");
    fireEvent.click(primary(dialog));
    await waitFor(() => expect(useToast.getState().toast).not.toBeNull());
    expect(useToast.getState().toast?.actionLabel).toBeUndefined();
  });

  it("只读模式下不出计划，按钮禁用并写原因", async () => {
    vi.spyOn(kernel, "settings").mockResolvedValue({ ...SETTINGS, readOnly: true });
    const planSync = vi.spyOn(kernel, "planSync");
    const dialog = await open(modeSwitch);
    expect(await within(dialog).findByText("只读模式，不写入任何文件")).toBeInTheDocument();
    expect(primary(dialog)).toBeDisabled();
    expect(planSync).not.toHaveBeenCalled();
  });

  it("移除资产：清单来自内核，不用传进来的文件列表", async () => {
    const planSync = vi
      .spyOn(kernel, "planSync")
      .mockResolvedValue(plan([change("remove", ".claude/skills/tdd", "移除链接")]));
    const dialog = await open({
      kind: "remove-item",
      projectRoot: "/w/alpha",
      projectName: "alpha",
      assetKind: "skill",
      assetName: "tdd",
      files: ["假的/文件"],
    });
    expect(await within(dialog).findByText(".claude/skills/tdd")).toBeInTheDocument();
    expect(dialog).not.toHaveTextContent("假的/文件");
    expect(planSync).toHaveBeenCalledWith("/w/alpha", [
      { op: "remove", kind: "skill", name: "tdd" },
    ]);
  });

  it("取消接入写明不删项目文件，并列出内核计划", async () => {
    vi.spyOn(kernel, "planUnregisterProject").mockResolvedValue(
      plan([change("modify", "~/.fangcun/projects.toml", "从登记表移除")]),
    );
    const dialog = await open({
      kind: "unregister",
      projectRoot: "/w/alpha",
      projectName: "alpha",
      projectPath: "~/w/alpha",
    });
    expect(await within(dialog).findByText("~/.fangcun/projects.toml")).toBeInTheDocument();
    expect(dialog).toHaveTextContent("不删除项目目录里的任何文件");
  });

  it("移出全局：换范围重出计划，旧计划不能被应用", async () => {
    vi.spyOn(kernel, "planAdoptAndRemoveGlobal").mockImplementation(async (scope) =>
      plan([change("remove", scope.type === "single-tool" ? "one" : "every")]),
    );
    const apply = vi.spyOn(kernel, "applyPlan");
    const dialog = await open({
      kind: "global-remove",
      tool: "claude-code",
      items: [
        { kind: "skill", name: "tdd", members: ["tdd"], inLibrary: true, location: "~/x/tdd" },
      ],
    });
    await within(dialog).findByText("one");
    fireEvent.click(within(dialog).getByRole("radio", { name: /全部/ }));
    await within(dialog).findByText("every");
    expect(within(dialog).queryByText("one")).not.toBeInTheDocument();
    fireEvent.click(primary(dialog));
    await waitFor(() => expect(apply).toHaveBeenCalledTimes(1));
    expect(apply.mock.calls[0]?.[0].changes[0]?.path).toBe("every");
  });

  it("移出全局：内核已经提醒过共享，不再补第二条", async () => {
    vi.spyOn(kernel, "planAdoptAndRemoveGlobal").mockResolvedValue(
      plan([change("remove", "~/.agents/skills/tdd")], {
        notes: [{ tone: "warning", text: "此目录由两个工具共享，移出后都不再全局加载。" }],
      }),
    );
    const dialog = await open({
      kind: "global-remove",
      tool: "codex",
      items: [
        {
          kind: "skill",
          name: "tdd",
          members: ["tdd"],
          inLibrary: true,
          location: "~/.agents/skills/tdd",
        },
      ],
    });
    await within(dialog).findByText("~/.agents/skills/tdd");
    expect(within(dialog).getAllByText(/共享/)).toHaveLength(1);
  });

  it("预算：列出清单后写入；也能只加入待写入", async () => {
    const planSync = vi
      .spyOn(kernel, "planSync")
      .mockResolvedValue(plan([change("modify", "fangcun.toml", "常驻预算")]));
    const apply = vi.spyOn(kernel, "applyPlan");
    const budget = {
      kind: "budget" as const,
      projectRoot: "/w/alpha",
      projectName: "alpha",
      currentBudget: 20000,
    };
    const dialog = await open(budget);
    fireEvent.change(within(dialog).getByRole("spinbutton"), { target: { value: "12000" } });
    await within(dialog).findByText("fangcun.toml");
    expect(planSync).toHaveBeenLastCalledWith("/w/alpha", [{ op: "setBudget", budget: 12000 }]);
    expect(apply).not.toHaveBeenCalled();
    fireEvent.click(within(dialog).getByRole("button", { name: "加入待写入" }));
    expect(useDrafts.getState().byProject["/w/alpha"]?.budget).toBe(12000);
    expect(apply).not.toHaveBeenCalled();
  });

  it("预算：数值不合法时禁用并写原因", async () => {
    const planSync = vi.spyOn(kernel, "planSync");
    const dialog = await open({
      kind: "budget",
      projectRoot: "/w/alpha",
      projectName: "alpha",
      currentBudget: 20000,
    });
    fireEvent.change(within(dialog).getByRole("spinbutton"), { target: { value: "" } });
    planSync.mockClear();
    expect(primary(dialog)).toBeDisabled();
    expect(within(dialog).getByText("填一个不小于 2000 的整数")).toBeInTheDocument();
    expect(planSync).not.toHaveBeenCalled();
  });

  it("核对写入：过期后自动重出清单，再点才写", async () => {
    const planSync = vi
      .spyOn(kernel, "planSync")
      .mockResolvedValue(plan([change("modify", "新清单.toml")]));
    const apply = vi
      .spyOn(kernel, "applyPlan")
      .mockRejectedValueOnce(new IpcError({ code: "stale-plan", message: "过期" }));
    const dialog = await open({
      kind: "confirm-draft",
      projectRoot: "/w/alpha",
      projectName: "alpha",
      plan: plan([change("modify", "旧清单.toml")]),
      warnings: [],
      edits: [{ op: "setMode", mode: "link" }],
    });
    await within(dialog).findByText("旧清单.toml");
    fireEvent.click(primary(dialog));
    expect(await within(dialog).findByText("新清单.toml")).toBeInTheDocument();
    expect(within(dialog).getByText(/文件在预览之后变了/)).toBeInTheDocument();
    expect(within(dialog).queryByText("旧清单.toml")).not.toBeInTheDocument();
    expect(planSync).toHaveBeenCalledWith("/w/alpha", [{ op: "setMode", mode: "link" }]);
    expect(apply).toHaveBeenCalledTimes(1);
  });
});

describe("换回实体文件（V1-43）", () => {
  const releaseAll = { kind: "release-all" as const };
  const BODY = /把全局层和各项目里指向资产库 ~\/\.fangcun 的软链全部换成实体文件，内容不变/;
  const AGAIN = "换完后再在方寸里同步，使用本机软链的项目会重新变成软链。";
  const EMPTY = "全局层和各项目里没有指向资产库的软链，可以直接卸载应用。";

  const linked = (extra: Partial<ChangePlan> = {}) =>
    plan(
      [
        change("modify", "~/.claude/skills/tdd", "换回实体目录"),
        change("add", "alpha/.agents/skills/tdd/SKILL.md", "从资产库拷出"),
      ],
      extra,
    );

  it("列出计划里的路径，应用同一份计划，成功提示写可以卸载", async () => {
    const preview = linked();
    vi.spyOn(kernel, "planReleaseAll").mockResolvedValue(preview);
    const apply = vi.spyOn(kernel, "applyPlan");
    const dialog = await open(releaseAll);
    expect(await within(dialog).findByText("~/.claude/skills/tdd")).toBeInTheDocument();
    expect(within(dialog).getByText("alpha/.agents/skills/tdd/SKILL.md")).toBeInTheDocument();
    expect(within(dialog).getByRole("heading", { name: "把软链换回实体文件" })).toBeInTheDocument();
    expect(dialog).toHaveTextContent(BODY);
    expect(dialog).toHaveTextContent("这里不卸载应用，也不删 ~/.fangcun 和钥匙串条目。");
    expect(dialog).toHaveTextContent(AGAIN);
    expect(primary(dialog)).toHaveTextContent("换回实体文件");
    expect(apply).not.toHaveBeenCalled();

    fireEvent.click(primary(dialog));
    await waitFor(() => expect(apply).toHaveBeenCalledTimes(1));
    expect(apply.mock.calls[0]?.[0]).toBe(preview);
    await waitFor(() =>
      expect(useToast.getState().toast?.message).toBe(
        "✓ 已全部换回实体文件，现在可以卸载应用 · 快照 #12",
      ),
    );
    expect(useModals.getState().modal).toBeNull();
  });

  it("有没换回的位置：清单上面写出来，成功提示不说全部", async () => {
    const warning = "以下软链没有换回：~/x/tdd（不在写入范围里）";
    vi.spyOn(kernel, "planReleaseAll").mockResolvedValue(
      linked({ notes: [{ tone: "warning", text: warning }] }),
    );
    const dialog = await open(releaseAll);
    expect(await within(dialog).findByText(warning)).toBeInTheDocument();
    fireEvent.click(primary(dialog));
    await waitFor(() =>
      expect(useToast.getState().toast?.message).toBe(
        "✓ 已换回实体文件，清单提示里列出的几处没有换回 · 快照 #12",
      ),
    );
  });

  it("没有要换的：正文换成一句说明，主按钮不能点并写原因", async () => {
    vi.spyOn(kernel, "planReleaseAll").mockResolvedValue(plan([]));
    const apply = vi.spyOn(kernel, "applyPlan");
    const dialog = await open(releaseAll);
    expect(await within(dialog).findByText(EMPTY)).toBeInTheDocument();
    expect(dialog).not.toHaveTextContent(BODY);
    expect(dialog).not.toHaveTextContent(AGAIN);
    expect(primary(dialog)).toBeDisabled();
    expect(primary(dialog)).toHaveAccessibleDescription("没有要写入的内容");
    fireEvent.click(primary(dialog));
    expect(apply).not.toHaveBeenCalled();
  });

  it("出计划失败写原因，主按钮不能点", async () => {
    vi.spyOn(kernel, "planReleaseAll").mockRejectedValue(
      new IpcError({
        code: "blocked",
        message: "没有能换回的软链：~/x/tdd（资产库里的正本不在了）",
      }),
    );
    const dialog = await open(releaseAll);
    expect(await within(dialog).findByRole("alert")).toHaveTextContent(
      "没有能换回的软链：~/x/tdd（资产库里的正本不在了）",
    );
    expect(dialog).not.toHaveTextContent(EMPTY);
    expect(primary(dialog)).toBeDisabled();
  });
});

describe("回滚预览（C-2）", () => {
  const rollback = { kind: "rollback-preview" as const, recordId: "rec-1", title: "同步 3 处变更" };

  it("按新增、修改、删除分开列", async () => {
    vi.spyOn(kernel, "planRollbackRecord").mockResolvedValue(
      plan([
        change("add", "a/restored", "恢复文件"),
        change("modify", "b/kept", "还原成这次变更之前的内容"),
        change("remove", "c/gone", "移除链接"),
      ]),
    );
    const dialog = await open(rollback);
    expect(await within(dialog).findByText("新增 1 · 修改 1 · 删除 1")).toBeInTheDocument();
    const rows = within(dialog).getAllByRole("listitem");
    expect(rows[0]).toHaveTextContent("新增");
    expect(rows[1]).toHaveTextContent("修改");
    expect(rows[2]).toHaveTextContent("删除");
    expect(dialog).not.toHaveTextContent("个文件");
  });

  it("出计划失败写原因，不写「0 个文件」", async () => {
    vi.spyOn(kernel, "planRollbackRecord").mockRejectedValue(
      new IpcError({ code: "blocked", message: "快照 #3 已过期，备份已清理" }),
    );
    const dialog = await open(rollback);
    expect(await within(dialog).findByText(/快照 #3 已过期/)).toBeInTheDocument();
    expect(dialog).not.toHaveTextContent("0 个文件");
    expect(primary(dialog)).toBeDisabled();
  });

  it("有冲突时写先回滚哪一条，按钮禁用", async () => {
    vi.spyOn(kernel, "planRollbackRecord").mockResolvedValue(
      plan([change("modify", "a", "快照 #5 之后也改过这个文件")], {
        blocked: true,
        notes: [
          { tone: "warning", text: "1 个文件被后来的变更改过。先回滚「升级 tdd」（快照 #5）" },
        ],
      }),
    );
    const dialog = await open(rollback);
    expect(await within(dialog).findByText(/先回滚「升级 tdd」/)).toBeInTheDocument();
    expect(primary(dialog)).toBeDisabled();
  });

  it("确认后应用同一份计划，提示带预览撤销", async () => {
    const preview = plan([change("remove", "a")]);
    vi.spyOn(kernel, "planRollbackRecord").mockResolvedValue(preview);
    const apply = vi.spyOn(kernel, "applyPlan");
    const dialog = await open(rollback);
    await within(dialog).findByText("a");
    expect(apply).not.toHaveBeenCalled();
    fireEvent.click(primary(dialog));
    await waitFor(() => expect(apply).toHaveBeenCalledWith(preview));
    await waitFor(() => expect(useToast.getState().toast?.actionLabel).toBe("预览撤销"));
  });
});

describe("来源", () => {
  it("绑定来源默认空，空时禁用", async () => {
    const bind = vi.spyOn(kernel, "bindAssetSource").mockResolvedValue(null);
    const dialog = await open({ kind: "bind-source", asset: "tdd", assetKind: "skill" });
    const input = within(dialog).getByRole("textbox", { name: "来源地址" });
    expect(input).toHaveValue("");
    expect(primary(dialog)).toBeDisabled();
    fireEvent.change(input, { target: { value: "github:o/r" } });
    await waitFor(() => expect(primary(dialog)).toBeEnabled());
    fireEvent.click(primary(dialog));
    await waitFor(() => expect(bind).toHaveBeenCalledWith("tdd", "skill", "github:o/r"));
  });

  /** 「绑定来源」里的登记表单。 */
  async function openSourceForm() {
    const dialog = await open({ kind: "bind-source", asset: "tdd", assetKind: "skill" });
    fireEvent.click(within(dialog).getByRole("button", { name: "添加本地来源" }));
    return {
      dialog,
      dir: within(dialog).getByRole("textbox", { name: "目录" }),
      name: within(dialog).getByRole("textbox", { name: "名称" }),
      add: within(dialog).getByRole("button", { name: "添加来源" }),
    };
  }

  it("添加本地来源：列出已有、校验、登记", async () => {
    vi.spyOn(kernel, "localSources").mockResolvedValue([
      { name: "mine", path: "~/code/mine", exists: false },
    ]);
    const add = vi
      .spyOn(kernel, "addLocalSource")
      .mockResolvedValue({ name: "team", path: "~/code/team", exists: true });
    const form = await openSourceForm();
    expect(
      await within(form.dialog).findByRole("button", { name: "local:mine" }),
    ).toBeInTheDocument();

    fireEvent.change(form.dir, { target: { value: "~/code/team" } });
    fireEvent.change(form.name, { target: { value: "team" } });
    expect(form.add).toBeDisabled();
    expect(form.dialog).toHaveTextContent("填完整路径");
    fireEvent.change(form.dir, { target: { value: "/w/team" } });
    fireEvent.change(form.name, { target: { value: "mine" } });
    expect(form.dialog).toHaveTextContent("已有同名来源");
    fireEvent.change(form.name, { target: { value: "团队 库" } });
    expect(form.dialog).toHaveTextContent("只能用字母、数字");
    fireEvent.change(form.name, { target: { value: "team" } });
    await waitFor(() => expect(form.add).toBeEnabled());
    expect(add).not.toHaveBeenCalled();
    fireEvent.click(form.add);
    await waitFor(() => expect(add).toHaveBeenCalledWith("team", "/w/team"));
    await waitFor(() =>
      expect(within(form.dialog).getByRole("textbox", { name: "来源地址" })).toHaveValue(
        "local:team",
      ),
    );
  });

  it("添加本地来源：选目录框的标题写用途", async () => {
    const pick = vi.spyOn(kernel, "pickDirectory").mockResolvedValue("/w/team");
    const form = await openSourceForm();
    fireEvent.click(within(form.dialog).getByRole("button", { name: "选择目录…" }));
    await waitFor(() => expect(pick).toHaveBeenCalledWith("选择本地来源目录"));
  });

  it("添加本地来源：内核拒绝时写原因，弹窗不关", async () => {
    vi.spyOn(kernel, "addLocalSource").mockRejectedValue(
      new IpcError({ code: "source", message: "不能将系统目录添加为本地来源" }),
    );
    const form = await openSourceForm();
    fireEvent.change(form.dir, { target: { value: "/etc/x" } });
    fireEvent.change(form.name, { target: { value: "x" } });
    await waitFor(() => expect(form.add).toBeEnabled());
    fireEvent.click(form.add);
    expect(await within(form.dialog).findByText(/不能将系统目录/)).toBeInTheDocument();
    expect(useModals.getState().modal).toMatchObject({ kind: "bind-source" });
  });

  it("添加本地来源：列表读取失败时写原因，不能登记", async () => {
    vi.spyOn(kernel, "localSources").mockRejectedValue(new Error("sources.toml 解析失败"));
    const form = await openSourceForm();
    expect(await within(form.dialog).findByText(/sources.toml 解析失败/)).toBeInTheDocument();
    fireEvent.change(form.dir, { target: { value: "/w/team" } });
    fireEvent.change(form.name, { target: { value: "team" } });
    expect(form.add).toBeDisabled();
  });
});
