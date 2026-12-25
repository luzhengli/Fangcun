/**
 * 写入进行中和写完之后：选项锁住、不重新出计划、失败一定看得到、
 * 被换掉的弹窗不跳页面、不关掉别的弹窗、不动后加的草稿。
 */
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { MemoryRouter, useLocation } from "react-router";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { IpcError } from "@/ipc/client";
import { kernel } from "@/ipc/commands";
import { keys } from "@/ipc/queries";
import type { Applied, ChangePlan, LocalSourceInfo, ProjectSummary } from "@/ipc/types";
import {
  globalOverview,
  globalRow,
  libraryOverview,
  libraryRow,
  plan,
  project,
  SETTINGS,
} from "@/pages/shared/testData";
import { useDrafts } from "@/state/drafts";
import { type ActiveModalState, useModals } from "@/state/modals";
import { useToast } from "@/state/toast";
import { ModalHost } from "./ModalHost";

const APPLIED: Applied = { snapshots: [7], record: "rec-7" };

function deferred<T>() {
  let resolve: (value: T) => void = () => {};
  let reject: (error: unknown) => void = () => {};
  const promise = new Promise<T>((res, rej) => {
    resolve = res;
    reject = rej;
  });
  return { promise, resolve, reject };
}

function at(name: string, path: string, extra: Partial<ProjectSummary> = {}): ProjectSummary {
  return { ...project(path, name), path, ...extra };
}

let where = "";
function Where() {
  where = useLocation().pathname;
  return null;
}

async function open(modal: Exclude<ActiveModalState, null>) {
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  render(
    <QueryClientProvider client={client}>
      <MemoryRouter initialEntries={["/shared"]}>
        <ModalHost />
        <Where />
      </MemoryRouter>
    </QueryClientProvider>,
  );
  act(() => useModals.getState().openModal(modal));
  return { client, dialog: await screen.findByRole("dialog") };
}

const primary = (dialog: HTMLElement) =>
  dialog.querySelector("[data-dialog-primary]") as HTMLButtonElement;

/** 等清单算出来后点主按钮，写入挂住。 */
async function startWrite(dialog: HTMLElement) {
  const write = deferred<Applied>();
  const apply = vi.spyOn(kernel, "applyPlan").mockReturnValue(write.promise);
  await waitFor(() => expect(primary(dialog)).toBeEnabled());
  fireEvent.click(primary(dialog));
  await waitFor(() => expect(apply).toHaveBeenCalledTimes(1));
  return { write, apply };
}

/** 全局层的 `tdd` 被这些项目用过。 */
function usedBy(users: { name: string; path: string }[]) {
  const usage = users.map((u) => ({ ...u, mark: "used" as const, triggers: 1 }));
  vi.spyOn(kernel, "globalOverview").mockImplementation(async (tool) =>
    globalOverview(tool, [globalRow("tdd", { status: "suggest-bundle", usage })]),
  );
}

/** 写的过程中弹窗被换成另一个。 */
function replaceModal() {
  act(() =>
    useModals.getState().openModal({ kind: "bind-source", asset: "other", assetKind: "skill" }),
  );
}

const onePlan = () => Promise.resolve<ChangePlan>(plan(1, "计划"));

beforeEach(() => {
  useModals.setState({ drawer: null, modal: null });
  useToast.setState({ toast: null, errors: [] });
  useDrafts.setState({ byProject: {} });
  vi.spyOn(kernel, "settings").mockResolvedValue(SETTINGS);
  vi.spyOn(kernel, "localSources").mockResolvedValue([]);
  vi.spyOn(kernel, "tools").mockResolvedValue([]);
});
afterEach(() => {
  vi.restoreAllMocks();
});

describe("写入进行中（d1-1）", () => {
  const demote = { kind: "demote" as const, assets: ["tdd"], title: "tdd" };

  function demoteProjects() {
    usedBy([
      { name: "alpha", path: "~/w/alpha" },
      { name: "beta", path: "~/w/beta" },
    ]);
    const list = [
      at("alpha", "~/w/alpha"),
      at("beta", "~/w/beta", { registered: false }),
      at("gamma", "~/w/gamma"),
    ];
    vi.spyOn(kernel, "projects").mockResolvedValue(list);
    vi.spyOn(kernel, "unregisteredTargets").mockImplementation(async (targets) =>
      targets.filter((t) => t === "~/w/beta"),
    );
    return { list, planDemote: vi.spyOn(kernel, "planDemoteGlobal").mockImplementation(onePlan) };
  }

  it("下沉：勾选框和「先接入」锁住，写完前不能改", async () => {
    demoteProjects();
    const { dialog } = await open(demote);
    const { write } = await startWrite(dialog);
    expect(within(dialog).getByRole("checkbox", { name: /gamma/ })).toBeDisabled();
    expect(within(dialog).getByRole("button", { name: "先接入 beta" })).toBeDisabled();
    await act(async () => write.resolve(APPLIED));
  });

  it("写入中数据变了也不重新出计划；失败提示照样显示", async () => {
    const { list, planDemote } = demoteProjects();
    const { dialog, client } = await open(demote);
    const { write } = await startWrite(dialog);
    const calls = planDemote.mock.calls.length;
    // 在用项目名单之外的数据变化让计划的输入变了。
    act(() => {
      client.setQueryData(
        keys.projects,
        list.map((p) => (p.name === "alpha" ? { ...p, missing: true } : p)),
      );
    });
    await act(async () => {});
    expect(planDemote).toHaveBeenCalledTimes(calls);
    await act(async () => write.reject(new IpcError({ code: "blocked", message: "文件被锁住" })));
    expect(await within(dialog).findByRole("alert")).toHaveTextContent("文件被锁住");
  });

  it("移出全局：范围单选锁住", async () => {
    vi.spyOn(kernel, "planAdoptAndRemoveGlobal").mockImplementation(onePlan);
    const { dialog } = await open({
      kind: "global-remove",
      tool: "claude-code",
      items: [{ kind: "skill", name: "tdd", members: ["tdd"], inLibrary: true, location: "x" }],
    });
    const { write } = await startWrite(dialog);
    for (const radio of within(dialog).getAllByRole("radio")) expect(radio).toBeDisabled();
    await act(async () => write.resolve(APPLIED));
  });

  const budget = {
    kind: "budget" as const,
    projectRoot: "/w/alpha",
    projectName: "alpha",
    currentBudget: 20000,
  };

  async function writeBudget() {
    vi.spyOn(kernel, "planSync").mockImplementation(onePlan);
    const { dialog } = await open(budget);
    fireEvent.change(within(dialog).getByRole("spinbutton"), { target: { value: "12000" } });
    return { dialog, ...(await startWrite(dialog)) };
  }

  it("预算：输入框、预设和「加入待写入」锁住", async () => {
    const { dialog, write } = await writeBudget();
    expect(within(dialog).getByRole("spinbutton")).toBeDisabled();
    expect(within(dialog).getByRole("button", { name: "30k" })).toBeDisabled();
    expect(within(dialog).getByRole("button", { name: "加入待写入" })).toBeDisabled();
    await act(async () => write.resolve(APPLIED));
  });

  it("预算：写的过程中又加进来的草稿，写完不删", async () => {
    const { write } = await writeBudget();
    act(() => useDrafts.getState().setBudget("/w/alpha", 30000, 20000));
    await act(async () => write.resolve(APPLIED));
    expect(useDrafts.getState().byProject["/w/alpha"]?.budget).toBe(30000);
  });

  it("预算：写之前就在的旧草稿，写完清掉", async () => {
    useDrafts.getState().setBudget("/w/alpha", 20000, 16000);
    const { write } = await writeBudget();
    await act(async () => write.resolve(APPLIED));
    expect(useDrafts.getState().byProject["/w/alpha"]).toBeUndefined();
  });

  it("添加：页签、搜索框和自定义 MCP 输入框锁住", async () => {
    vi.spyOn(kernel, "projects").mockResolvedValue([at("alpha", "~/w/alpha")]);
    vi.spyOn(kernel, "libraryOverview").mockResolvedValue(libraryOverview([libraryRow("tdd")]));
    vi.spyOn(kernel, "planAdd").mockImplementation(onePlan);
    const { dialog } = await open({
      kind: "add-asset",
      defaultProjectRoot: "~/w/alpha",
      asset: "tdd",
    });
    const { write } = await startWrite(dialog);
    for (const tab of within(dialog).getAllByRole("tab")) expect(tab).toBeDisabled();
    expect(within(dialog).getByLabelText("搜索技能或 MCP 名称…")).toBeDisabled();
    await act(async () => write.resolve(APPLIED));
  });

  it("添加：自定义 MCP 的输入框锁住", async () => {
    vi.spyOn(kernel, "projects").mockResolvedValue([at("alpha", "~/w/alpha")]);
    vi.spyOn(kernel, "libraryOverview").mockResolvedValue(libraryOverview([]));
    vi.spyOn(kernel, "secrets").mockResolvedValue([]);
    vi.spyOn(kernel, "planAddCustomMcp").mockImplementation(onePlan);
    const { dialog } = await open({
      kind: "add-asset",
      defaultProjectRoot: "~/w/alpha",
      defaultTab: "custom-mcp",
    });
    fireEvent.change(await within(dialog).findByLabelText("服务名称"), {
      target: { value: "linear" },
    });
    fireEvent.change(within(dialog).getByLabelText("启动命令"), { target: { value: "npx x" } });
    const { write } = await startWrite(dialog);
    for (const label of ["服务名称", "启动命令", "环境变量名", "密钥引用名"]) {
      expect(within(dialog).getByLabelText(label)).toBeDisabled();
    }
    await act(async () => write.resolve(APPLIED));
  });
});

describe("移出全局的数量（d1-4）", () => {
  it("合并行按实际移出的项数写", async () => {
    vi.spyOn(kernel, "planAdoptAndRemoveGlobal").mockImplementation(onePlan);
    vi.spyOn(kernel, "applyPlan").mockResolvedValue(APPLIED);
    const members = ["a", "b", "c", "d", "e"];
    const { dialog } = await open({
      kind: "global-remove",
      tool: "claude-code",
      items: [{ kind: "skill", name: "lark", members, inLibrary: true, location: "x" }],
    });
    expect(within(dialog).getByText("移出全局 · 5 项")).toBeInTheDocument();
    expect(primary(dialog)).toHaveTextContent("确认移出 5 项");
    await waitFor(() => expect(primary(dialog)).toBeEnabled());
    fireEvent.click(primary(dialog));
    await waitFor(() => expect(useToast.getState().toast?.message).toMatch(/已移出全局 5 项/));
  });
});

describe("来源弹窗（d1-7）", () => {
  const created: LocalSourceInfo = { name: "team", path: "/w/team", exists: true };

  function fillSource(dialog: HTMLElement) {
    fireEvent.change(within(dialog).getByRole("textbox", { name: "目录" }), {
      target: { value: "/w/team" },
    });
    fireEvent.change(within(dialog).getByRole("textbox", { name: "名称" }), {
      target: { value: "team" },
    });
  }

  async function openSourceForm() {
    const opened = await open({ kind: "bind-source", asset: "tdd", assetKind: "skill" });
    fireEvent.click(within(opened.dialog).getByRole("button", { name: "添加本地来源" }));
    fillSource(opened.dialog);
    const add = within(opened.dialog).getByRole("button", { name: "添加来源" });
    await waitFor(() => expect(add).toBeEnabled());
    return { ...opened, add };
  }

  it("添加本地来源：同一帧点两次只发一次", async () => {
    const pending = deferred<LocalSourceInfo>();
    const addSource = vi.spyOn(kernel, "addLocalSource").mockReturnValue(pending.promise);
    const { dialog, add } = await openSourceForm();
    act(() => {
      add.click();
      add.click();
    });
    expect(addSource).toHaveBeenCalledTimes(1);
    expect(within(dialog).getByRole("textbox", { name: "目录" })).toBeDisabled();
    await act(async () => pending.resolve(created));
  });

  it("绑定来源：同一帧点两次只发一次", async () => {
    const pending = deferred<null>();
    const bind = vi.spyOn(kernel, "bindAssetSource").mockReturnValue(pending.promise);
    const { dialog } = await open({ kind: "bind-source", asset: "tdd", assetKind: "skill" });
    fireEvent.change(within(dialog).getByRole("textbox", { name: "来源地址" }), {
      target: { value: "github:o/r" },
    });
    await waitFor(() => expect(primary(dialog)).toBeEnabled());
    act(() => {
      primary(dialog).click();
      primary(dialog).click();
    });
    expect(bind).toHaveBeenCalledTimes(1);
    expect(within(dialog).getByRole("textbox", { name: "来源地址" })).toBeDisabled();
    await act(async () => pending.resolve(null));
  });

  it("绑定来源里添加来源进行中：关不掉", async () => {
    const pending = deferred<LocalSourceInfo>();
    vi.spyOn(kernel, "addLocalSource").mockReturnValue(pending.promise);
    const { dialog } = await open({ kind: "bind-source", asset: "tdd", assetKind: "skill" });
    fireEvent.click(within(dialog).getByRole("button", { name: "添加本地来源" }));
    fillSource(dialog);
    const addButton = within(dialog).getByRole("button", { name: "添加来源" });
    await waitFor(() => expect(addButton).toBeEnabled());
    fireEvent.click(addButton);
    expect(within(dialog).getByRole("button", { name: "取消" })).toBeDisabled();
    fireEvent.keyDown(dialog, { key: "Escape" });
    fireEvent.click(within(dialog).getByRole("button", { name: "关闭弹窗" }));
    expect(useModals.getState().modal).toMatchObject({ kind: "bind-source" });
    await act(async () => pending.resolve(created));
    expect(within(dialog).getByRole("textbox", { name: "来源地址" })).toHaveValue("local:team");
  });

  it("添加本地来源写到一半弹窗被换掉：失败进提示条，不关后来的弹窗", async () => {
    const pending = deferred<LocalSourceInfo>();
    vi.spyOn(kernel, "addLocalSource").mockReturnValue(pending.promise);
    const { add } = await openSourceForm();
    fireEvent.click(add);
    replaceModal();
    await act(async () => pending.reject(new Error("sources.toml 写不进去")));
    expect(useModals.getState().modal).toMatchObject({ kind: "bind-source", asset: "other" });
    expect(JSON.stringify(useToast.getState().errors)).toContain("sources.toml 写不进去");
  });

  it("绑定来源写到一半弹窗被换掉：写完不关后来的弹窗", async () => {
    const pending = deferred<null>();
    vi.spyOn(kernel, "bindAssetSource").mockReturnValue(pending.promise);
    const { dialog } = await open({ kind: "bind-source", asset: "tdd", assetKind: "skill" });
    fireEvent.change(within(dialog).getByRole("textbox", { name: "来源地址" }), {
      target: { value: "github:o/r" },
    });
    await waitFor(() => expect(primary(dialog)).toBeEnabled());
    fireEvent.click(primary(dialog));
    replaceModal();
    await act(async () => pending.resolve(null));
    expect(useModals.getState().modal).toMatchObject({ kind: "bind-source", asset: "other" });
  });
});

describe("下沉按路径认在用项目（d1-8）", () => {
  it("同名不同路径，只预选用过的那一个", async () => {
    vi.spyOn(kernel, "projects").mockResolvedValue([
      at("app", "~/work/app"),
      at("app", "~/personal/app"),
    ]);
    vi.spyOn(kernel, "unregisteredTargets").mockResolvedValue([]);
    usedBy([{ name: "app", path: "~/work/app" }]);
    const planDemote = vi.spyOn(kernel, "planDemoteGlobal").mockImplementation(onePlan);
    const { dialog } = await open({ kind: "demote", assets: ["tdd"], title: "tdd" });
    await waitFor(() => expect(planDemote).toHaveBeenCalled());
    expect(planDemote.mock.calls).toEqual([[["tdd"], ["~/work/app"]]]);
    expect(within(dialog).getByRole("checkbox", { name: /~\/work\/app/ })).toBeChecked();
    expect(within(dialog).getByRole("checkbox", { name: /~\/personal\/app/ })).not.toBeChecked();
  });
});

describe("写完时弹窗已被换掉（d1-9）", () => {
  it("接入：只报结果，不跳页面", async () => {
    vi.spyOn(kernel, "suggestMode").mockResolvedValue({ mode: "link", committers: 0 });
    vi.spyOn(kernel, "planInit").mockImplementation(onePlan);
    const { dialog } = await open({
      kind: "onboard",
      projectRoot: "/w/alpha",
      projectName: "alpha",
    });
    const { write } = await startWrite(dialog);
    replaceModal();
    await act(async () => write.resolve(APPLIED));
    expect(where).toBe("/shared");
    expect(useToast.getState().toast?.message).toMatch(/已接入 alpha/);
  });

  it("移出管理列表：清草稿、报结果，不跳页面", async () => {
    vi.spyOn(kernel, "projects").mockResolvedValue([at("beta", "~/w/beta")]);
    vi.spyOn(kernel, "planUnregisterProject").mockImplementation(onePlan);
    useDrafts.getState().setBudget("/w/alpha", 30000, 20000);
    const { dialog } = await open({
      kind: "unregister",
      projectRoot: "/w/alpha",
      projectName: "alpha",
      projectPath: "~/w/alpha",
    });
    const { write } = await startWrite(dialog);
    replaceModal();
    await act(async () => write.resolve(APPLIED));
    expect(where).toBe("/shared");
    expect(useDrafts.getState().byProject["/w/alpha"]).toBeUndefined();
    expect(useToast.getState().toast?.message).toMatch(/移出管理列表/);
  });
});
