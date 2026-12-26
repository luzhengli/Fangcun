import { fireEvent, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { kernel } from "@/ipc/commands";
import { useModals } from "@/state/modals";
import {
  makeContext,
  makeItem,
  makeProject,
  mockKernel,
  ROOT,
  renderProject,
  resetStores,
} from "./testKit";

const WELCOME = /接入第一个项目/;

describe("项目页：读取中、失败、空", () => {
  beforeEach(resetStores);
  afterEach(() => vi.restoreAllMocks());

  it("项目列表还没读完时写在读什么，不出欢迎页", async () => {
    mockKernel({ projects: null });
    vi.spyOn(kernel, "projects").mockReturnValue(new Promise(() => {}));
    renderProject();
    expect(await screen.findByText("正在读取项目列表…")).toBeInTheDocument();
    expect(screen.queryByText(WELCOME)).not.toBeInTheDocument();
  });

  it("项目列表读取失败写原因和重试，不落到欢迎页", async () => {
    mockKernel({ projects: null });
    const projects = vi
      .spyOn(kernel, "projects")
      .mockRejectedValueOnce(new Error("projects.toml 第 3 行无法解析"))
      .mockResolvedValue([makeProject()]);
    renderProject();
    const main = within(await screen.findByRole("main"));
    const alert = await main.findByRole("alert");
    expect(alert).toHaveTextContent("读取项目列表失败：projects.toml 第 3 行无法解析");
    expect(screen.queryByText(WELCOME)).not.toBeInTheDocument();

    fireEvent.click(within(alert).getByRole("button", { name: "重试" }));
    await screen.findByTestId("budget-strip");
    expect(projects).toHaveBeenCalledTimes(2);
  });

  it("读到了且没有接入的项目时才是欢迎页", async () => {
    mockKernel({ projects: [] });
    renderProject();
    expect((await screen.findAllByText(WELCOME)).length).toBeGreaterThan(0);
  });

  it("上下文读取中写在读什么", async () => {
    mockKernel({ context: null });
    vi.spyOn(kernel, "effectiveContext").mockReturnValue(new Promise(() => {}));
    renderProject();
    expect(await screen.findByText("正在读取项目上下文…")).toBeInTheDocument();
    expect(screen.queryByTestId("budget-strip")).not.toBeInTheDocument();
  });

  it("上下文读取失败写原因和重试，重试后出内容", async () => {
    mockKernel({ context: null });
    vi.spyOn(kernel, "effectiveContext")
      .mockRejectedValueOnce(new Error("fangcun.toml 第 2 行无法解析"))
      .mockResolvedValue(makeContext([makeItem({ name: "tdd" })]));
    renderProject();
    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent("读取项目上下文失败：fangcun.toml 第 2 行无法解析");
    fireEvent.click(screen.getByRole("button", { name: "重试" }));
    await waitFor(() => expect(document.querySelector('[data-item-row="tdd"]')).not.toBeNull());
  });

  it("什么都没读到时给空态和一个动作", async () => {
    mockKernel({});
    renderProject();
    expect(
      await screen.findByText("Claude Code 在这个项目里没有读到指令、Skills 或 MCP"),
    ).toBeInTheDocument();
    expect(screen.queryByText("当前筛选条件下没有匹配项")).not.toBeInTheDocument();
  });

  it("体检结果没读到时，「待处理」写原因，不说没有", async () => {
    mockKernel({ context: makeContext([makeItem({ name: "tdd" })]) });
    vi.mocked(kernel.checkup).mockRejectedValue(new Error("读不到会话目录"));
    renderProject();
    await screen.findByTestId("budget-strip");
    fireEvent.click(screen.getByTestId("project-filter-issues"));
    expect(await screen.findByText("读取体检结果失败：读不到会话目录")).toBeInTheDocument();
    expect(screen.queryByText("没有待处理的项")).toBeNull();
    expect(screen.getByTestId("project-filter-issues")).toHaveTextContent(/^待处理$/);
  });

  it("筛选后为空写明筛的是什么，动作是清除筛选", async () => {
    mockKernel({ context: makeContext([makeItem({ name: "tdd" })]) });
    renderProject();
    await screen.findByTestId("budget-strip");

    fireEvent.click(screen.getByTestId("project-filter-issues"));
    expect(await screen.findByText("没有待处理的项")).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "清除筛选" }));
    expect(document.querySelector('[data-item-row="tdd"]')).not.toBeNull();

    fireEvent.change(screen.getByRole("textbox"), { target: { value: "zzz" } });
    expect(screen.getByText("没有匹配「zzz」的项")).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "清除筛选" }));
    expect(document.querySelector('[data-item-row="tdd"]')).not.toBeNull();
  });

  it("登记的目录不存在时说明并给移出管理列表，不去读上下文", async () => {
    mockKernel({ projects: [makeProject({ missing: true, state: null })] });
    const read = vi.mocked(kernel.effectiveContext);
    renderProject();
    expect(await screen.findByText("项目目录不存在")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "添加" })).toBeDisabled();

    fireEvent.click(screen.getByRole("button", { name: "移出管理列表" }));
    expect(useModals.getState().modal).toEqual({
      kind: "unregister",
      projectRoot: ROOT,
      projectName: "demo",
      projectPath: "~/code/demo",
    });
    expect(read).not.toHaveBeenCalled();
  });

  it("设置文件启动时没读出来、改好还没重启：按钮仍锁着，写明怎么放开", async () => {
    mockKernel({});
    vi.spyOn(kernel, "settingsIssue").mockResolvedValue("解析 ~/.fangcun/settings.toml 失败");
    renderProject();
    await screen.findByTestId("budget-strip");
    const add = screen.getByRole("button", { name: "添加" });
    await waitFor(() =>
      expect(add.getAttribute("title")).toMatch(/退出方寸（⌘Q）再打开.*在设置里/),
    );
    expect(add).toBeDisabled();
    expect(screen.getByRole("button", { name: "调整项目预算" })).toBeDisabled();
  });
});
