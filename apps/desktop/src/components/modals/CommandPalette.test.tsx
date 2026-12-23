import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { createMemoryRouter, RouterProvider } from "react-router";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { kernel } from "@/ipc/commands";
import type { AssetHit, CheckupReport, ProjectSummaryExt, SettingsForm } from "@/ipc/types";
import { useModals } from "@/state/modals";
import { useUi } from "@/state/ui";
import { CommandPalette } from "./CommandPalette";

const SETTINGS: SettingsForm = {
  readOnly: false,
  snapshotDays: 30,
  snapshotKeep: 20,
  notifyDrift: false,
};

function project(id: string, name: string): ProjectSummaryExt {
  return {
    id,
    name,
    path: `~/code/${name}`,
    state: null,
    lastSeen: null,
    sessions: 0,
    tools: ["claude-code"],
    registered: true,
    missing: false,
    pending: 0,
  };
}

function hit(name: string, over: Partial<AssetHit> = {}): AssetHit {
  return {
    name,
    kind: "skill",
    source: "github:acme/skills",
    origin: "library",
    add: name,
    installs: null,
    ...over,
  };
}

const ASSETS = [
  hit("lark-doc"),
  hit("lark-im"),
  hit("orphan-skill", { source: null, add: null }),
  hit("linear", { kind: "mcp", source: null }),
];

const REPORT = { findings: [] } as unknown as CheckupReport;

function setup({ path = "/projects/%2Fp%2Fb", settings = SETTINGS } = {}) {
  vi.spyOn(kernel, "settings").mockResolvedValue(settings);
  const router = createMemoryRouter([{ path: "*", element: <CommandPalette /> }], {
    initialEntries: [path],
  });
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  render(
    <QueryClientProvider client={client}>
      <RouterProvider router={router} />
    </QueryClientProvider>,
  );
  act(() => useUi.getState().setPaletteOpen(true));
  return { router, client };
}

const input = () => screen.getByRole("textbox", { name: "搜索资产、项目、动作…" });
const type = (value: string) => fireEvent.change(input(), { target: { value } });
const press = (key: string, more: object = {}) => fireEvent.keyDown(input(), { key, ...more });
const selected = () => screen.getByRole("option", { selected: true });

/** 打开后等设置、项目、资产都读到。 */
async function ready() {
  await waitFor(() => expect(screen.getByRole("option", { name: /添加技能或 MCP/ })).toBeEnabled());
  await screen.findByRole("option", { name: /alpha/ });
  await waitFor(() => expect(kernel.searchAssets).toHaveBeenCalled());
  await act(async () => {});
}

beforeEach(() => {
  useUi.setState({ paletteOpen: false, settingsOpen: false, sharedTab: "global" });
  useModals.setState({ drawer: null, modal: null });
  vi.spyOn(kernel, "projects").mockResolvedValue([
    project("/p/a", "alpha"),
    project("/p/b", "beta"),
  ]);
  vi.spyOn(kernel, "checkup").mockResolvedValue(REPORT);
  vi.spyOn(kernel, "searchAssets").mockResolvedValue(ASSETS);
});

afterEach(() => {
  vi.useRealTimers();
  vi.restoreAllMocks();
});

describe("命令面板（6.1、7.9）", () => {
  it("默认选第一条，↑↓ 移动，↩ 执行", async () => {
    const { router } = setup();
    await ready();
    expect(selected()).toHaveTextContent("添加技能或 MCP");

    press("ArrowDown");
    expect(selected()).toHaveTextContent("切换查看 Antigravity 配置");
    press("ArrowUp");
    press("ArrowUp");
    expect(selected()).toHaveTextContent("添加技能或 MCP");

    type("时光");
    expect(selected()).toHaveTextContent("打开时光机");
    press("Enter");
    expect(router.state.location.pathname).toBe("/timemachine");
    expect(useUi.getState().paletteOpen).toBe(false);
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
  });

  it("中文输入法组字时 ↩ 不执行、↑↓ 不移动、Esc 不关闭", async () => {
    const { router } = setup();
    await ready();
    type("时光");

    press("Enter", { isComposing: true });
    press("Enter", { keyCode: 229 });
    expect(router.state.location.pathname).toBe("/projects/%2Fp%2Fb");
    expect(useUi.getState().paletteOpen).toBe(true);

    type("");
    press("ArrowDown", { isComposing: true });
    expect(selected()).toHaveTextContent("添加技能或 MCP");

    press("Escape", { isComposing: true });
    expect(useUi.getState().paletteOpen).toBe(true);

    type("时光");
    press("Enter");
    expect(router.state.location.pathname).toBe("/timemachine");
  });

  it("搜资产：↩ 打开添加弹窗，带上当前项目和选中的资产", async () => {
    setup();
    await ready();
    type("lark");
    expect(selected()).toHaveTextContent("lark-doc");
    expect(selected()).toHaveTextContent("添加到 beta");
    press("ArrowDown");
    press("Enter");
    expect(useModals.getState().modal).toEqual({
      kind: "add-asset",
      defaultProjectRoot: "/p/b",
      defaultTab: "local",
      asset: "lark-im",
      assetKind: "skill",
    });
    expect(useUi.getState().paletteOpen).toBe(false);
  });

  it("同名的 Skill 和 MCP：打开添加弹窗时带上选中那条的类型", async () => {
    vi.spyOn(kernel, "searchAssets").mockResolvedValue([hit("dup"), hit("dup", { kind: "mcp" })]);
    setup();
    await ready();
    type("dup");
    await waitFor(() => expect(screen.getAllByRole("option", { name: /dup/ })).toHaveLength(2));
    press("ArrowDown");
    expect(selected()).toHaveTextContent("MCP");
    press("Enter");
    expect(useModals.getState().modal).toMatchObject({ asset: "dup", assetKind: "mcp" });
  });

  it("只查本机资产库，输入内容不联网", async () => {
    setup();
    await ready();
    type("lark");
    expect(kernel.searchAssets).toHaveBeenCalledTimes(1);
    expect(kernel.searchAssets).toHaveBeenCalledWith("", false);
  });

  it("加不进项目的资产（来源未知）↩ 到技能库定位", async () => {
    const { router } = setup();
    await ready();
    type("orphan");
    expect(selected()).toHaveTextContent("在技能库查看");
    press("Enter");
    expect(router.state.location.pathname).toBe("/shared");
    expect(router.state.location.search).toBe("?asset=orphan-skill");
    expect(useUi.getState().sharedTab).toBe("library");
    expect(useModals.getState().modal).toBeNull();
  });

  it("搜项目：↩ 切换到项目；项目里没匹配到的资产和动作不出现", async () => {
    const { router } = setup();
    await ready();
    type("alpha");
    expect(screen.getAllByRole("option")).toHaveLength(1);
    press("Enter");
    expect(router.state.location.pathname).toBe("/projects/%2Fp%2Fa");
  });

  it("只读模式：添加动作禁用并写原因、键盘跳过，资产只能查看", async () => {
    const { router } = setup({ settings: { ...SETTINGS, readOnly: true } });
    await screen.findByRole("option", { name: /alpha/ });
    const add = screen.getByRole("option", { name: /添加技能或 MCP/ });
    expect(add).toBeDisabled();
    expect(add).toHaveTextContent("只读模式下不能添加");
    expect(selected()).toHaveTextContent("切换查看 Antigravity 配置");

    await waitFor(() => expect(kernel.searchAssets).toHaveBeenCalled());
    type("lark");
    await waitFor(() => expect(selected()).toHaveTextContent("lark-doc"));
    press("Enter");
    expect(useModals.getState().modal).toBeNull();
    expect(router.state.location.search).toBe("?asset=lark-doc");
  });

  it("没有匹配时写「没有匹配的资产或动作」，底部一行写按键", async () => {
    setup();
    await ready();
    expect(screen.getByText("↑↓ 选择 · ↩ 打开 · Esc 关闭")).toBeInTheDocument();
    type("zzzz");
    expect(screen.getByText("没有匹配的资产或动作")).toBeInTheDocument();
    expect(screen.queryByRole("option")).not.toBeInTheDocument();
    press("Enter");
    expect(useUi.getState().paletteOpen).toBe(true);
  });

  it("资产库读取中不说没有匹配", async () => {
    vi.spyOn(kernel, "searchAssets").mockReturnValue(new Promise(() => {}));
    setup();
    await screen.findByRole("option", { name: /alpha/ });
    type("zzzz");
    expect(await screen.findByText("正在读取资产库…")).toBeInTheDocument();
    expect(screen.queryByText("没有匹配的资产或动作")).not.toBeInTheDocument();
  });

  it("资产库读取失败写原因、能重试，不说没有匹配", async () => {
    const search = vi
      .spyOn(kernel, "searchAssets")
      .mockRejectedValueOnce(new Error("index.sqlite 打不开"))
      .mockResolvedValue(ASSETS);
    setup();
    await screen.findByRole("option", { name: /alpha/ });
    type("lark");
    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent("读取资产库失败：index.sqlite 打不开");
    expect(screen.queryByText("没有匹配的资产或动作")).not.toBeInTheDocument();

    fireEvent.click(within(alert).getByRole("button", { name: "重试" }));
    await screen.findByRole("option", { name: /lark-doc/ });
    expect(search).toHaveBeenCalledTimes(2);
  });

  it("项目列表读取失败写原因；体检没读到时收件箱不写数字", async () => {
    vi.spyOn(kernel, "projects").mockRejectedValue(new Error("projects.toml 解析失败"));
    vi.spyOn(kernel, "checkup").mockReturnValue(new Promise(() => {}));
    setup();
    expect(await screen.findByRole("alert")).toHaveTextContent(
      "读取项目列表失败：projects.toml 解析失败",
    );
    expect(screen.getByRole("option", { name: /打开收件箱/ })).not.toHaveTextContent("待决定");
  });

  it("关掉再打开时清空输入", async () => {
    setup();
    await ready();
    type("lark");
    act(() => useUi.getState().setPaletteOpen(false));
    act(() => useUi.getState().setPaletteOpen(true));
    expect(input()).toHaveValue("");
  });
});
