import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { createMemoryRouter, RouterProvider } from "react-router";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { kernel } from "@/ipc/commands";
import { fixtureStore, resetFixtures } from "@/ipc/fixtures/store";
import { useToast } from "@/state/toast";
import { useUi } from "@/state/ui";
import { Sidebar } from "./Sidebar";

function renderSidebar() {
  const router = createMemoryRouter([{ path: "*", element: <Sidebar /> }]);
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  render(
    <QueryClientProvider client={client}>
      <RouterProvider router={router} />
    </QueryClientProvider>,
  );
  return screen.getByRole("complementary", { name: "主导航" });
}

function renderSidebarWithClient() {
  const router = createMemoryRouter([{ path: "*", element: <Sidebar /> }]);
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  render(
    <QueryClientProvider client={client}>
      <RouterProvider router={router} />
    </QueryClientProvider>,
  );
  return { client, aside: screen.getByRole("complementary", { name: "主导航" }) };
}

const never = () => new Promise<never>(() => {});

describe("侧栏（7.7）", () => {
  beforeEach(() => {
    resetFixtures("daily");
    useUi.setState({ sidebarMobileOpen: false, sidebarCollapsed: false });
    useToast.setState({ toast: null, errors: [] });
    vi.spyOn(kernel, "settings").mockImplementation(async () => fixtureStore.settings());
    vi.spyOn(kernel, "projects").mockImplementation(async () => fixtureStore.projects());
    vi.spyOn(kernel, "checkup").mockImplementation(async () => fixtureStore.checkup());
    vi.spyOn(kernel, "globalOverview").mockImplementation(async (t) =>
      fixtureStore.globalOverview(t),
    );
    vi.spyOn(kernel, "activity").mockImplementation(async (f) => fixtureStore.activity(f));
  });
  afterEach(() => vi.restoreAllMocks());

  it("读取中不显示计数，也不说没有项目", () => {
    vi.spyOn(kernel, "projects").mockImplementation(never);
    vi.spyOn(kernel, "checkup").mockImplementation(never);
    vi.spyOn(kernel, "globalOverview").mockImplementation(never);
    const aside = renderSidebar();
    expect(within(aside).queryByTestId("sidebar-inbox-badge")).not.toBeInTheDocument();
    expect(within(aside).queryByTestId("sidebar-shared-badge")).not.toBeInTheDocument();
    expect(within(aside).queryByText("还没有接入的项目")).not.toBeInTheDocument();
    expect(aside).not.toHaveTextContent("0");
  });

  it("读取失败显示「—」并在 title 写原因", async () => {
    vi.spyOn(kernel, "checkup").mockRejectedValue(new Error("扫描失败"));
    vi.spyOn(kernel, "projects").mockRejectedValue(new Error("清单坏了"));
    const aside = renderSidebar();
    const badge = await within(aside).findByTestId("sidebar-inbox-badge");
    await waitFor(() => expect(badge).toHaveTextContent("—"));
    expect(badge).toHaveAttribute("title", "扫描失败");
    expect(await within(aside).findByText(/项目列表读取失败/)).toBeInTheDocument();
    expect(within(aside).queryByText("还没有接入的项目")).not.toBeInTheDocument();
  });

  it("底部两项写文字；时光机不带数字；项目状态点有名称", async () => {
    const aside = renderSidebar();
    await within(aside).findByText("evals_studio");
    expect(within(aside).getByRole("button", { name: "重新体检" })).toHaveTextContent("重新体检");
    expect(within(aside).getByRole("button", { name: "设置" })).toHaveTextContent("设置⌘,");
    expect(within(aside).getByRole("button", { name: "时光机" }).textContent).toBe("时光机");
    const row = aside.querySelector('[data-project-nav="evals_studio"]') as HTMLElement;
    expect(within(row).getByRole("img").getAttribute("aria-label")).toBeTruthy();
  });

  it("重新体检失败走 showError，带重试", async () => {
    vi.spyOn(kernel, "rescan").mockRejectedValue(new Error("读不了目录"));
    const aside = renderSidebar();
    fireEvent.click(within(aside).getByRole("button", { name: "重新体检" }));
    await waitFor(() => expect(useToast.getState().errors).toHaveLength(1));
    expect(useToast.getState().errors[0]?.message).toBe("重新体检失败：读不了目录");
    expect(useToast.getState().errors[0]?.onRetry).toBeTypeOf("function");
  });

  it("收起样式从 960 起生效，和抽屉的 max-[960px] 互补", () => {
    useUi.setState({ sidebarCollapsed: true });
    const aside = renderSidebar();
    // `max-[960px]` 是小于 960；顶栏在 960 起显示「展开侧栏」，侧栏这时也要收起。
    expect(aside.className).toContain("min-[960px]:w-0");
    expect(aside.innerHTML + aside.className).not.toContain("min-[961px]");
  });

  it("窄窗收起时不带阴影", async () => {
    const aside = renderSidebar();
    expect(aside.className).not.toContain("shadow-pop");
    useUi.setState({ sidebarMobileOpen: true });
    await waitFor(() => expect(aside.className).toContain("max-[960px]:shadow-pop"));
  });

  const failAll = () => {
    vi.spyOn(kernel, "projects").mockRejectedValue(new Error("清单坏了"));
    vi.spyOn(kernel, "checkup").mockRejectedValue(new Error("扫描失败"));
    vi.spyOn(kernel, "globalOverview").mockRejectedValue(new Error("解析失败"));
  };

  it("读过是空的、刷新失败：按读取失败呈现，不说没有", async () => {
    resetFixtures("empty");
    const empty = fixtureStore.globalOverview("claude-code");
    vi.spyOn(kernel, "projects").mockResolvedValue([]);
    vi.spyOn(kernel, "checkup").mockResolvedValue({ ...fixtureStore.checkup(), findings: [] });
    vi.spyOn(kernel, "globalOverview").mockResolvedValue({ ...empty, rows: [] });
    const { client, aside } = renderSidebarWithClient();
    await within(aside).findByText("还没有接入的项目");
    failAll();
    await act(() => client.refetchQueries());
    expect(await within(aside).findByText(/项目列表读取失败/)).toBeInTheDocument();
    expect(within(aside).queryByText("还没有接入的项目")).toBeNull();
    for (const id of ["sidebar-inbox-badge", "sidebar-shared-badge"]) {
      expect(within(aside).getByTestId(id)).toHaveTextContent("—");
    }
    expect(aside).not.toHaveTextContent("0");
  });

  it("有旧数据时刷新失败：保留列表和数字，并标出这次没读到", async () => {
    const { client, aside } = renderSidebarWithClient();
    await within(aside).findByText("evals_studio");
    const badge = await within(aside).findByTestId("sidebar-inbox-badge");
    const before = badge.textContent;
    failAll();
    await act(() => client.refetchQueries());
    expect(await within(aside).findByText(/这次没读到项目列表/)).toBeInTheDocument();
    expect(within(aside).getByText("evals_studio")).toBeInTheDocument();
    expect(badge.textContent).toBe(before);
    expect(within(aside).getAllByRole("img", { name: "这次没读到" }).length).toBeGreaterThan(0);
  });

  it("重新体检成功后记一次，收件箱据此清掉处理过的行", async () => {
    vi.spyOn(kernel, "rescan").mockImplementation(async () => fixtureStore.checkup());
    const before = useUi.getState().rescanCount;
    const aside = renderSidebar();
    fireEvent.click(within(aside).getByRole("button", { name: "重新体检" }));
    await waitFor(() => expect(useUi.getState().rescanCount).toBe(before + 1));
  });
});
