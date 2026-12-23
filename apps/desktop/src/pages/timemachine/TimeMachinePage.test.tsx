import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { createMemoryRouter, RouterProvider } from "react-router";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { kernel } from "@/ipc/commands";
import type { ActivityRecord, ProjectSummary, SettingsForm } from "@/ipc/types";
import { useModals } from "@/state/modals";
import { useToast } from "@/state/toast";
import { TimeMachinePage } from "./TimeMachinePage";

const SETTINGS: SettingsForm = {
  readOnly: false,
  snapshotDays: 14,
  snapshotKeep: 5,
  notifyDrift: false,
};

const ALPHA: ProjectSummary = {
  id: "/w/alpha",
  name: "alpha",
  path: "~/w/alpha",
  state: null,
  lastSeen: null,
  sessions: 0,
  tools: [],
  registered: true,
  missing: false,
  pending: 0,
};

function record(id: string, extra: Partial<ActivityRecord> = {}): ActivityRecord {
  return {
    id,
    at: "2026-11-13T10:42:00+08:00",
    kind: "sync",
    title: `记录 ${id}`,
    project: "/w/alpha",
    projectLabel: "alpha",
    trigger: "desktop",
    snapshot: 7,
    snapshots: [{ project: "/w/alpha", id: 7 }],
    reverts: null,
    status: "applied",
    summary: "说明",
    files: [
      { op: "add", path: "new/file", note: null },
      { op: "remove", path: "old/file", note: "移除链接" },
      { op: "read", path: "read/file", note: null },
    ],
    command: "fangcun sync",
    output: "3 处变更 · 快照 #7",
    ...extra,
  };
}

function page(url = "/timemachine") {
  const router = createMemoryRouter([{ path: "/timemachine", element: <TimeMachinePage /> }], {
    initialEntries: [url],
  });
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  render(
    <QueryClientProvider client={client}>
      <RouterProvider router={router} />
    </QueryClientProvider>,
  );
  return router;
}

const card = (id: string) => document.querySelector(`[data-record-card="${id}"]`) as HTMLElement;

beforeEach(() => {
  useModals.setState({ drawer: null, modal: null });
  useToast.setState({ toast: null, errors: [] });
  vi.spyOn(kernel, "settings").mockResolvedValue(SETTINGS);
  vi.spyOn(kernel, "projects").mockResolvedValue([ALPHA]);
  vi.spyOn(kernel, "activity").mockResolvedValue([record("a")]);
});

afterEach(() => {
  vi.restoreAllMocks();
});

describe("时光机（V1-34）", () => {
  it("单项目的记录也先打开回滚预览，页面自己不出计划、不写入", async () => {
    const planRollback = vi.spyOn(kernel, "planRollbackRecord");
    const apply = vi.spyOn(kernel, "applyPlan");
    page();
    await screen.findByText("记录 a");
    expect(screen.queryByRole("button", { name: "一键回滚" })).not.toBeInTheDocument();
    const preview = within(card("a")).getByRole("button", { name: "预览回滚" });
    // 能不能写要等设置和启动时的设置状态都读到。
    await waitFor(() => expect(preview).toBeEnabled());
    fireEvent.click(preview);
    expect(useModals.getState().modal).toMatchObject({ kind: "rollback-preview", recordId: "a" });
    expect(planRollback).not.toHaveBeenCalled();
    expect(apply).not.toHaveBeenCalled();
  });

  it("记录能展开看写入了哪些文件，↩ 也能展开", async () => {
    page();
    await screen.findByText("记录 a");
    expect(screen.queryByText("new/file")).not.toBeInTheDocument();
    fireEvent.click(within(card("a")).getByText("记录 a"));
    expect(within(card("a")).getByText("写入了哪些文件")).toBeInTheDocument();
    expect(within(card("a")).getByText("new/file").closest("li")).toHaveTextContent("新增");
    expect(within(card("a")).getByText("old/file").closest("li")).toHaveTextContent("删除");
    expect(within(card("a")).getByText("read/file").closest("li")).toHaveTextContent("只读");
    expect(card("a")).toHaveTextContent("fangcun sync");
    fireEvent.keyDown(card("a").querySelector("[data-list-row]") as HTMLElement, { key: "Enter" });
    expect(screen.queryByText("new/file")).not.toBeInTheDocument();
  });

  it("没有快照的记录写「涉及的文件」，快照列是「—」，不给回滚", async () => {
    vi.spyOn(kernel, "activity").mockResolvedValue([
      record("c", { snapshot: null, snapshots: [], status: "read-only", kind: "checkup" }),
    ]);
    page();
    await screen.findByText("记录 c");
    expect(card("c")).toHaveTextContent("—");
    expect(card("c")).toHaveTextContent("只读");
    expect(within(card("c")).queryByRole("button", { name: "预览回滚" })).not.toBeInTheDocument();
    fireEvent.click(within(card("c")).getByText("记录 c"));
    expect(within(card("c")).getByText("涉及的文件")).toBeInTheDocument();
  });

  it("跨范围的记录写全快照号", async () => {
    vi.spyOn(kernel, "activity").mockResolvedValue([
      record("m", {
        snapshots: [
          { project: "/w/alpha", id: 7 },
          { project: null, id: 3 },
        ],
      }),
    ]);
    page();
    await screen.findByText("记录 m");
    expect(card("m")).toHaveTextContent("#7 · #3");
  });

  it("不可撤销的记录没有回退命令时不编一个", async () => {
    vi.spyOn(kernel, "activity").mockResolvedValue([
      record("x", { irrevocableReason: "已提交到本地源仓库" }),
      record("y", { irrevocableReason: "已提交", revertHint: "git -C '/r' revert abc1234" }),
    ]);
    page();
    await screen.findByText("记录 x");
    expect(card("x")).toHaveTextContent("已提交到本地源仓库");
    expect(within(card("x")).queryByRole("button")).toBeInTheDocument();
    expect(within(card("x")).queryByRole("button", { name: /复制/ })).not.toBeInTheDocument();
    expect(within(card("x")).queryByRole("button", { name: "预览回滚" })).not.toBeInTheDocument();
    expect(within(card("y")).getByRole("button", { name: "复制回退命令" })).toBeInTheDocument();
  });

  it("复制不了回退命令时不说已复制", async () => {
    vi.spyOn(kernel, "activity").mockResolvedValue([
      record("y", { irrevocableReason: "已提交", revertHint: "git -C '/r' revert abc1234" }),
    ]);
    page();
    await screen.findByText("记录 y");
    fireEvent.click(within(card("y")).getByRole("button", { name: "复制回退命令" }));
    await waitFor(() =>
      expect(useToast.getState().errors[0]?.message).toBe(
        "复制失败，请手动复制：git -C '/r' revert abc1234",
      ),
    );
    expect(useToast.getState().toast).toBeNull();
  });

  it("待处理的记录给「去收件箱」", async () => {
    vi.spyOn(kernel, "activity").mockResolvedValue([
      record("p", { status: "pending", kind: "drift", snapshot: null, snapshots: [] }),
    ]);
    page();
    await screen.findByText("记录 p");
    expect(card("p")).toHaveTextContent("待处理");
    expect(within(card("p")).getByRole("button", { name: "去收件箱" })).toBeInTheDocument();
  });

  it("读取中不显示结论", async () => {
    vi.spyOn(kernel, "activity").mockImplementation(() => new Promise(() => {}));
    page();
    expect(await screen.findByText("正在读取时光机记录…")).toBeInTheDocument();
    expect(screen.queryByText("还没有记录")).not.toBeInTheDocument();
  });

  it("读取失败写原因并给重试", async () => {
    const activity = vi.spyOn(kernel, "activity").mockRejectedValue(new Error("记录文件无权读取"));
    page();
    expect(await screen.findByRole("alert")).toHaveTextContent("记录文件无权读取");
    expect(screen.queryByText("还没有记录")).not.toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "重试" }));
    await waitFor(() => expect(activity).toHaveBeenCalledTimes(2));
  });

  it("空和筛选后为空分开写", async () => {
    vi.spyOn(kernel, "activity").mockResolvedValue([]);
    page();
    expect(await screen.findByText("还没有记录")).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "回滚记录" }));
    expect(await screen.findByText("这个筛选下没有记录")).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "清除筛选" }));
    expect(await screen.findByText("还没有记录")).toBeInTheDocument();
  });

  it("?project 传给内核，?record 展开并定位那一条", async () => {
    const activity = vi.spyOn(kernel, "activity").mockResolvedValue([record("a"), record("b")]);
    const scroll = vi.fn();
    Element.prototype.scrollIntoView = scroll;
    page("/timemachine?project=%2Fw%2Falpha&record=b");
    await screen.findByText("记录 b");
    expect(activity).toHaveBeenCalledWith({ kind: null, project: "/w/alpha" });
    expect(within(card("b")).getByText("new/file")).toBeInTheDocument();
    expect(within(card("a")).queryByText("new/file")).not.toBeInTheDocument();
    await waitFor(() => expect(scroll).toHaveBeenCalled());
    expect(scroll.mock.contexts[0]).toBe(card("b"));
  });

  it("?record 指的记录不在列表里时写明", async () => {
    page("/timemachine?record=zzz");
    await screen.findByText("记录 a");
    expect(screen.getByRole("status")).toHaveTextContent("没有找到对应记录");
  });

  it("保留规则取设置里的值，设置没读到时不写数字", async () => {
    vi.spyOn(kernel, "settings").mockImplementation(() => new Promise(() => {}));
    page();
    await screen.findByText("记录 a");
    expect(screen.queryByText(/快照保留/)).not.toBeInTheDocument();
  });
});
