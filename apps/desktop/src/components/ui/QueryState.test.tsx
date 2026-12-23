import { act, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { EmptyState } from "./EmptyState";
import { combineQueries, type QueryLike, QueryState } from "./QueryState";

function q<T>(over: Partial<QueryLike<T>>): QueryLike<T> {
  return { data: undefined, error: null, isError: false, refetch: vi.fn(), ...over };
}

function view(query: QueryLike<string[]>) {
  return (
    <QueryState
      query={query}
      loadingText="正在扫描本机…"
      errorTitle="读取列表失败"
      isEmpty={(list) => list.length === 0}
      empty={<EmptyState title="本机没有技能" />}
    >
      {(list) => <ul>{list.join("、")}</ul>}
    </QueryState>
  );
}

describe("QueryState（7.7）", () => {
  afterEach(() => vi.useRealTimers());

  it("读取中 400ms 内留白并标 aria-busy，之后写正在做什么，不出现空态", () => {
    vi.useFakeTimers();
    const { container } = render(view(q({})));
    expect(container.querySelector('[aria-busy="true"]')).toBeInTheDocument();
    expect(container.textContent).toBe("");
    act(() => vi.advanceTimersByTime(399));
    expect(container.textContent).toBe("");
    act(() => vi.advanceTimersByTime(1));
    expect(container.textContent).toBe("正在扫描本机…");
    expect(screen.queryByText("本机没有技能")).not.toBeInTheDocument();
  });

  it("读取失败写哪一步、内核原因和「重试」，不落到空态", () => {
    const refetch = vi.fn();
    render(view(q({ isError: true, error: new Error("清单解析失败"), refetch })));
    const alert = screen.getByRole("alert");
    expect(alert).toHaveTextContent("读取列表失败");
    expect(alert).toHaveTextContent("清单解析失败");
    expect(screen.queryByText("本机没有技能")).not.toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "重试" }));
    expect(refetch).toHaveBeenCalledTimes(1);
  });

  it("刷新失败保留旧数据，顶部写明是上次的结果并带「重试」", () => {
    const refetch = vi.fn();
    render(view(q({ data: ["tdd"], isError: true, error: new Error("超时"), refetch })));
    expect(screen.getByRole("list")).toHaveTextContent("tdd");
    expect(screen.getByText(/上次读到的结果/)).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "重试" }));
    expect(refetch).toHaveBeenCalledTimes(1);
  });

  it("空数据显示 EmptyState；旧的空数据刷新失败时显示失败，不下「没有」的结论", () => {
    const { rerender } = render(view(q({ data: [] })));
    expect(screen.getByText("本机没有技能")).toBeInTheDocument();
    rerender(view(q({ data: [], isError: true, error: new Error("超时") })));
    expect(screen.queryByText("本机没有技能")).not.toBeInTheDocument();
    expect(screen.getByRole("alert")).toHaveTextContent("超时");
  });

  it("占位数据为空时按读取中处理", () => {
    const { container } = render(view(q({ data: [], isPlaceholderData: true })));
    expect(screen.queryByText("本机没有技能")).not.toBeInTheDocument();
    expect(container.querySelector('[aria-busy="true"]')).toBeInTheDocument();
  });

  it("combineQueries：全部有数据才给内容；一个失败只重试失败的那个", () => {
    const ok = q<number>({ data: 1 });
    const bad = q<string>({ isError: true, error: new Error("坏了") });
    const merged = combineQueries(ok, bad);
    expect(merged.data).toBeUndefined();
    expect(merged.isError).toBe(true);
    void merged.refetch();
    expect(bad.refetch).toHaveBeenCalled();
    expect(ok.refetch).not.toHaveBeenCalled();
    expect(combineQueries(ok, q<string>({ data: "a" })).data).toEqual([1, "a"]);
  });

  it("EmptyState 最多一个动作", () => {
    const onClick = vi.fn();
    render(<EmptyState title="没有匹配「abc」的项" action={{ label: "清除筛选", onClick }} />);
    expect(screen.getAllByRole("button")).toHaveLength(1);
    fireEvent.click(screen.getByRole("button", { name: "清除筛选" }));
    expect(onClick).toHaveBeenCalled();
  });
});
