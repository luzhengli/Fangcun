import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { kernel } from "@/ipc/commands";
import { useDrafts } from "@/state/drafts";
import { useModals } from "@/state/modals";
import { useUi } from "@/state/ui";
import {
  makeContext,
  makeItem,
  makePlan,
  mockKernel,
  ROOT,
  renderProject,
  resetStores,
  row,
} from "./testKit";

const globalDisable = (name: string) => ({
  names: [name],
  active: false,
  idle: false,
  unsupported: null,
  note: null,
});

async function open(items: ReturnType<typeof makeItem>[], budget?: number) {
  mockKernel({
    context: makeContext(items, {
      budget: {
        limit: budget ?? 20000,
        instructions: 0,
        skills: 0,
        mcp: 0,
        mcpUnestimated: 0,
      },
    }),
  });
  renderProject();
  await screen.findByTestId("budget-strip");
}

describe("项目页：入口处理的正是点的那一项、那一层", () => {
  beforeEach(resetStores);
  afterEach(() => vi.restoreAllMocks());

  it("明文密钥的 findingId 精确到这个项目的这个服务", async () => {
    vi.spyOn(kernel, "checkup").mockResolvedValue({
      findings: [{ id: "secret:mcp", category: "secret", status: "pending" }],
    } as never);
    await open([
      makeItem({ name: "github", kind: "mcp", hasPlaintextSecret: true }),
      makeItem({ name: "stripe", kind: "mcp", hasPlaintextSecret: true }),
    ]);
    fireEvent.click(within(row("stripe")).getByRole("button", { name: "迁入钥匙串" }));
    expect(useModals.getState().modal).toMatchObject({
      kind: "secret-migrate",
      findingId: `secret:mcp:${ROOT}:stripe`,
      projectRoot: ROOT,
    });
  });

  it("全局层的明文密钥不给迁移入口（内核只迁项目层）", async () => {
    await open([
      makeItem({
        name: "ctx7",
        kind: "mcp",
        scope: "global",
        hasPlaintextSecret: true,
        secretBlocked: "global-layer",
      }),
    ]);
    expect(within(row("ctx7")).queryByRole("button", { name: "迁入钥匙串" })).toBeNull();
  });

  it("项目层收录带 projectRoot 和类型，全局层不带 projectRoot", async () => {
    await open([
      makeItem({ name: "mine", state: "unknown-source", label: "来源未知" }),
      makeItem({ name: "shared", scope: "global", state: "unknown-source", label: "未收录" }),
      makeItem({
        name: "toggled",
        scope: "global",
        state: "unknown-source",
        label: "未收录",
        disable: globalDisable("toggled"),
      }),
    ]);

    fireEvent.click(within(row("mine")).getByRole("button", { name: "收录" }));
    expect(useModals.getState().modal).toEqual({
      kind: "backup-keep",
      asset: "mine",
      location: "~/skills/mine",
      assetKind: "skill",
      projectRoot: ROOT,
    });

    for (const name of ["shared", "toggled"]) {
      act(() => useModals.getState().closeModal());
      fireEvent.click(within(row(name)).getByRole("button", { name: "收录" }));
      const modal = useModals.getState().modal;
      expect(modal).toMatchObject({ kind: "backup-keep", asset: name, assetKind: "skill" });
      expect(modal).not.toHaveProperty("projectRoot");
    }
  });

  it("已经收录过、只是来源未知的项不再给收录，也不说它没备份", async () => {
    await open([
      makeItem({
        name: "kept",
        state: "unknown-source",
        label: "来源未知",
        reason: "Claude Code 在项目层读到它。",
        inLibrary: true,
      }),
    ]);
    expect(within(row("kept")).queryByRole("button", { name: "收录" })).toBeNull();
    expect(within(row("kept")).getByText("来源未知")).toBeInTheDocument();
  });

  it("MCP 同名不开 skill 的冲突弹层，改为查看另一份", async () => {
    await open([
      makeItem({ name: "github", kind: "mcp", label: "近 30 天调用 1 次" }),
      makeItem({
        name: "github",
        kind: "mcp",
        scope: "global",
        state: "overridden",
        label: "被项目层同名项覆盖",
        counted: false,
        overriddenBy: "mcp:github:project",
      }),
    ]);
    const card = document.querySelector("[data-conflict-card]") as HTMLElement;
    expect(within(card).queryByRole("button", { name: "解决冲突" })).toBeNull();
    expect(within(card).queryByText(/同名技能/)).toBeNull();
    expect(within(card).getByText("大小未知")).toBeInTheDocument();
    fireEvent.click(within(card).getByRole("button", { name: "查看全局项" }));
    expect(useModals.getState().drawer).toMatchObject({
      kind: "item",
      itemId: "mcp:github:global",
    });
    expect(useModals.getState().modal).toBeNull();
  });

  it("skill 的项目与全局同名仍给解决冲突", async () => {
    await open([
      makeItem({ name: "fd", state: "overridden", overriddenBy: "skill:fd:global" }),
      makeItem({ name: "fd", scope: "global", version: "beef001" }),
    ]);
    const card = document.querySelector("[data-conflict-card]") as HTMLElement;
    fireEvent.click(within(card).getByRole("button", { name: "解决冲突" }));
    expect(useModals.getState().modal).toMatchObject({
      kind: "conflict",
      projectRoot: ROOT,
      asset: "fd",
    });
  });

  it("同层目录之间的覆盖只查看覆盖项", async () => {
    await open([
      makeItem({ name: "a", id: "skill:a:first", label: "优先于同项目层其他目录" }),
      makeItem({
        name: "a",
        id: "skill:a:second",
        state: "overridden",
        label: "被同项目层高优目录覆盖",
        counted: false,
        overriddenBy: "skill:a:first",
      }),
    ]);
    expect(screen.queryByRole("button", { name: "处理冲突" })).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "查看覆盖项" }));
    expect(useModals.getState().drawer).toMatchObject({ itemId: "skill:a:first" });
  });

  it("待写入的行不整行变淡，状态文字有悬停全文", async () => {
    await open([makeItem({ name: "lark", scope: "global", disable: globalDisable("lark") })]);
    fireEvent.click(within(row("lark")).getByRole("switch"));
    expect(useDrafts.getState().byProject[ROOT]).toBeDefined();
    expect(row("lark").className).not.toContain("opacity-60");
    expect(within(row("lark")).getByText("将在本项目停用")).toHaveAttribute(
      "title",
      "将在本项目停用",
    );
  });

  it("预算写估算，超出时用 warn 写超出多少", async () => {
    await open([makeItem({ name: "big", resident: 3000 })], 2000);
    const strip = screen.getByTestId("budget-strip");
    expect(strip).toHaveTextContent("估算");
    expect(screen.getByTestId("budget-over")).toHaveTextContent("超出 1.0k");
    expect(screen.getByTestId("live-budget-num").className).toContain("text-warn");
  });

  it("没超预算时不写超出", async () => {
    await open([makeItem({ name: "small", resident: 300 })], 2000);
    expect(screen.queryByTestId("budget-over")).toBeNull();
    expect(screen.getByTestId("live-budget-num").className).not.toContain("text-warn");
  });

  it("切换工具后待写入的开关还是同一条，不重复、不重复计 tokens", async () => {
    const lark = (dir: string) =>
      makeItem({
        name: "lark",
        scope: "global",
        resident: 1200,
        id: `skill:lark:${dir}`,
        location: dir,
        disable: globalDisable("lark"),
      });
    mockKernel({ context: null });
    vi.spyOn(kernel, "effectiveContext").mockImplementation(async (_root, tool) =>
      makeContext([lark(tool === "codex" ? "/h/.agents/skills/lark" : "/h/.claude/skills/lark")], {
        tool,
      }),
    );
    vi.spyOn(kernel, "planSync").mockResolvedValue(makePlan());
    renderProject();
    await screen.findByTestId("budget-strip");
    fireEvent.click(within(row("lark")).getByRole("switch"));

    act(() => useUi.getState().setTool("codex"));
    await waitFor(() => expect(within(row("lark")).getByText("待写入")).toBeInTheDocument());
    expect(within(row("lark")).getByRole("switch")).not.toBeChecked();
    expect(screen.getByTestId("live-budget-num")).toHaveTextContent("0.0k");
    fireEvent.click(within(row("lark")).getByRole("switch"));
    expect(useDrafts.getState().byProject[ROOT]).toBeUndefined();
  });

  it("同名 MCP 和被覆盖的项目层项：查看之外照样能收录、移除", async () => {
    await open([
      makeItem({ name: "github", kind: "mcp" }),
      makeItem({ name: "github", kind: "mcp", scope: "global", state: "overridden" }),
      makeItem({ name: "mine", kind: "mcp", state: "unknown-source", label: "来源未知" }),
      makeItem({ name: "mine", kind: "mcp", scope: "global", state: "overridden" }),
      makeItem({ name: "a", id: "skill:a:first" }),
      makeItem({
        name: "a",
        id: "skill:a:second",
        state: "overridden",
        overriddenBy: "skill:a:first",
      }),
    ]);
    const card = (id: string) =>
      document.querySelector(`[data-conflict-card="${id}"]`) as HTMLElement;

    const github = card("mcp:github:project");
    expect(within(github).getByRole("button", { name: "查看全局项" })).toBeInTheDocument();
    fireEvent.click(within(github).getByRole("button", { name: "移除" }));
    expect(useModals.getState().modal).toMatchObject({
      kind: "remove-item",
      assetKind: "mcp",
      assetName: "github",
    });

    act(() => useModals.getState().closeModal());
    fireEvent.click(within(card("mcp:mine:project")).getByRole("button", { name: "收录" }));
    expect(useModals.getState().modal).toMatchObject({
      kind: "backup-keep",
      asset: "mine",
      projectRoot: ROOT,
    });

    act(() => useModals.getState().closeModal());
    act(() =>
      useModals.getState().openDrawer({
        kind: "item",
        projectRoot: ROOT,
        itemId: "skill:a:second",
        tool: "claude-code",
      }),
    );
    const drawer = await screen.findByRole("dialog");
    expect(within(drawer).getByRole("button", { name: "查看覆盖项" })).toBeInTheDocument();
    expect(within(drawer).getByRole("button", { name: "移除" })).toBeInTheDocument();
  });
});
