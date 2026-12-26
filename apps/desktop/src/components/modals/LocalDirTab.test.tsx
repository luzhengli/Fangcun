/** 「添加技能或 MCP」的「本机目录」页签：列出只读，勾选后出计划，应用同一份计划。 */
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { MemoryRouter } from "react-router";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { ToastHost } from "@/components/ui/Toast";
import { IpcError } from "@/ipc/client";
import { kernel } from "@/ipc/commands";
import type { Applied, LocalDirScan, LocalDirSkill, LocalSourceInfo } from "@/ipc/types";
import { DEMO, libraryOverview, plan, project, SETTINGS } from "@/pages/shared/testData";
import { useModals } from "@/state/modals";
import { useToast } from "@/state/toast";
import { AddAssetModal, type AddAssetModalProps } from "./AddAssetModal";

const APPLIED: Applied = { snapshots: [7], record: "rec-7" };

function skill(name: string, path = `skills/${name}`, blocked: string | null = null) {
  return { name, description: `${name || "无名"}的说明`, path, blocked } satisfies LocalDirSkill;
}

const SKILLS = [
  skill("release-notes"),
  skill("sql-review"),
  skill("", "drafts", "SKILL.md 里没有写 name，不能加入"),
];

function scanOf(dir: string, extra: Partial<LocalDirScan> = {}): LocalDirScan {
  return {
    dir,
    source: dir.split("/").pop() ?? "skills",
    registered: false,
    skills: SKILLS,
    ...extra,
  };
}

function setup(sources: LocalSourceInfo[] = []) {
  let nextPlan = 1;
  vi.spyOn(kernel, "projects").mockResolvedValue([project(DEMO, "demo")]);
  vi.spyOn(kernel, "settings").mockResolvedValue(SETTINGS);
  vi.spyOn(kernel, "secrets").mockResolvedValue([]);
  vi.spyOn(kernel, "libraryOverview").mockResolvedValue(libraryOverview([]));
  vi.spyOn(kernel, "localSources").mockResolvedValue(sources);
  return {
    scan: vi.spyOn(kernel, "scanLocalDir").mockImplementation(async (dir) => scanOf(dir)),
    planDir: vi
      .spyOn(kernel, "planAddFromDir")
      .mockImplementation(async (_root, _dir, _source, paths) =>
        plan(nextPlan++, `加入 ${paths.length} 项`),
      ),
    addSource: vi.spyOn(kernel, "addLocalSource"),
    pick: vi.spyOn(kernel, "pickDirectory").mockResolvedValue("/w/team"),
    apply: vi.spyOn(kernel, "applyPlan").mockResolvedValue(APPLIED),
  };
}

function open(props: Partial<AddAssetModalProps> = {}) {
  const client = new QueryClient({
    defaultOptions: { queries: { staleTime: Number.POSITIVE_INFINITY, retry: false } },
  });
  const onClose = vi.fn();
  render(
    <QueryClientProvider client={client}>
      <MemoryRouter initialEntries={["/shared"]}>
        <AddAssetModal
          defaultProjectRoot={DEMO}
          defaultTab="local-dir"
          onClose={onClose}
          {...props}
        />
        <ToastHost />
      </MemoryRouter>
    </QueryClientProvider>,
  );
  return { onClose };
}

const primary = () => screen.getByTestId("add-asset-submit") as HTMLButtonElement;
const ready = (label: string) =>
  waitFor(() => {
    expect(primary()).toHaveTextContent(label);
    expect(primary()).toBeEnabled();
  });
const pathInput = () => screen.getByRole("textbox", { name: "粘贴或输入目录路径" });
const nameInput = () => screen.getByRole("textbox", { name: "来源名称" }) as HTMLInputElement;
const type = (el: HTMLElement, value: string) => fireEvent.change(el, { target: { value } });
const boxes = () => screen.getAllByRole("checkbox") as HTMLInputElement[];
const box = (path: string) =>
  within(
    screen.getByText(path, { selector: "span.font-mono" }).closest("label") as HTMLElement,
  ).getByRole("checkbox") as HTMLInputElement;

async function list(dir: string) {
  type(await screen.findByRole("textbox", { name: "粘贴或输入目录路径" }), dir);
  fireEvent.keyDown(pathInput(), { key: "Enter" });
  await screen.findByText(/共 \d+ 个技能/);
}

beforeEach(() => {
  useModals.setState({ drawer: null, modal: null });
  useToast.setState({ toast: null, errors: [] });
});
afterEach(() => {
  vi.restoreAllMocks();
});

const paste = (value: string) =>
  fireEvent.input(pathInput(), { target: { value }, inputType: "insertFromPaste" });

describe("本机目录：列出与写入", () => {
  it.each([
    ["/w/team", "/w/team"],
    ["  ~/team skills\n", "~/team skills"],
    ["'/w/my skills'", "/w/my skills"],
  ])("粘贴完整路径直接列出，不用按回车：%s", async (text, dir) => {
    const spies = setup();
    open();
    await screen.findByText("未选择目录");
    paste(text);
    await screen.findByText(/共 \d+ 个技能/);
    expect(spies.scan).toHaveBeenCalledExactlyOnceWith(dir);
    expect(screen.getByRole("button", { name: "列出" })).toBeDisabled();
  });

  it("手打的路径点「列出」才列；粘贴的半截路径不自动列", async () => {
    const spies = setup();
    open();
    await screen.findByText("未选择目录");
    const button = screen.getByRole("button", { name: "列出" });
    expect(button).toBeDisabled();
    paste("team");
    type(pathInput(), "/w/team");
    expect(spies.scan).not.toHaveBeenCalled();
    expect(screen.getByText("还没列出技能，先点「列出」")).toBeInTheDocument();
    fireEvent.click(button);
    await screen.findByText(/共 \d+ 个技能/);
    expect(spies.scan).toHaveBeenCalledExactlyOnceWith("/w/team");
  });

  it("改了路径还没列出时不能安装旧目录里的技能", async () => {
    const spies = setup();
    open();
    await list("/w/team");
    fireEvent.click(box("skills/sql-review"));
    await ready("安装 sql-review");
    type(pathInput(), "/w/other");
    expect(primary()).toBeDisabled();
    expect(screen.getByText("路径已更改，先点「列出」")).toBeInTheDocument();
    fireEvent.click(primary());
    expect(spies.apply).not.toHaveBeenCalled();
    // 改回来就恢复，勾选还在。
    type(pathInput(), "/w/team");
    await ready("安装 sql-review");
  });

  it("选目录后直接列出，勾两项写入同一份计划", async () => {
    const spies = setup();
    const { onClose } = open();
    expect(await screen.findByText("未选择目录")).toBeInTheDocument();
    expect(primary()).toBeDisabled();
    expect(await screen.findByText("先选择目录")).toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: "选择目录…" }));
    expect(await screen.findByText("共 3 个技能，已选 0 个")).toBeInTheDocument();
    expect(spies.pick).toHaveBeenCalledWith("选择放技能的目录");
    expect(spies.scan.mock.calls).toEqual([["/w/team"]]);
    expect(pathInput()).toHaveValue("/w/team");
    expect(screen.getByText("至少勾选 1 个技能")).toBeInTheDocument();
    expect(spies.planDir).not.toHaveBeenCalled();

    fireEvent.click(box("skills/sql-review"));
    await ready("安装 sql-review");
    fireEvent.click(box("skills/release-notes"));
    await ready("安装 2 个技能");
    expect(screen.getByText("共 3 个技能，已选 2 个")).toBeInTheDocument();
    expect(spies.planDir).toHaveBeenLastCalledWith(DEMO, "/w/team", "team", [
      "skills/release-notes",
      "skills/sql-review",
    ]);
    expect(spies.apply).not.toHaveBeenCalled();

    fireEvent.click(primary());
    await waitFor(() => expect(onClose).toHaveBeenCalled());
    expect(spies.apply.mock.calls[0]?.[0]).toMatchObject({ id: 2 });
    expect(useToast.getState().toast?.message).toContain("已安装 2 个技能到 demo");
    // 登记来源在计划里，界面不另调。
    expect(spies.addSource).not.toHaveBeenCalled();
  });

  it("取消选目录不动，选目录出错写在弹窗里", async () => {
    const spies = setup();
    spies.pick.mockResolvedValueOnce(null);
    open();
    const button = await screen.findByRole("button", { name: "选择目录…" });
    await act(async () => fireEvent.click(button));
    expect(screen.getByText("未选择目录")).toBeInTheDocument();
    expect(spies.scan).not.toHaveBeenCalled();
    spies.pick.mockRejectedValueOnce(new IpcError({ code: "internal", message: "对话框打不开" }));
    fireEvent.click(button);
    expect(await screen.findByRole("alert")).toHaveTextContent("选择目录失败：对话框打不开");
  });

  it("粘贴路径按回车列出，失焦不触发", async () => {
    const spies = setup();
    open();
    type(await screen.findByRole("textbox", { name: "粘贴或输入目录路径" }), " ~/team ");
    fireEvent.blur(pathInput());
    expect(spies.scan).not.toHaveBeenCalled();
    fireEvent.keyDown(pathInput(), { key: "Enter" });
    expect(await screen.findByText("共 3 个技能，已选 0 个")).toBeInTheDocument();
    expect(spies.scan.mock.calls).toEqual([["~/team"]]);
    // 同一个目录再回车只重读，已选的不清。
    fireEvent.click(box("skills/sql-review"));
    fireEvent.keyDown(pathInput(), { key: "Enter" });
    await waitFor(() => expect(spies.scan).toHaveBeenCalledTimes(2));
    await ready("安装 sql-review");
    expect(box("skills/sql-review")).toBeChecked();
  });

  it("点用过的目录直接列出；不在原处的点不了；登记过的不问来源名", async () => {
    const spies = setup([
      { name: "mine", path: "~/code/mine", exists: true },
      { name: "gone", path: "~/code/gone", exists: false },
    ]);
    spies.scan.mockImplementation(async (dir) => scanOf(dir, { source: "mine", registered: true }));
    open();
    expect(await screen.findByText("用过的目录")).toBeInTheDocument();
    const gone = screen.getByRole("button", { name: /~\/code\/gone/ });
    expect(gone).toBeDisabled();
    expect(gone).toHaveTextContent("已不在原处");
    fireEvent.click(screen.getByRole("button", { name: /~\/code\/mine/ }));
    expect(await screen.findByText("共 3 个技能，已选 0 个")).toBeInTheDocument();
    expect(spies.scan.mock.calls).toEqual([["~/code/mine"]]);
    expect(screen.queryByRole("textbox", { name: "来源名称" })).not.toBeInTheDocument();
    fireEvent.click(box("skills/release-notes"));
    await ready("安装 release-notes");
    expect(spies.planDir).toHaveBeenLastCalledWith(DEMO, "~/code/mine", "mine", [
      "skills/release-notes",
    ]);
  });

  it("不能加入的写原因、勾不上；全选跳过它，清空后回到没选", async () => {
    setup();
    open();
    await list("/w/team");
    expect(boxes()[2]).toBeDisabled();
    expect(screen.getByText("SKILL.md 里没有写 name，不能加入")).toBeInTheDocument();
    // 没写名称的用位置当标题，只写一遍。
    expect(screen.getAllByText("drafts")).toHaveLength(1);
    fireEvent.click(screen.getByRole("button", { name: "全选" }));
    expect(boxes().map((b) => b.checked)).toEqual([true, true, false]);
    expect(screen.getByRole("button", { name: "全选" })).toBeDisabled();
    await ready("安装 2 个技能");
    fireEvent.click(screen.getByRole("button", { name: "清空选择" }));
    expect(boxes().map((b) => b.checked)).toEqual([false, false, false]);
    expect(primary()).toBeDisabled();
    expect(screen.queryByText(/fangcun\.toml#/)).not.toBeInTheDocument();
  });

  it("同名的两份只能选一份，全选取第一份", async () => {
    const spies = setup();
    spies.scan.mockImplementation(async (dir) =>
      scanOf(dir, { skills: [skill("dup", "a/dup"), skill("dup", "b/dup")] }),
    );
    open();
    await list("/w/team");
    fireEvent.click(box("a/dup"));
    fireEvent.click(box("b/dup"));
    expect(boxes().map((b) => b.checked)).toEqual([false, true]);
    await ready("安装 dup");
    expect(spies.planDir).toHaveBeenLastCalledWith(DEMO, "/w/team", "team", ["b/dup"]);
    fireEvent.click(screen.getByRole("button", { name: "全选" }));
    expect(boxes().map((b) => b.checked)).toEqual([true, false]);
    await waitFor(() =>
      expect(spies.planDir).toHaveBeenLastCalledWith(DEMO, "/w/team", "team", ["a/dup"]),
    );
  });

  it("来源名不合规时禁用并写原因；改名停手后才出计划，期间旧计划不能应用", async () => {
    const spies = setup();
    open();
    await list("/w/team");
    fireEvent.click(box("skills/sql-review"));
    await ready("安装 sql-review");
    expect(nameInput().value).toBe("team");
    expect(screen.getByText(/清单里写作 local:team，/)).toBeInTheDocument();

    for (const bad of ["团队 库", ".hidden", "-x"]) {
      type(nameInput(), bad);
      expect(primary()).toBeDisabled();
      expect(
        screen.getByText("只能用字母、数字和 - _ .，不能以 . 或 - 开头。"),
      ).toBeInTheDocument();
    }
    type(nameInput(), "");
    expect(primary()).toBeDisabled();
    expect(screen.getByText("填来源名称")).toBeInTheDocument();

    const before = spies.planDir.mock.calls.length;
    for (const value of ["t", "te", "team-b"]) type(nameInput(), value);
    expect(primary()).toBeDisabled();
    fireEvent.click(primary());
    expect(spies.apply).not.toHaveBeenCalled();
    await ready("安装 sql-review");
    expect(spies.planDir.mock.calls.slice(before)).toEqual([
      [DEMO, "/w/team", "team-b", ["skills/sql-review"]],
    ]);
  });

  it("扫描报错写原因，重试后列出", async () => {
    const spies = setup();
    spies.scan.mockRejectedValueOnce(
      new IpcError({ code: "source", message: "不能将系统目录添加为本地来源" }),
    );
    open();
    type(await screen.findByRole("textbox", { name: "粘贴或输入目录路径" }), "/etc");
    fireEvent.keyDown(pathInput(), { key: "Enter" });
    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent("无法读取此目录：不能将系统目录添加为本地来源");
    expect(primary()).toBeDisabled();
    fireEvent.click(within(alert).getByRole("button", { name: "重试" }));
    expect(await screen.findByText("共 3 个技能，已选 0 个")).toBeInTheDocument();
  });

  it("读取中和没有技能都有说明", async () => {
    const spies = setup();
    let release: (scan: LocalDirScan) => void = () => {};
    spies.scan.mockReturnValue(
      new Promise((resolve) => {
        release = resolve;
      }),
    );
    open();
    type(await screen.findByRole("textbox", { name: "粘贴或输入目录路径" }), "/w/empty");
    fireEvent.keyDown(pathInput(), { key: "Enter" });
    expect((await screen.findAllByText("正在列出技能…")).length).toBeGreaterThan(0);
    expect(primary()).toBeDisabled();
    await act(async () => release(scanOf("/w/empty", { skills: [] })));
    expect((await screen.findAllByText("目录里没有技能")).length).toBeGreaterThan(0);
    expect(screen.getByText("技能是包含 SKILL.md 文件的文件夹。")).toBeInTheDocument();
    expect(primary()).toBeDisabled();
  });

  it("换目录清空选择和来源名，旧目录晚到的结果不盖掉新的", async () => {
    const spies = setup();
    let releaseSlow: () => void = () => {};
    spies.scan.mockImplementation((dir) =>
      dir === "/w/slow"
        ? new Promise((resolve) => {
            releaseSlow = () => resolve(scanOf(dir, { skills: [skill("stale")] }));
          })
        : Promise.resolve(scanOf(dir)),
    );
    open();
    await list("/w/team");
    fireEvent.click(box("skills/sql-review"));
    type(nameInput(), "custom");
    type(pathInput(), "/w/slow");
    fireEvent.keyDown(pathInput(), { key: "Enter" });
    type(pathInput(), "/w/other");
    fireEvent.keyDown(pathInput(), { key: "Enter" });
    expect(await screen.findByText("共 3 个技能，已选 0 个")).toBeInTheDocument();
    await act(async () => releaseSlow());
    expect(screen.queryByText("stale")).not.toBeInTheDocument();
    expect(nameInput().value).toBe("other");
  });

  it("写入进行中不能改选项", async () => {
    const spies = setup();
    let finish: (applied: Applied) => void = () => {};
    spies.apply.mockReturnValue(
      new Promise((resolve) => {
        finish = resolve;
      }),
    );
    open();
    await list("/w/team");
    fireEvent.click(box("skills/sql-review"));
    await ready("安装 sql-review");
    fireEvent.click(primary());
    await waitFor(() => expect(spies.apply).toHaveBeenCalledTimes(1));
    for (const el of [...boxes(), pathInput(), nameInput()]) expect(el).toBeDisabled();
    for (const label of ["选择目录…", "全选", "清空选择"]) {
      expect(screen.getByRole("button", { name: label })).toBeDisabled();
    }
    const tab = screen.getByRole("tab", { name: "本机已有" });
    fireEvent.mouseDown(tab, { button: 0 });
    expect(tab).toHaveAttribute("aria-selected", "false");
    await act(async () => finish(APPLIED));
  });

  it("搜索页认出本机路径，按钮转到本机目录并直接列出", async () => {
    const spies = setup();
    open({ defaultTab: "market" });
    type(await screen.findByLabelText(/搜索 skills\.sh/), "~/team");
    expect(screen.getByText("这是本机路径，改用「本机目录」页签列出。")).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "转到本机目录" }));
    expect(await screen.findByText("共 3 个技能，已选 0 个")).toBeInTheDocument();
    expect(screen.getByRole("tab", { name: "本机目录" })).toHaveAttribute("aria-selected", "true");
    expect(pathInput()).toHaveValue("~/team");
    expect(spies.scan.mock.calls).toEqual([["~/team"]]);
  });
});
