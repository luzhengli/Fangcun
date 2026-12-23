import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { createMemoryRouter, RouterProvider } from "react-router";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { routes } from "@/app/router";
import { kernel } from "@/ipc/commands";
import { fixtureStore, resetFixtures } from "@/ipc/fixtures/store";
import { useModals } from "@/state/modals";
import { useToast } from "@/state/toast";
import { useUi } from "@/state/ui";

const listeners = vi.hoisted(() => new Map<string, (event: { payload: unknown }) => void>());

vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn(async (name: string, cb: (event: { payload: unknown }) => void) => {
    listeners.set(name, cb);
    return () => listeners.delete(name);
  }),
}));

const ISSUE = "设置文件 /Users/dev/.fangcun/settings.toml 第 3 行解析失败";

function mockFixtures() {
  vi.spyOn(kernel, "tools").mockImplementation(async () => fixtureStore.tools());
  vi.spyOn(kernel, "overview").mockImplementation(async () => fixtureStore.overview());
  vi.spyOn(kernel, "projects").mockImplementation(async () => fixtureStore.projects());
  vi.spyOn(kernel, "checkup").mockImplementation(async () => fixtureStore.checkup());
  vi.spyOn(kernel, "settings").mockImplementation(async () => fixtureStore.settings());
  vi.spyOn(kernel, "settingsIssue").mockResolvedValue(null);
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
  vi.spyOn(kernel, "lastUpstreamCheck").mockResolvedValue(null);
  vi.spyOn(kernel, "upstreamErrors").mockResolvedValue([]);
  vi.spyOn(kernel, "recheckProject").mockResolvedValue([]);
}

async function renderApp(path = "/inbox") {
  const router = createMemoryRouter(routes, { initialEntries: [path] });
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  render(
    <QueryClientProvider client={client}>
      <RouterProvider router={router} />
    </QueryClientProvider>,
  );
  await act(async () => {});
  return { router, client };
}

async function emit(name: string, payload?: unknown) {
  await act(async () => listeners.get(name)?.({ payload }));
}

beforeEach(() => {
  (window as unknown as { __TAURI_INTERNALS__?: unknown }).__TAURI_INTERNALS__ = {};
  resetFixtures("daily");
  mockFixtures();
  listeners.clear();
  useUi.setState({ settingsOpen: false, paletteOpen: false, sidebarCollapsed: false });
  useModals.setState({ drawer: null, modal: null });
  useToast.setState({ toast: null, errors: [] });
});

afterEach(() => {
  delete (window as unknown as { __TAURI_INTERNALS__?: unknown }).__TAURI_INTERNALS__;
  delete document.documentElement.dataset.tauriOverlay;
  vi.useRealTimers();
  vi.restoreAllMocks();
});

describe("第一次关窗说明（6.1）", () => {
  it("close-hint 在窗口隐藏期间发出，再打开时仍在；手动关掉才消失", async () => {
    const { router } = await renderApp();
    expect(screen.queryByTestId("close-hint")).not.toBeInTheDocument();

    vi.useFakeTimers();
    const hidden = vi.spyOn(document, "visibilityState", "get").mockReturnValue("hidden");
    fireEvent(document, new Event("visibilitychange"));
    await emit("close-hint", null);
    await act(async () => {
      vi.advanceTimersByTime(60 * 60_000);
    });
    hidden.mockReturnValue("visible");
    fireEvent(document, new Event("visibilitychange"));
    fireEvent(window, new Event("focus"));
    vi.useRealTimers();
    await act(async () => {
      await router.navigate("/timemachine");
    });

    const hint = screen.getByTestId("close-hint");
    expect(hint).toHaveTextContent("关闭窗口只是隐藏，方寸仍在运行。");
    expect(hint).toHaveTextContent("按 ⌘Q 退出");

    fireEvent.click(screen.getByRole("button", { name: "关闭说明" }));
    expect(screen.queryByTestId("close-hint")).not.toBeInTheDocument();
  });
});

describe("设置文件坏了时的常驻说明", () => {
  it("写明哪个文件、现在只读、怎么恢复；不再叠一条只读条", async () => {
    vi.spyOn(kernel, "settingsIssue").mockResolvedValue(ISSUE);
    vi.spyOn(kernel, "settings").mockRejectedValue(new Error("解析失败"));
    const reveal = vi.spyOn(kernel, "revealSettings").mockResolvedValue(null);
    await renderApp();

    const bar = await screen.findByTestId("settings-issue");
    expect(bar).toHaveTextContent("现在是只读模式");
    expect(bar).toHaveTextContent(ISSUE);
    expect(bar).toHaveTextContent("改好这个文件后，退出方寸（⌘Q）再打开。");
    expect(screen.queryByTestId("readonly-banner")).not.toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: "在访达显示" }));
    await waitFor(() => expect(reveal).toHaveBeenCalled());
  });

  it("文件改好且读到开着只读时，只留只读条", async () => {
    resetFixtures("readonly");
    vi.spyOn(kernel, "settingsIssue").mockResolvedValue(ISSUE);
    await renderApp();
    expect(await screen.findByTestId("readonly-banner")).toBeInTheDocument();
    expect(screen.queryByTestId("settings-issue")).not.toBeInTheDocument();
  });

  it("手改好文件、在设置里保存一次后内核重开，说明随之消失", async () => {
    const issue = vi.spyOn(kernel, "settingsIssue").mockResolvedValue(ISSUE);
    vi.spyOn(kernel, "saveSettings").mockImplementation(async (form) => form);
    await renderApp();
    await screen.findByTestId("settings-issue");

    issue.mockResolvedValue(null);
    act(() => useUi.getState().setSettingsOpen(true));
    fireEvent.click(await screen.findByRole("switch", { name: "本地改动系统通知" }));
    await waitFor(() => expect(screen.queryByTestId("settings-issue")).not.toBeInTheDocument());
  });

  it("设置文件正常时什么都不显示", async () => {
    await renderApp();
    await waitFor(() => expect(kernel.settingsIssue).toHaveBeenCalled());
    await act(async () => {});
    expect(screen.queryByTestId("settings-issue")).not.toBeInTheDocument();
  });

  it("侧栏收起时给红绿灯让位", async () => {
    vi.spyOn(kernel, "settingsIssue").mockResolvedValue(ISSUE);
    vi.spyOn(kernel, "settings").mockRejectedValue(new Error("解析失败"));
    useUi.setState({ sidebarCollapsed: true });
    await renderApp();
    const bar = await screen.findByTestId("settings-issue");
    expect(bar.className).toContain("min-[960px]:pl-[82px]");
  });
});

describe("说明条在顶栏上面时，顶栏不再给红绿灯让位", () => {
  const header = () => document.querySelector("[data-page-header]") as HTMLElement;
  const PADDING = ["max-[960px]:pl-[82px]", "min-[960px]:pl-[82px]", "fc-main-header-safe"];

  it("有说明条时顶栏左侧不留空，关掉后恢复", async () => {
    useUi.setState({ sidebarCollapsed: true });
    await renderApp("/timemachine");
    await waitFor(() => expect(header()).not.toBeNull());
    for (const name of PADDING) {
      expect(header().classList).toContain(name);
    }

    await emit("close-hint", null);
    const bar = screen.getByTestId("close-hint");
    // 让位的是最上面那一条。
    expect(bar.className).toContain("min-[960px]:pl-[82px]");
    expect(bar.className).toContain("max-[960px]:pl-[82px]");
    for (const name of PADDING) {
      expect(header().classList).not.toContain(name);
    }

    fireEvent.click(screen.getByRole("button", { name: "关闭说明" }));
    for (const name of PADDING) expect(header().classList).toContain(name);
    // base.css 的同类规则含 960 本身，和侧栏的断点对不上，顶栏不再用它。
    expect(header().classList).not.toContain("fc-main-header-mobile-safe");
  });
});

describe("navigate 事件保留查询参数", () => {
  it.each([
    ["/inbox?finding=secret%3Amcp", "/inbox", "?finding=secret%3Amcp"],
    ["/checkup?finding=a", "/inbox", "?finding=a"],
    ["/library?asset=lark-doc", "/shared", "?asset=lark-doc"],
    ["/global?asset=lark-doc", "/shared", "?asset=lark-doc"],
    ["/activity?project=%2Fp&record=r1", "/timemachine", "?project=%2Fp&record=r1"],
    ["/timemachine?record=r1", "/timemachine", "?record=r1"],
  ])("%s", async (payload, pathname, search) => {
    const { router } = await renderApp("/projects");
    await emit("navigate", payload);
    expect(router.state.location.pathname).toBe(pathname);
    expect(router.state.location.search).toBe(search);
  });

  it("/library 带参数时切到技能库页签", async () => {
    await renderApp("/projects");
    await emit("navigate", "/library?asset=lark-doc");
    expect(useUi.getState().sharedTab).toBe("library");
  });

  it("/settings 打开设置浮层，不跳路由", async () => {
    const { router } = await renderApp("/inbox");
    await emit("navigate", "/settings");
    expect(useUi.getState().settingsOpen).toBe(true);
    expect(router.state.location.pathname).toBe("/inbox");
  });
});
