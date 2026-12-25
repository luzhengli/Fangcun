import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { MemoryRouter } from "react-router";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { IpcError } from "@/ipc/client";
import { kernel } from "@/ipc/commands";
import type { GlobalRow, LibraryRow, ToolId, ToolInfo } from "@/ipc/types";
import { useModals } from "@/state/modals";
import { useUi } from "@/state/ui";
import { SharedPage } from "./SharedPage";
import {
  DEMO,
  globalOverview,
  globalRow,
  libraryOverview,
  libraryRow,
  OTHER,
  project,
  SETTINGS,
} from "./testData";

function setup(global: GlobalRow[] = [], library: LibraryRow[] = []) {
  vi.spyOn(kernel, "tools").mockResolvedValue([]);
  vi.spyOn(kernel, "settings").mockResolvedValue(SETTINGS);
  vi.spyOn(kernel, "projects").mockResolvedValue([project(DEMO, "demo")]);
  return {
    global: vi
      .spyOn(kernel, "globalOverview")
      .mockImplementation(async (tool) => globalOverview(tool, global)),
    library: vi.spyOn(kernel, "libraryOverview").mockResolvedValue(libraryOverview(library)),
  };
}

function open(tab: "global" | "library" = "global") {
  useUi.setState({ sharedTab: tab, globalTool: "claude-code" });
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  render(
    <QueryClientProvider client={client}>
      <MemoryRouter initialEntries={["/shared"]}>
        <SharedPage />
      </MemoryRouter>
    </QueryClientProvider>,
  );
  return client;
}

const globalItem = async (name: string) => {
  await screen.findAllByText(name);
  return document.querySelector(`[data-global-row="${name}"]`) as HTMLElement;
};
const libraryItem = async (name: string, index = 0) => {
  await screen.findAllByText(name);
  return document.querySelectorAll(`[data-library-asset="${name}"]`)[index] as HTMLElement;
};
const modal = () => useModals.getState().modal;

beforeEach(() => {
  useModals.setState({ drawer: null, modal: null });
});
afterEach(() => {
  vi.restoreAllMocks();
});

describe("共享目录", () => {
  const at = (tool: ToolId, toolName: string, path: string) => ({
    tool,
    toolName,
    path,
    label: "实体文件",
    present: true,
  });
  const tool = (id: ToolId, name: string, detected: boolean): ToolInfo => ({
    id,
    name,
    support: detected ? "full" : "scan-only",
    detected,
  });

  it("本机几个工具读同一处的才标，写内核给的工具名和位置", async () => {
    setup([
      globalRow("wide", {
        location: "~/.agents/skills/wide",
        distribution: [
          at("claude-code", "Claude Code", "~/.claude/skills/wide"),
          at("codex", "Codex", "~/.agents/skills/wide"),
          at("antigravity", "Antigravity", "~/.agents/skills/wide"),
          at("cursor", "Cursor", "~/.agents/skills/wide"),
        ],
      }),
      globalRow("solo", {
        location: "~/.agents/skills/solo",
        distribution: [
          at("codex", "Codex", "~/.agents/skills/solo"),
          at("opencode", "opencode", "~/.agents/skills/solo"),
        ],
      }),
    ]);
    vi.spyOn(kernel, "tools").mockResolvedValue([
      tool("claude-code", "Claude Code", true),
      tool("codex", "Codex", true),
      tool("antigravity", "Antigravity", true),
      tool("cursor", "Cursor", false),
      tool("opencode", "opencode", false),
    ]);
    open();
    act(() => useUi.setState({ globalTool: "codex" }));
    const wide = await globalItem("wide");
    await waitFor(() => expect(wide).toHaveTextContent("共享目录"));
    fireEvent.click(within(wide).getByRole("button", { name: "查看共享目录联动说明" }));
    expect(
      await screen.findByText(/由 Codex、Antigravity 共同读取/, { exact: false }),
    ).toHaveTextContent("~/.agents/skills/wide");
    // 只有一个装了的工具读它：不算共享。
    expect(await globalItem("solo")).not.toHaveTextContent("共享目录");
  });
});

describe("全局与技能库：四种状态（J-05）", () => {
  it("读取中不下结论，不写 0", async () => {
    setup();
    vi.spyOn(kernel, "globalOverview").mockReturnValue(new Promise(() => {}));
    vi.spyOn(kernel, "libraryOverview").mockReturnValue(new Promise(() => {}));
    open();
    await act(async () => {});
    const panel = screen.getByRole("tabpanel");
    expect(panel).not.toHaveTextContent(/很干净|没有|还是空的/);
    for (const tab of screen.getAllByRole("tab")) expect(tab.textContent).not.toMatch(/\d/);
  });

  it("全局层读取失败写原因、带重试，页签计数写「—」", async () => {
    setup();
    const spy = vi
      .spyOn(kernel, "globalOverview")
      .mockRejectedValue(new IpcError({ code: "internal", message: "~/.claude.json 解析失败" }));
    open();
    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent("读取全局层失败：~/.claude.json 解析失败");
    expect(screen.getByRole("tabpanel")).not.toHaveTextContent(/很干净|没有资产/);
    expect(screen.getByRole("tab", { name: /全局默认/ })).toHaveTextContent("—");
    spy.mockResolvedValue(globalOverview("claude-code", [globalRow("pdf")]));
    fireEvent.click(within(alert).getByRole("button", { name: "重试" }));
    expect(await screen.findByText("pdf")).toBeInTheDocument();
  });

  it("技能库读取失败写原因、带重试", async () => {
    setup();
    vi.spyOn(kernel, "libraryOverview").mockRejectedValue(
      new IpcError({ code: "internal", message: "index.sqlite 打不开" }),
    );
    open("library");
    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent("读取技能库失败：index.sqlite 打不开");
    expect(screen.getByRole("tabpanel")).not.toHaveTextContent(/还是空的|没有资产/);
    expect(within(alert).getByRole("button", { name: "重试" })).toBeInTheDocument();
  });

  it("读到了、确实为空，才写没有", async () => {
    setup();
    open();
    expect(await screen.findByText("Claude Code 的全局层没有资产")).toBeInTheDocument();
  });

  it("筛选后为空给「清除筛选」", async () => {
    setup([globalRow("pdf")], [libraryRow("tdd")]);
    open();
    await globalItem("pdf");
    fireEvent.change(screen.getByLabelText("搜索全局技能与 MCP…"), { target: { value: "zzz" } });
    expect(screen.getByText("没有匹配「zzz」的全局项")).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "清除筛选" }));
    expect(screen.getByText("pdf")).toBeInTheDocument();
  });

  it("切换工具时不拿上一个工具的结果当这一个的", async () => {
    const spies = setup([globalRow("pdf")]);
    spies.global.mockImplementation((tool) =>
      tool === "claude-code"
        ? Promise.resolve(globalOverview(tool, [globalRow("pdf")]))
        : new Promise(() => {}),
    );
    open();
    await globalItem("pdf");
    act(() => useUi.getState().setGlobalTool("codex"));
    expect(screen.queryByText("pdf")).not.toBeInTheDocument();
    expect(screen.queryByText(/没有资产/)).not.toBeInTheDocument();
  });
});

describe("全局默认：动作", () => {
  it("MCP 的收录带 assetKind", async () => {
    setup([
      globalRow("github", {
        kind: "mcp",
        status: "most-projects",
        usedBy: 3,
        location: "~/.claude.json · mcpServers.github",
        command: "npx -y github-mcp",
        resident: null,
      }),
    ]);
    open();
    const row = await globalItem("github");
    fireEvent.click(within(row).getByRole("button", { name: "收录" }));
    expect(modal()).toMatchObject({ kind: "backup-keep", asset: "github", assetKind: "mcp" });
  });

  it("远程 MCP、内置、指令写原因，不能勾选", async () => {
    setup([
      globalRow("figma", { kind: "mcp", command: "https://mcp.figma.com/mcp", resident: null }),
      globalRow("imagegen", { source: "builtin:codex" }),
      globalRow("CLAUDE.md", {
        kind: "instruction",
        members: [],
        status: "always-loaded",
        usedBy: null,
      }),
    ]);
    open();
    for (const [name, reason] of [
      ["figma", "远程服务 · 不可移出"],
      ["imagegen", "工具内置 · 只读"],
      ["CLAUDE.md", "全局指令 · 常驻"],
    ] as const) {
      const row = await globalItem(name);
      expect(within(row).getByText(reason)).toBeInTheDocument();
      expect(within(row).getByRole("checkbox")).toBeDisabled();
      expect(within(row).getByRole("checkbox")).toHaveAttribute("title", reason);
      expect(within(row).queryByRole("button", { name: /移出|收录/ })).not.toBeInTheDocument();
    }
    // 指令文件不统计触发次数，不写「0 个项目」
    expect(await globalItem("CLAUDE.md")).not.toHaveTextContent("0 个项目");
  });

  it("没有使用数据的行不说从未使用，不给移出，也不能勾选", async () => {
    // 没有会话记录，说不出有没有用到。
    const status = "no-usage-data" as const;
    setup([
      globalRow("kept", { status, inLibrary: true, usedBy: null }),
      globalRow("loose", { status, inLibrary: false, usedBy: null }),
    ]);
    open();
    for (const name of ["kept", "loose"]) {
      const row = await globalItem(name);
      expect(within(row).queryByRole("button", { name: /移出/ })).not.toBeInTheDocument();
      expect(within(row).getByRole("checkbox")).toBeDisabled();
      expect(within(row).getByRole("checkbox")).toHaveAttribute(
        "title",
        "没有近 30 天的使用数据，不能判断该不该移出",
      );
      expect(row).not.toHaveTextContent("0 个项目");
      expect(row).not.toHaveTextContent("从未使用");
    }
    expect(screen.getByRole("button", { name: /选中未使用/ })).toBeDisabled();
  });

  it("来源未知、没有使用记录的行只建议收录，不写 0 个项目", async () => {
    const rows = [
      globalRow("orphan", { status: "unknown-source", source: null, usedBy: 0 }),
      globalRow("off", { status: "disabled", usedBy: null }),
    ];
    const spies = setup(rows);
    spies.global.mockImplementation(async (tool) => ({
      ...globalOverview(tool, rows),
      hasUsage: false,
    }));
    open();
    for (const name of ["orphan", "off"]) {
      const row = await globalItem(name);
      expect(within(row).getByRole("button", { name: "收录" })).toBeInTheDocument();
      expect(within(row).queryByRole("button", { name: /移出/ })).not.toBeInTheDocument();
      expect(row).not.toHaveTextContent("0 个项目");
    }
  });

  it("能不能写使用项目数看 hasUsage，不看行状态", async () => {
    setup([
      globalRow("shadowed", { status: "overridden" }),
      globalRow("orphan", { status: "unknown-source", source: null }),
      globalRow("off", { status: "disabled", usedBy: null }),
    ]);
    open();
    for (const name of ["shadowed", "orphan"]) {
      expect(await globalItem(name)).toHaveTextContent("近 30 天使用：0 个项目");
    }
    // 停用的项不统计使用项目数。
    expect(await globalItem("off")).not.toHaveTextContent("0 个项目");
  });

  it("从未使用的行照常写 0 个项目并给移出", async () => {
    setup([globalRow("pdf", { status: "never-used" })]);
    open();
    const row = await globalItem("pdf");
    expect(row).toHaveTextContent("近 30 天使用：0 个项目");
    expect(within(row).getByRole("button", { name: "收录并移出" })).toBeInTheDocument();
  });

  it("页头主按钮写「添加」", async () => {
    setup();
    open();
    const button = await screen.findByRole("button", { name: "添加" });
    await waitFor(() => expect(button).toBeEnabled());
    fireEvent.click(button);
    expect(modal()).toMatchObject({ kind: "add-asset" });
  });

  it("状态变成不能移出后，之前勾的不进移出清单", async () => {
    const spies = setup([globalRow("pdf", { inLibrary: true })]);
    open();
    fireEvent.click(within(await globalItem("pdf")).getByRole("checkbox"));
    expect(screen.getByRole("button", { name: "预览并移出 (1)" })).toBeInTheDocument();
    spies.global.mockResolvedValue(
      globalOverview("claude-code", [
        globalRow("pdf", { inLibrary: true, status: "every-project", usedBy: 1 }),
      ]),
    );
    act(() => useUi.getState().setGlobalTool("codex"));
    act(() => useUi.getState().setGlobalTool("claude-code"));
    await waitFor(() =>
      expect(screen.queryByRole("button", { name: /预览并移出/ })).not.toBeInTheDocument(),
    );
  });
});

describe("全局项的使用情况", () => {
  it("项目里有同名项（标记是 conflict）但触发过：写项目名，不写 0 个项目", async () => {
    setup([
      globalRow("pdf", {
        usage: [{ name: "demo", path: DEMO, mark: "conflict", triggers: 2 }],
      }),
    ]);
    open();
    const row = await globalItem("pdf");
    expect(row).toHaveTextContent("近 30 天使用：demo");
    expect(row).not.toHaveTextContent("0 个项目");
  });
});

describe("技能库：动作", () => {
  it("「添加到项目」带上这一项的名字", async () => {
    setup([], [libraryRow("project-harness"), libraryRow("tdd")]);
    open("library");
    const button = within(await libraryItem("tdd")).getByRole("button", { name: "添加到项目" });
    await waitFor(() => expect(button).toBeEnabled());
    fireEvent.click(button);
    expect(modal()).toMatchObject({ kind: "add-asset", asset: "tdd", defaultTab: "local" });
  });

  it("技能库页只有页头一个添加入口", async () => {
    setup([], [libraryRow("tdd")]);
    open("library");
    await libraryItem("tdd");
    expect(screen.queryByRole("button", { name: "添加本地来源" })).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "添加" })).toBeInTheDocument();
  });

  const unknownIn = (...paths: (string | null)[]) =>
    libraryRow("notes", {
      group: "unknown",
      status: "unknown-source",
      source: "扫描到的位置",
      adoptable: true,
      versions: paths.map((path, i) => ({
        label: `版本 ${i + 1}`,
        note: "未收录",
        tag: "unadopted",
        hash: `h${i}`,
        users: [
          {
            name: path === null ? "全部 1 个项目" : (path.split("/").pop() as string),
            path,
            mode: path === null ? "全局层" : "入库",
            drift: false,
          },
        ],
      })),
    });

  it("只在一个项目里的未收录项，收录时带上那个项目", async () => {
    setup([], [unknownIn(DEMO)]);
    open("library");
    const button = within(await libraryItem("notes")).getByRole("button", { name: "收录" });
    await waitFor(() => expect(button).toBeEnabled());
    fireEvent.click(button);
    expect(modal()).toMatchObject({ kind: "backup-keep", asset: "notes", projectRoot: DEMO });
  });

  it("在多个项目里的未收录项，先选项目才能收录", async () => {
    setup([], [unknownIn(DEMO, OTHER)]);
    vi.spyOn(kernel, "projects").mockResolvedValue([
      project(DEMO, "demo"),
      project(OTHER, "other"),
    ]);
    open("library");
    const card = await libraryItem("notes");
    const select = await within(card).findByRole("combobox", { name: "收录哪个项目里的 notes" });
    const button = within(card).getByRole("button", { name: "收录" });
    expect(button).toBeDisabled();
    expect(button).toHaveAttribute("title", "先选要收录哪个项目里的那一份");
    fireEvent.change(select, { target: { value: OTHER } });
    expect(button).toBeEnabled();
    fireEvent.click(button);
    expect(modal()).toMatchObject({ kind: "backup-keep", asset: "notes", projectRoot: OTHER });
  });

  it("全局层也有一份的未收录项，照旧收全局层的", async () => {
    setup([], [unknownIn(null, DEMO)]);
    open("library");
    const card = await libraryItem("notes");
    expect(within(card).queryByRole("combobox")).not.toBeInTheDocument();
    fireEvent.click(within(card).getByRole("button", { name: "收录" }));
    expect((modal() as { projectRoot?: string }).projectRoot).toBeUndefined();
  });

  it("收录带 assetKind；不能收录、不能添加的写原因", async () => {
    setup(
      [],
      [
        libraryRow("ctx", {
          kind: "mcp",
          source: "npx -y ctx",
          group: "unknown",
          status: "unknown-source",
          adoptable: true,
          resident: null,
        }),
        libraryRow("figma", {
          kind: "mcp",
          source: "https://mcp.figma.com/mcp",
          group: "unknown",
          status: "unknown-source",
          adoptBlocked: "远程地址型 MCP 暂不支持备份入本地技能库，请在全局默认视图直接管理",
        }),
        libraryRow("dup"),
        libraryRow("dup", { kind: "mcp", source: "npx -y dup", resident: null }),
        libraryRow("AGENTS.md", { kind: "instruction", group: "local" }),
      ],
    );
    open("library");
    fireEvent.click(within(await libraryItem("ctx")).getByRole("button", { name: "收录" }));
    expect(modal()).toMatchObject({ kind: "backup-keep", asset: "ctx", assetKind: "mcp" });
    expect(await libraryItem("figma")).toHaveTextContent("暂不支持备份入本地技能库");
    const instructions = await libraryItem("AGENTS.md", 0);
    expect(instructions).toHaveTextContent(/指令文件不能从这里加入项目/);
    expect(
      within(instructions).queryByRole("button", { name: "添加到项目" }),
    ).not.toBeInTheDocument();
    // 同名的 Skill 不再挡住 MCP：按类型加。
    const add = within(await libraryItem("dup", 1)).getByRole("button", { name: "添加到项目" });
    await waitFor(() => expect(add).toBeEnabled());
    fireEvent.click(add);
    expect(modal()).toMatchObject({ kind: "add-asset", asset: "dup", assetKind: "mcp" });
    expect(screen.queryByRole("button", { name: /纳入管理/ })).not.toBeInTheDocument();
  });
});

describe("只读与读取失败", () => {
  it("设置文件启动时没读出来、改好还没重启：写入按钮锁着并写原因", async () => {
    setup([globalRow("pdf")]);
    vi.spyOn(kernel, "settingsIssue").mockResolvedValue("解析 settings.toml 失败");
    open();
    await globalItem("pdf");
    const add = screen.getByRole("button", { name: "添加" });
    await waitFor(() =>
      expect(add.getAttribute("title")).toMatch(/退出方寸（⌘Q）再打开.*在设置里/),
    );
    expect(add).toBeDisabled();
  });

  const tab = (name: RegExp) => screen.getByRole("tab", { name });

  it("读过是空的、刷新失败：页签写「—」，不写 0", async () => {
    const spies = setup();
    const client = open();
    await waitFor(() => expect(tab(/技能库/)).toHaveTextContent("0"));
    spies.library.mockRejectedValue(new Error("index.sqlite 打不开"));
    await act(() => client.refetchQueries({ queryKey: ["library-overview"] }));
    await waitFor(() => expect(tab(/技能库/)).toHaveTextContent("—"));
    expect(tab(/技能库/)).not.toHaveTextContent("0");
  });

  it("有旧数据时刷新失败：留着数字并标出这次没读到", async () => {
    const spies = setup([], [libraryRow("pdf")]);
    const client = open();
    await waitFor(() => expect(tab(/技能库/)).toHaveTextContent("1"));
    spies.library.mockRejectedValue(new Error("index.sqlite 打不开"));
    await act(() => client.refetchQueries({ queryKey: ["library-overview"] }));
    expect(
      await within(tab(/技能库/)).findByRole("img", { name: "这次没读到" }),
    ).toBeInTheDocument();
    expect(tab(/技能库/)).toHaveTextContent("1");
  });
});

describe("技能库：种类", () => {
  it("指令文件标「指令」，不标成 Skill", async () => {
    setup([], [libraryRow("AGENTS.md", { kind: "instruction" })]);
    open("library");
    const item = await libraryItem("AGENTS.md");
    expect(within(item).getByText("指令")).toBeInTheDocument();
    expect(within(item).queryByText("Skill")).toBeNull();
  });
});
