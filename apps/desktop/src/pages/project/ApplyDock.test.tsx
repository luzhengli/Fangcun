import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { createMemoryRouter, RouterProvider } from "react-router";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { routes } from "@/app/router";
import { IpcError } from "@/ipc/client";
import { kernel } from "@/ipc/commands";
import { fixtureStore, resetFixtures } from "@/ipc/fixtures/store";
import { useDrafts } from "@/state/drafts";
import { useModals } from "@/state/modals";
import { useToast } from "@/state/toast";
import { useUi } from "@/state/ui";

function bindFixtureSpies() {
  vi.spyOn(kernel, "tools").mockImplementation(async () => fixtureStore.tools());
  vi.spyOn(kernel, "overview").mockImplementation(async () => fixtureStore.overview());
  vi.spyOn(kernel, "projects").mockImplementation(async () => fixtureStore.projects());
  vi.spyOn(kernel, "checkup").mockImplementation(async () => fixtureStore.checkup());
  vi.spyOn(kernel, "settings").mockImplementation(async () => fixtureStore.settings());
  vi.spyOn(kernel, "effectiveContext").mockImplementation(async (r, t) =>
    fixtureStore.effectiveContext(r, t),
  );
  vi.spyOn(kernel, "globalOverview").mockImplementation(async (t) =>
    fixtureStore.globalOverview(t),
  );
  vi.spyOn(kernel, "activity").mockImplementation(async (f) => fixtureStore.activity(f));
  vi.spyOn(kernel, "planSync").mockImplementation(async (r, e = []) => fixtureStore.planSync(r, e));
  vi.spyOn(kernel, "applyPlan").mockImplementation(async (p) => fixtureStore.applyPlan(p));
  vi.spyOn(kernel, "recheckProject").mockResolvedValue([]);
}

async function openDock() {
  const router = createMemoryRouter(routes, { initialEntries: ["/projects"] });
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  render(
    <QueryClientProvider client={client}>
      <RouterProvider router={router} />
    </QueryClientProvider>,
  );
  await screen.findByTestId("budget-strip");
  const row = document.querySelector('[data-item-row="lark-doc"]') as HTMLElement;
  fireEvent.click(within(row).getByRole("switch"));
  return await screen.findByTestId("apply-dock");
}

const applyBtn = (dock: HTMLElement) => within(dock).getByTestId("dock-apply-btn");

describe("待写入条（7.6、7.8）", () => {
  beforeEach(() => {
    resetFixtures("daily");
    bindFixtureSpies();
    useUi.setState({ tool: "claude-code", settingsOpen: false, paletteOpen: false });
    useDrafts.setState({ byProject: {} });
    useModals.setState({ drawer: null, modal: null });
    useToast.setState({ toast: null, errors: [] });
  });
  afterEach(() => {
    vi.restoreAllMocks();
    vi.unstubAllGlobals();
  });

  it("限高；清单只来自内核计划，计算中不拼假清单；摘要只写数量", async () => {
    let release: () => void = () => {};
    vi.spyOn(kernel, "planSync").mockImplementation(
      (r, e = []) =>
        new Promise((resolve) => {
          release = () => resolve(fixtureStore.planSync(r, e));
        }),
    );
    const dock = await openDock();
    expect(dock.className).toContain("max-h-[calc(100vh-68px)]");
    expect(within(dock).getByText("正在计算会改哪些文件")).toBeInTheDocument();
    expect(dock).not.toHaveTextContent("fangcun.toml");
    expect(applyBtn(dock)).toBeDisabled();
    await act(async () => release());
    await waitFor(() => expect(applyBtn(dock)).toBeEnabled());
    expect(within(dock).getByText(/^新增 \d+ · 修改 \d+ · 删除 \d+$/)).toBeInTheDocument();
    expect(dock).not.toHaveTextContent("涉及");
    // 按写入之前，全部路径已经列出
    expect(within(dock).getAllByRole("listitem").length).toBeGreaterThan(0);
    expect(dock).toHaveTextContent("fangcun.toml");
  });

  it("收起明细后，改动路径变了会重新展开", async () => {
    const dock = await openDock();
    await waitFor(() => expect(applyBtn(dock)).toBeEnabled());
    fireEvent.click(within(dock).getByRole("button", { name: "收起明细" }));
    expect(within(dock).queryByRole("listitem")).not.toBeInTheDocument();
    const row = document.querySelector('[data-item-row="context7"]') as HTMLElement;
    fireEvent.click(within(row).getByRole("switch"));
    await waitFor(() => expect(within(dock).getAllByRole("listitem").length).toBeGreaterThan(0));
  });

  it("需要核对时清单强制展开，不给收不起来的「收起明细」", async () => {
    const dock = await openDock();
    const row = document.querySelector('[data-item-row="context7"]') as HTMLElement;
    fireEvent.click(within(row).getByRole("switch"));
    await waitFor(() => expect(applyBtn(dock)).toHaveTextContent("核对并写入"));
    expect(within(dock).queryByRole("button", { name: /明细/ })).not.toBeInTheDocument();
    await waitFor(() => expect(within(dock).getAllByRole("listitem").length).toBeGreaterThan(0));
  });

  const failOnce = () => {
    let fail: () => void = () => {};
    const apply = vi.spyOn(kernel, "applyPlan").mockImplementationOnce(
      () =>
        new Promise((_, reject) => {
          fail = () => reject(new IpcError({ code: "io", message: "写入 a 失败。磁盘没有变化" }));
        }),
    );
    return { apply, fail: () => act(async () => fail()) };
  };

  it("提交中写「写入中…」；失败后展开清单让人核对新计划，再由人点「写入」", async () => {
    const { apply, fail } = failOnce();
    const dock = await openDock();
    await waitFor(() => expect(applyBtn(dock)).toBeEnabled());
    fireEvent.click(within(dock).getByRole("button", { name: "收起明细" }));
    const plans = vi.mocked(kernel.planSync).mock.calls.length;
    fireEvent.click(applyBtn(dock));
    expect(applyBtn(dock)).toHaveTextContent("写入中…");
    expect(applyBtn(dock)).toHaveAttribute("aria-busy", "true");
    await fail();
    const notice = await within(dock).findByTestId("dock-failure");
    expect(notice).toHaveTextContent("的改动失败：写入 a 失败。磁盘没有变化");
    expect(notice).toHaveTextContent("核对后点「写入」");
    expect(screen.queryByRole("button", { name: "重试" })).toBeNull();
    expect(vi.mocked(kernel.planSync).mock.calls.length).toBeGreaterThan(plans);
    await waitFor(() => expect(applyBtn(dock)).toBeEnabled());
    expect(within(dock).getAllByRole("listitem").length).toBeGreaterThan(0);
    expect(apply).toHaveBeenCalledTimes(1);
    fireEvent.click(applyBtn(dock));
    await waitFor(() => expect(screen.queryByTestId("apply-dock")).not.toBeInTheDocument());
    expect(apply).toHaveBeenCalledTimes(2);
    expect(apply.mock.calls[1]?.[0]).not.toBe(apply.mock.calls[0]?.[0]);
  });

  it("换计划失败时给「重新计算」，只重算不写入", async () => {
    const { apply, fail } = failOnce();
    const dock = await openDock();
    await waitFor(() => expect(applyBtn(dock)).toBeEnabled());
    fireEvent.click(applyBtn(dock));
    vi.mocked(kernel.planSync).mockRejectedValueOnce(new Error("读不了清单"));
    await fail();
    const recompute = await within(dock).findByRole("button", { name: "重新计算" });
    expect(dock).toHaveTextContent("写入 a 失败");
    expect(dock).toHaveTextContent("读不了清单");
    expect(applyBtn(dock)).toBeDisabled();
    expect(within(dock).queryByRole("button", { name: "重试" })).toBeNull();
    fireEvent.click(recompute);
    await waitFor(() => expect(applyBtn(dock)).toBeEnabled());
    expect(apply).toHaveBeenCalledTimes(1);
  });

  it("写入途中切走了清单页：失败另出常驻提示，回来还看得到", async () => {
    const { fail } = failOnce();
    const dock = await openDock();
    await waitFor(() => expect(applyBtn(dock)).toBeEnabled());
    fireEvent.click(applyBtn(dock));
    fireEvent.click(screen.getByRole("button", { name: "清单文件" }));
    await fail();
    expect(useToast.getState().errors[0]?.message).toContain("写入 a 失败");
    fireEvent.click(screen.getByRole("button", { name: "清单文件" }));
    expect(await screen.findByTestId("dock-failure")).toHaveTextContent("写入 a 失败");
  });

  const usedUp = [
    ["stale-plan", "文件在预览之后变了"],
    ["plan-not-found", "这份预览已经过期"],
  ] as const;

  it.each(usedUp)("写入时 %s：放弃改动后再改同一项，不拿用过的计划", async (code) => {
    const apply = vi
      .spyOn(kernel, "applyPlan")
      .mockRejectedValueOnce(new IpcError({ code, message: "没有写入" }));
    const dock = await openDock();
    await waitFor(() => expect(applyBtn(dock)).toBeEnabled());
    fireEvent.click(applyBtn(dock));
    await within(dock).findByRole("button", { name: "按最新配置重算" });
    fireEvent.click(within(dock).getByRole("button", { name: "放弃改动" }));
    const row = document.querySelector('[data-item-row="lark-doc"]') as HTMLElement;
    fireEvent.click(within(row).getByRole("switch"));
    const next = await screen.findByTestId("apply-dock");
    await waitFor(() => expect(applyBtn(next)).toBeEnabled());
    fireEvent.click(applyBtn(next));
    await waitFor(() => expect(apply).toHaveBeenCalledTimes(2));
    expect(apply.mock.calls[1]?.[0]).not.toBe(apply.mock.calls[0]?.[0]);
  });

  it.each(usedUp)("写入途中切走了清单页，返回 %s：另出常驻提示", async (code, why) => {
    let fail: () => void = () => {};
    vi.spyOn(kernel, "applyPlan").mockImplementationOnce(
      () =>
        new Promise((_, reject) => {
          fail = () => reject(new IpcError({ code, message: "没有写入" }));
        }),
    );
    const dock = await openDock();
    await waitFor(() => expect(applyBtn(dock)).toBeEnabled());
    fireEvent.click(applyBtn(dock));
    fireEvent.click(screen.getByRole("button", { name: "清单文件" }));
    await act(async () => fail());
    expect(useToast.getState().errors[0]?.message).toMatch(
      new RegExp(`的改动失败：${why}，没有写入。回到 .+ 的项目页，按最新配置重算后写入`),
    );
  });

  it("写入后的撤销先开回滚预览，不直接写盘", async () => {
    const rollback = vi.spyOn(kernel, "planRollbackRecord");
    const apply = vi.spyOn(kernel, "applyPlan");
    const dock = await openDock();
    await waitFor(() => expect(applyBtn(dock)).toBeEnabled());
    fireEvent.click(applyBtn(dock));
    const toast = await screen.findByTestId("toast-host");
    fireEvent.click(within(toast).getByRole("button", { name: "预览撤销" }));
    expect(useModals.getState().modal).toMatchObject({ kind: "rollback-preview" });
    await act(async () => {});
    expect(apply).toHaveBeenCalledTimes(1);
    // 出回滚计划是弹窗的事，弹窗之外不再调一遍。
    expect(rollback.mock.calls.length).toBeLessThanOrEqual(1);
  });

  it("草稿过期时只留一个主按钮", async () => {
    const dock = await openDock();
    const projectRoot = Object.keys(useDrafts.getState().byProject)[0] as string;
    act(() => useDrafts.getState().markStale(projectRoot, true));
    const primary = within(dock)
      .getAllByRole("button")
      .filter((b) => b.className.includes("bg-cta "));
    expect(primary).toHaveLength(1);
    expect(primary[0]).toHaveTextContent("按最新配置重算");
    expect(within(dock).queryByTestId("dock-apply-btn")).not.toBeInTheDocument();
  });

  it("实际高度写进 --fc-dock-height，条消失后清掉", async () => {
    vi.stubGlobal(
      "ResizeObserver",
      class {
        constructor(private cb: ResizeObserverCallback) {}
        observe() {
          this.cb([], this as unknown as ResizeObserver);
        }
        unobserve() {}
        disconnect() {}
      },
    );
    vi.spyOn(HTMLElement.prototype, "offsetHeight", "get").mockReturnValue(321);
    const dock = await openDock();
    const style = document.documentElement.style;
    expect(style.getPropertyValue("--fc-dock-height")).toBe("321px");
    fireEvent.click(within(dock).getByRole("button", { name: "放弃改动" }));
    expect(style.getPropertyValue("--fc-dock-height")).toBe("");
    const scroller = document.querySelector("[data-project-body]") as HTMLElement;
    expect(scroller.className).toContain("pb-[calc(var(--fc-dock-height,0px)+24px)]");
  });
});
