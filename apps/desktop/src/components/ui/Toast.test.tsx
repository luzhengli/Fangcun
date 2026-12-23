import { act, fireEvent, render, screen } from "@testing-library/react";
import { createMemoryRouter, Outlet, RouterProvider } from "react-router";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { useToast } from "@/state/toast";
import { ToastHost } from "./Toast";

function renderHost() {
  const router = createMemoryRouter(
    [
      {
        path: "/",
        element: (
          <>
            <Outlet />
            <ToastHost />
          </>
        ),
        children: [
          { index: true, element: <div>一</div> },
          { path: "b", element: <div>二</div> },
        ],
      },
    ],
    { initialEntries: ["/"] },
  );
  render(<RouterProvider router={router} />);
  return router;
}

describe("提示条（7.8）", () => {
  beforeEach(() => {
    vi.useFakeTimers();
    useToast.setState({ toast: null, errors: [] });
  });
  afterEach(() => vi.useRealTimers());

  it("失败提示 role=alert，不自动消失、换页不清，与成功提示并存", async () => {
    const router = renderHost();
    act(() => {
      useToast.getState().showError("写入失败：磁盘没有变化");
      useToast.getState().show("已写入");
    });
    expect(screen.getByRole("alert")).toHaveTextContent("写入失败：磁盘没有变化");
    expect(screen.getByRole("status")).toHaveTextContent("已写入");
    // 弹窗遮罩是 z-50：常驻的失败提示在它下面，不挡弹窗底栏
    expect(screen.getByRole("alert").closest("[data-fc-toast]")?.className).toContain("z-[45]");
    expect(screen.getByRole("status").closest("[data-fc-toast]")?.className).toContain("z-[70]");
    act(() => vi.advanceTimersByTime(60_000));
    await act(() => router.navigate("/b"));
    expect(screen.getByRole("alert")).toBeInTheDocument();
    expect(screen.queryByRole("status")).not.toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "关闭" }));
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
  });

  it("「重试」先收起这条再执行；相同文字不重复叠加", () => {
    renderHost();
    const onRetry = vi.fn();
    act(() => {
      useToast.getState().showError("撤销失败", { onRetry });
      useToast.getState().showError("撤销失败", { onRetry });
    });
    expect(screen.getAllByRole("alert")).toHaveLength(1);
    fireEvent.click(screen.getByRole("button", { name: "重试" }));
    expect(onRetry).toHaveBeenCalledTimes(1);
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
  });

  it("成功提示悬停时停止计时，移开后走完剩下的时间", () => {
    renderHost();
    act(() => useToast.getState().show("已写入"));
    act(() => vi.advanceTimersByTime(5000));
    fireEvent.mouseEnter(screen.getByTestId("toast-host"));
    act(() => vi.advanceTimersByTime(60_000));
    expect(screen.getByTestId("toast-host")).toBeInTheDocument();
    fireEvent.mouseLeave(screen.getByTestId("toast-host"));
    act(() => vi.advanceTimersByTime(2999));
    expect(screen.getByTestId("toast-host")).toBeInTheDocument();
    act(() => vi.advanceTimersByTime(1));
    expect(screen.queryByTestId("toast-host")).not.toBeInTheDocument();
  });
});
