import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { act, fireEvent, render, screen, within } from "@testing-library/react";
import { createMemoryRouter, RouterProvider } from "react-router";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { routes } from "@/app/router";
import { kernel } from "@/ipc/commands";
import { fixtureStore, resetFixtures } from "@/ipc/fixtures/store";
import { keys } from "@/ipc/queries";
import { useDrafts } from "@/state/drafts";
import { useModals } from "@/state/modals";
import { useToast } from "@/state/toast";
import { useUi } from "@/state/ui";

const tauriListeners = vi.hoisted(
  () => new Map<string, ((event: { payload: unknown }) => void)[]>(),
);

vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn(async (name: string, cb: (event: { payload: unknown }) => void) => {
    const list = tauriListeners.get(name) ?? [];
    list.push(cb);
    tauriListeners.set(name, list);
    return () => {
      const cur = tauriListeners.get(name);
      if (!cur) return;
      const idx = cur.indexOf(cb);
      if (idx >= 0) cur.splice(idx, 1);
    };
  }),
}));

function mockFixtures() {
  vi.spyOn(kernel, "tools").mockImplementation(async () => fixtureStore.tools());
  vi.spyOn(kernel, "overview").mockImplementation(async () => fixtureStore.overview());
  vi.spyOn(kernel, "projects").mockImplementation(async () => fixtureStore.projects());
  vi.spyOn(kernel, "checkup").mockImplementation(async () => fixtureStore.checkup());
  vi.spyOn(kernel, "rescan").mockImplementation(async () => fixtureStore.checkup());
  vi.spyOn(kernel, "settings").mockImplementation(async () => fixtureStore.settings());
  vi.spyOn(kernel, "saveSettings").mockImplementation(async (f) => fixtureStore.saveSettings(f));
  vi.spyOn(kernel, "effectiveContext").mockImplementation(async (r, t) =>
    fixtureStore.effectiveContext(r, t),
  );
  vi.spyOn(kernel, "globalOverview").mockImplementation(async (t) =>
    fixtureStore.globalOverview(t),
  );
  vi.spyOn(kernel, "libraryOverview").mockImplementation(async () =>
    fixtureStore.libraryOverview(),
  );
  vi.spyOn(kernel, "activity").mockImplementation(async (f) => fixtureStore.activity(f));
  vi.spyOn(kernel, "recheckProject").mockResolvedValue([]);
}

function renderApp(path = "/", queryClient?: QueryClient) {
  const router = createMemoryRouter(routes, { initialEntries: [path] });
  const client = queryClient ?? new QueryClient({ defaultOptions: { queries: { retry: false } } });
  render(
    <QueryClientProvider client={client}>
      <RouterProvider router={router} />
    </QueryClientProvider>,
  );
  return { router, client };
}

describe("方案 B 窗口骨架与全局快捷键", () => {
  beforeEach(() => {
    resetFixtures("daily");
    mockFixtures();
    useUi.setState({
      theme: "light",
      tool: "claude-code",
      globalTool: "claude-code",
      sharedTab: "global",
      settingsOpen: false,
      paletteOpen: false,
      sidebarCollapsed: false,
      sidebarMobileOpen: false,
      recentCollapsed: false,
    });
    delete document.documentElement.dataset.tauriOverlay;
    useDrafts.setState({ byProject: {} });
    useModals.setState({ drawer: null, modal: null });
    useToast.setState({ toast: null });
    tauriListeners.clear();
  });

  afterEach(() => {
    delete (window as unknown as { __TAURI_INTERNALS__?: unknown }).__TAURI_INTERNALS__;
    vi.useRealTimers();
    vi.restoreAllMocks();
  });

  it("全页仅 1 个 <main> 地标，默认落地项目工作台，侧栏展示 3 空间与去重项目列表", async () => {
    const { router } = renderApp("/");
    expect(router.state.location.pathname).toBe("/projects");
    expect(document.querySelectorAll("main")).toHaveLength(1);

    const aside = screen.getByRole("complementary", { name: "主导航" });
    expect(within(aside).getByRole("button", { name: /收件箱/ })).toBeInTheDocument();
    expect(within(aside).getByRole("button", { name: /全局与技能库/ })).toBeInTheDocument();
    expect(within(aside).getByRole("button", { name: /时光机/ })).toBeInTheDocument();
    expect(await within(aside).findByText("evals_studio")).toBeInTheDocument();
    expect(within(aside).getByText(/最近发现/)).toBeInTheDocument();
    expect(within(aside).getByText("本地优先")).toBeInTheDocument();
  });

  it("⌘, 双态开关居中悬浮设置浮层且不跳转当前路由，Esc 立即关闭回原页", async () => {
    const { router } = renderApp("/projects");
    await screen.findByRole("heading", { level: 1, name: "evals_studio" });

    // 首次 ⌘, 打开居中设置弹窗
    fireEvent.keyDown(window, { key: ",", metaKey: true });
    expect(await screen.findByRole("dialog")).toBeInTheDocument();
    expect(screen.getByRole("switch", { name: "只读模式" })).toBeInTheDocument();
    expect(router.state.location.pathname).toBe("/projects");

    // 再次 ⌘, 关闭设置弹窗，原页保持不变
    fireEvent.keyDown(window, { key: ",", metaKey: true });
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    expect(screen.getByRole("heading", { level: 1, name: "evals_studio" })).toBeInTheDocument();
  });

  it("⌘K 快捷命令面板不包含已删除的双工具对比，⌘1–⌘3 切换 3 个空间", async () => {
    const { router } = renderApp("/projects");
    await screen.findByRole("heading", { level: 1, name: "evals_studio" });

    fireEvent.keyDown(window, { key: "k", metaKey: true });
    const dlg = await screen.findByRole("dialog");
    expect(within(dlg).getByText("切换查看 Antigravity 配置")).toBeInTheDocument();
    expect(within(dlg).queryByText(/对比/)).not.toBeInTheDocument();

    fireEvent.keyDown(window, { key: "k", metaKey: true });
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();

    fireEvent.keyDown(window, { key: "1", metaKey: true });
    expect(router.state.location.pathname).toBe("/inbox");
    fireEvent.keyDown(window, { key: "2", metaKey: true });
    expect(router.state.location.pathname).toBe("/shared");
    fireEvent.keyDown(window, { key: "3", metaKey: true });
    expect(router.state.location.pathname).toBe("/timemachine");
  });

  it("只读模式开启时紧贴 52px 顶栏下方出现常驻提醒条（绝不遮挡红绿灯区）并禁用写入口", async () => {
    resetFixtures("readonly");
    renderApp("/projects");

    const banner = await screen.findByTestId("readonly-banner");
    expect(banner).toHaveTextContent("只读模式 · 不写入任何文件");
    expect(screen.getByRole("button", { name: "添加" })).toBeDisabled();

    // 确认只读横幅挂载在 52px 主顶栏之后，不占 y=0 窗口顶部红绿灯安全区
    const header = document.querySelector("[data-page-header]") as HTMLElement;
    expect(header.compareDocumentPosition(banner) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
  });

  it("0 项目冷启动直接进入空态欢迎台并展示三工具探测结果", async () => {
    resetFixtures("empty");
    renderApp("/");

    expect(
      await screen.findByText("本机检测到：Claude Code · Codex · Antigravity"),
    ).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "接入第一个项目" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "添加技能或 MCP" })).toBeInTheDocument();
  });

  it("侧栏为有待写入草稿的项目显示「待写 N」徽标，且按项目隔离", async () => {
    useDrafts.getState().toggleDisable("/Users/dev/code/evals_studio", {
      itemId: "skill-lark",
      itemName: "lark-doc",
      kind: "skill",
      names: ["lark-doc"],
      nextEnabled: false,
      originalEnabled: true,
      residentTokens: 6400,
    });
    renderApp("/shared");
    const aside = screen.getByRole("complementary", { name: "主导航" });
    expect(await within(aside).findByText("待写 1")).toBeInTheDocument();
  });

  it("kernel-event 80ms 合并防抖，manifest-changed 触发对应项目草稿陈旧标记", async () => {
    vi.useFakeTimers();
    (window as unknown as { __TAURI_INTERNALS__?: unknown }).__TAURI_INTERNALS__ = {};
    useDrafts.getState().toggleDisable("/p/a", {
      itemId: "s1",
      itemName: "s1",
      kind: "skill",
      names: ["s1"],
      nextEnabled: false,
      originalEnabled: true,
      residentTokens: 400,
    });
    const client = new QueryClient({
      defaultOptions: { queries: { staleTime: Number.POSITIVE_INFINITY, retry: false } },
    });
    client.setQueryData(keys.effectiveContext("/p/a", "claude-code"), { ok: true });
    client.setQueryData(keys.effectiveContext("/p/b", "claude-code"), { ok: true });
    client.setQueryData(keys.settings, fixtureStore.settings());
    const invalidateSpy = vi.spyOn(client, "invalidateQueries");

    renderApp("/shared", client);
    await act(async () => {
      await Promise.resolve();
    });

    const handlers = tauriListeners.get("kernel-event") ?? [];
    act(() => {
      for (const h of handlers) {
        h({ payload: { type: "manifest-changed", project: "/p/a" } });
      }
    });

    await act(async () => {
      vi.advanceTimersByTime(80);
    });

    expect(invalidateSpy).toHaveBeenCalledTimes(1);
    expect(useDrafts.getState().byProject["/p/a"]?.stale).toBe(true);
    expect(client.getQueryState(keys.effectiveContext("/p/b", "claude-code"))?.isInvalidated).toBe(
      false,
    );
  });

  it("B22/N10 回归：全局移出渲染真实 plan.notes 并尊重 blocked，密钥迁移无硬编码 fallback，SharedPage 具完整 tabpanel 语义", async () => {
    vi.spyOn(kernel, "planAdoptAndRemoveGlobal").mockResolvedValue({
      id: 99,
      title: "移出全局 · 1 项",
      changes: [
        { op: "remove", path: "~/.agents/skills/demo", detail: "移出共享目录", diff: null },
      ],
      notes: [{ tone: "warning", text: "检测到共享目录外部软链引用，请谨慎确认" }],
      blocked: true,
      writesKeychain: false,
      irrevocable: false,
      externalPaths: [],
    });
    vi.spyOn(kernel, "secretFindingStatus").mockResolvedValue([]);

    renderApp("/shared");
    expect(await screen.findByRole("tabpanel")).toBeInTheDocument();

    // 1) B22 GlobalRemoveModal 渲染真实 plan.notes 与 plan.changes，且 blocked 时禁用确认
    act(() => {
      useModals.getState().openModal({
        kind: "global-remove",
        tool: "antigravity",
        items: [
          {
            kind: "skill",
            name: "demo",
            members: ["demo"],
            inLibrary: true,
            location: "~/.agents/skills/demo",
          },
        ],
      });
    });
    const rmDialog = await screen.findByRole("dialog");
    expect(await within(rmDialog).findByText(/检测到共享目录外部软链引用/)).toBeInTheDocument();
    expect(within(rmDialog).getByText("~/.agents/skills/demo")).toBeInTheDocument();
    expect(within(rmDialog).getByRole("button", { name: /确认移出/ })).toBeDisabled();

    // 2) B22 SecretMigrateModal 在状态为空时绝不出现硬编码 evals-stripe-api-key fallback，且禁用提交
    act(() => {
      useModals.getState().openModal({
        kind: "secret-migrate",
        findingId: "secret:mcp",
        title: "明文密钥",
      });
    });
    const secDialog = await screen.findByRole("dialog");
    expect(
      await within(secDialog).findByText(/当前未发现需要迁移的明文密钥条目/),
    ).toBeInTheDocument();
    expect(within(secDialog).queryByDisplayValue("evals-stripe-api-key")).not.toBeInTheDocument();
    expect(within(secDialog).getByRole("button", { name: "迁入钥匙串" })).toBeDisabled();
  });

  it("Wave 2 回归：桌面侧栏折叠/展开、红绿灯安全区、齿轮图标、极简接入图标与全站统一 SearchInput", async () => {
    (window as unknown as { __TAURI_INTERNALS__?: unknown }).__TAURI_INTERNALS__ = {};
    const { router } = renderApp("/projects");
    await screen.findByRole("heading", { level: 1, name: "evals_studio" });

    // Item 2: Tauri Overlay 下自动写入 data-tauri-overlay="true" 与侧栏 80px 安全区
    expect(document.documentElement.dataset.tauriOverlay).toBe("true");
    const sideHeader = document.querySelector("[data-sidebar-header]") as HTMLElement;
    expect(sideHeader).toHaveAttribute("data-tauri-drag-region");
    expect(sideHeader.className).toContain("h-[52px]");
    expect(sideHeader.className).toContain("pl-[80px]");
    const brandMark = sideHeader.querySelector("[data-brand-mark]") as HTMLElement;
    expect(brandMark).toBeInTheDocument();
    expect(brandMark.textContent).toBe("方寸");

    // Item 6: 设置按钮使用标准齿轮 SVG（data-icon="settings-gear"）
    const settingsBtn = screen.getByRole("button", { name: "设置" });
    expect(settingsBtn.querySelector('[data-icon="settings-gear"]')).toBeInTheDocument();

    // Item 4: 最近发现行采用极简图标按钮，不含冗余「接入」文字胶囊
    const discoveredRows = document.querySelectorAll("[data-discovered-row]");
    expect(discoveredRows.length).toBeGreaterThan(0);
    for (const row of discoveredRows) {
      const btn = within(row as HTMLElement).getByRole("button", { name: /^接入 / });
      expect(btn.textContent?.trim()).toBe("");
    }

    // Item 8: 点击折叠按钮 / ⌘\ / ⌃⌘S 平滑收起与展开侧栏，且折叠时主区顶栏保留 82px 红绿灯安全区
    const aside = screen.getByRole("complementary", { name: "主导航" });
    expect(aside).toHaveAttribute("data-sidebar-collapsed", "false");
    fireEvent.click(screen.getByTestId("sidebar-collapse-btn"));
    expect(aside).toHaveAttribute("data-sidebar-collapsed", "true");
    const mainHeader = document.querySelector("[data-page-header]") as HTMLElement;
    expect(mainHeader.className).toContain("pl-[82px]");
    fireEvent.click(screen.getByTestId("sidebar-expand-btn"));
    expect(aside).toHaveAttribute("data-sidebar-collapsed", "false");

    fireEvent.keyDown(window, { key: "\\", metaKey: true });
    expect(aside).toHaveAttribute("data-sidebar-collapsed", "true");
    fireEvent.keyDown(window, { key: "s", metaKey: true, ctrlKey: true });
    expect(aside).toHaveAttribute("data-sidebar-collapsed", "false");

    // Item 7 & 3: 收件箱、全局与技能库、时光机全部具备统一 SearchInput 与 52px 可拖拽顶栏
    for (const path of ["/inbox", "/shared", "/timemachine"]) {
      await act(async () => {
        await router.navigate(path);
      });
      const hdr = document.querySelector("[data-page-header]") as HTMLElement;
      expect(hdr).toHaveAttribute("data-tauri-drag-region");
      expect(hdr.className).toContain("h-[52px]");
      expect(document.querySelector("[data-unified-search]")).toBeInTheDocument();
    }

    // Wave 3 回归：动态磨砂顶栏/侧栏、28px AgentDropdown 与无左彩条 NoticeRow
    expect(sideHeader.className).toContain("bg-glass-side");
    expect(sideHeader.className).toContain("fc-glass-bar");
    await act(async () => {
      await router.navigate("/shared");
    });
    const globalDropdown = document.getElementById("global-agent-dropdown") as HTMLElement;
    expect(globalDropdown.className).toContain("h-[28px]");
    expect(globalDropdown.className).toContain("w-[140px]");

    act(() => {
      useModals.getState().openModal({
        kind: "rollback-preview",
        recordId: "rec-1",
        title: "示例操作",
        hasKeychain: true,
      });
    });
    const modal = await screen.findByRole("dialog");
    const notice = modal.querySelector("[data-notice-tone='warn']") as HTMLElement;
    expect(notice).toBeInTheDocument();
    expect(notice.className).not.toContain("border-l-[3px]");
    expect(notice.querySelector("svg")).toBeInTheDocument();
  });
});
