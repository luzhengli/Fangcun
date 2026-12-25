import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { MemoryRouter } from "react-router";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { ToastHost } from "@/components/ui/Toast";
import { IpcError } from "@/ipc/client";
import { kernel } from "@/ipc/commands";
import type { LibraryRow, SettingsForm } from "@/ipc/types";
import {
  DEMO,
  libraryOverview,
  libraryRow,
  marketHit,
  OTHER,
  plan,
  project,
  SETTINGS,
} from "@/pages/shared/testData";
import { useModals } from "@/state/modals";
import { useToast } from "@/state/toast";
import { AddAssetModal, type AddAssetModalProps } from "./AddAssetModal";

const ROWS = [libraryRow("project-harness"), libraryRow("skill-b"), libraryRow("tdd")];

let nextPlan = 1;

function setup(rows: LibraryRow[] = ROWS) {
  nextPlan = 1;
  vi.spyOn(kernel, "projects").mockResolvedValue([project(DEMO, "demo"), project(OTHER, "other")]);
  vi.spyOn(kernel, "settings").mockResolvedValue(SETTINGS);
  vi.spyOn(kernel, "secrets").mockResolvedValue([]);
  vi.spyOn(kernel, "libraryOverview").mockResolvedValue(libraryOverview(rows));
  return {
    planAdd: vi
      .spyOn(kernel, "planAdd")
      .mockImplementation(async (_root, asset) => plan(nextPlan++, `加入 ${asset}`)),
    planMcp: vi
      .spyOn(kernel, "planAddCustomMcp")
      .mockImplementation(async (_root, mcp) => plan(nextPlan++, `加入 ${mcp.name}`)),
    search: vi
      .spyOn(kernel, "searchAssets")
      .mockResolvedValue([marketHit("playwright-cli"), marketHit("playwright-mcp")]),
    apply: vi.spyOn(kernel, "applyPlan").mockResolvedValue({ snapshots: [7], record: "rec-7" }),
  };
}

function newClient() {
  // 和 App 一样：默认永不过期，计划查询要自己声明不缓存。
  return new QueryClient({
    defaultOptions: { queries: { staleTime: Number.POSITIVE_INFINITY, retry: false } },
  });
}

function open(props: Partial<AddAssetModalProps> = {}, client = newClient()) {
  const onClose = vi.fn();
  const view = render(
    <QueryClientProvider client={client}>
      <MemoryRouter initialEntries={["/shared"]}>
        <AddAssetModal defaultProjectRoot={DEMO} onClose={onClose} {...props} />
        <ToastHost />
      </MemoryRouter>
    </QueryClientProvider>,
  );
  return { ...view, onClose, client };
}

const primary = () => screen.getByTestId("add-asset-submit") as HTMLButtonElement;
const radio = (name: string) =>
  within(screen.getByText(name, { selector: "span" }).closest("label") as HTMLElement).getByRole(
    "radio",
  ) as HTMLInputElement;
const ready = (label: string) =>
  waitFor(() => {
    expect(primary()).toHaveTextContent(label);
    expect(primary()).toBeEnabled();
  });

async function openMarket() {
  const tab = await screen.findByRole("tab", { name: "搜索 / 粘贴来源" });
  fireEvent.mouseDown(tab, { button: 0 });
  fireEvent.click(tab);
  return await screen.findByLabelText(/搜索 skills\.sh/);
}

async function openCustom() {
  const tab = await screen.findByRole("tab", { name: "自定义 MCP" });
  fireEvent.mouseDown(tab, { button: 0 });
  fireEvent.click(tab);
  return await screen.findByLabelText("服务名称");
}

const enabled = () => waitFor(() => expect(primary()).toBeEnabled());
const type = (el: HTMLElement, value: string) => fireEvent.change(el, { target: { value } });

beforeEach(() => {
  useModals.setState({ drawer: null, modal: null });
  useToast.setState({ toast: null, errors: [] });
});
afterEach(() => {
  vi.restoreAllMocks();
});

describe("添加资产：装的就是选中的那个（J-02）", () => {
  it("(a) asset 参数预选那一项，计划、按钮、应用都是它", async () => {
    const spies = setup();
    open({ asset: "tdd" });
    await enabled();
    expect(spies.planAdd.mock.calls).toEqual([[DEMO, "tdd", "skill"]]);
    expect(radio("tdd").checked).toBe(true);
    expect(primary()).toHaveTextContent("安装 tdd");
    fireEvent.click(primary());
    await waitFor(() => expect(spies.apply).toHaveBeenCalledTimes(1));
    expect(spies.apply.mock.calls[0]?.[0]).toMatchObject({ title: "加入 tdd" });
  });

  it("(b) 选中项被搜索筛掉就清空选择，旧计划不能应用", async () => {
    const spies = setup();
    open();
    fireEvent.click(await screen.findByText("project-harness"));
    await enabled();
    type(screen.getByLabelText("搜索技能或 MCP 名称…"), "skill-b");
    expect(primary()).toBeDisabled();
    expect(primary()).not.toHaveTextContent("project-harness");
    expect(screen.queryByText("fangcun.toml#1")).not.toBeInTheDocument();
    fireEvent.click(primary());
    expect(spies.apply).not.toHaveBeenCalled();
    // 清掉筛选词也不会自己选回去
    type(screen.getByLabelText("搜索技能或 MCP 名称…"), "");
    expect(radio("project-harness").checked).toBe(false);
    expect(primary()).toBeDisabled();
  });

  it("(c) 输入变化清掉旧的搜索结果选择，预览用输入的来源", async () => {
    const spies = setup();
    open();
    const input = await openMarket();
    type(input, "playwright");
    fireEvent.keyDown(input, { key: "Enter" });
    fireEvent.click(await screen.findByText("playwright-cli"));
    type(input, "acme/skills@lint");
    await enabled();
    fireEvent.click(primary());
    await waitFor(() => expect(spies.planAdd).toHaveBeenCalled());
    // 手输的来源写法不知道类型，交给内核认。
    expect(spies.planAdd.mock.calls).toEqual([[DEMO, "acme/skills@lint", undefined]]);
    await ready("安装 lint");
  });

  it("没有默认选中项，没选不能点", async () => {
    const spies = setup();
    open();
    await screen.findByText("tdd");
    expect(primary()).toBeDisabled();
    expect(screen.getByText("先选一项")).toBeInTheDocument();
    expect(screen.queryAllByRole("radio", { checked: true })).toHaveLength(0);
    expect(spies.planAdd).not.toHaveBeenCalled();
  });

  it("换选项后应用的是新选项的计划，即使旧计划后返回", async () => {
    const spies = setup();
    let releaseA: () => void = () => {};
    spies.planAdd.mockImplementation((_root, asset) =>
      asset === "tdd"
        ? new Promise((resolve) => {
            releaseA = () => resolve(plan(1, "加入 tdd"));
          })
        : Promise.resolve(plan(2, `加入 ${asset}`)),
    );
    open();
    fireEvent.click(await screen.findByText("tdd"));
    expect(primary()).toBeDisabled();
    fireEvent.click(screen.getByText("skill-b"));
    await ready("安装 skill-b");
    await act(async () => releaseA());
    expect(screen.queryByText("fangcun.toml#1")).not.toBeInTheDocument();
    fireEvent.click(primary());
    await waitFor(() => expect(spies.apply).toHaveBeenCalledTimes(1));
    expect(spies.apply.mock.calls[0]?.[0]).toMatchObject({ id: 2 });
  });

  it("预选的项加不进项目时不选任何项，写原因", async () => {
    const spies = setup([
      libraryRow("tdd"),
      libraryRow("local-only", { source: "未登记来源 · 已收录", canBindSource: true }),
    ]);
    open({ asset: "local-only" });
    expect(await screen.findByRole("status")).toHaveTextContent("local-only");
    expect(primary()).toBeDisabled();
    expect(spies.planAdd).not.toHaveBeenCalled();
  });

  const DUP = [
    libraryRow("dup"),
    libraryRow("dup", { kind: "mcp", source: "npx -y dup", resident: null }),
  ];
  const checked = () => (screen.getAllByRole("radio") as HTMLInputElement[]).map((r) => r.checked);

  it("MCP 和 Skill 同名时两个都能选，出计划带类型", async () => {
    const spies = setup(DUP);
    open({ asset: "dup" });
    await ready("安装 dup");
    expect(spies.planAdd).toHaveBeenLastCalledWith(DEMO, "dup", "skill");
    const radios = screen.getAllByRole("radio") as HTMLInputElement[];
    expect(radios.map((r) => r.disabled)).toEqual([false, false]);
    fireEvent.click(radios[1] as HTMLInputElement);
    await waitFor(() => expect(spies.planAdd).toHaveBeenLastCalledWith(DEMO, "dup", "mcp"));
  });

  it("从同名的 MCP 点进来时预选那个 MCP", async () => {
    const spies = setup(DUP);
    open({ asset: "dup", assetKind: "mcp" });
    await ready("安装 dup");
    expect(checked()).toEqual([false, true]);
    expect(spies.planAdd.mock.calls).toEqual([[DEMO, "dup", "mcp"]]);
  });

  it("重新打开不用上一次缓存的计划", async () => {
    const spies = setup();
    const first = open({ asset: "tdd" });
    await ready("安装 tdd");
    first.unmount();
    await new Promise((r) => setTimeout(r, 10));
    open({ asset: "tdd" }, first.client);
    await waitFor(() => expect(spies.planAdd).toHaveBeenCalledTimes(2));
  });
});

describe("添加资产：搜索和输入（J-12）", () => {
  it("路径和空词不发搜索请求", async () => {
    const spies = setup();
    open();
    const input = await openMarket();
    for (const value of ["", "   ", "/work/skills", "~/skills", "./a", "file:x", "\\a"]) {
      type(input, value);
      fireEvent.keyDown(input, { key: "Enter" });
      fireEvent.click(screen.getByRole("button", { name: "搜索" }));
      expect(screen.getByRole("button", { name: "搜索" })).toBeDisabled();
      expect(primary()).toBeDisabled();
    }
    type(input, "~/skills");
    expect(screen.getByText("这是本机路径，改用「本机目录」页签列出。")).toBeInTheDocument();
    expect(spies.search).not.toHaveBeenCalled();
    expect(spies.planAdd).not.toHaveBeenCalled();
  });

  it("像密钥的输入不联网", async () => {
    const spies = setup();
    open();
    const input = await openMarket();
    type(input, "sk-live-abcdefgh12345678");
    fireEvent.keyDown(input, { key: "Enter" });
    expect(screen.getByRole("button", { name: "搜索" })).toBeDisabled();
    expect(spies.search).not.toHaveBeenCalled();
    expect(spies.planAdd).not.toHaveBeenCalled();
  });

  it("来源写法不带名称时说明写法，不搜索", async () => {
    const spies = setup();
    open();
    const input = await openMarket();
    type(input, "github:acme/skills");
    fireEvent.keyDown(input, { key: "Enter" });
    expect(screen.getByText(/来源写法要带名称/)).toBeInTheDocument();
    expect(primary()).toBeDisabled();
    expect(spies.search).not.toHaveBeenCalled();
  });

  it("无结果有说明", async () => {
    const spies = setup();
    spies.search.mockResolvedValue([]);
    open();
    const input = await openMarket();
    type(input, "nothing");
    fireEvent.keyDown(input, { key: "Enter" });
    expect(await screen.findByText("没有找到「nothing」")).toBeInTheDocument();
    expect(primary()).toBeDisabled();
  });

  it("搜索失败写原因，带重试", async () => {
    const spies = setup();
    spies.search.mockRejectedValue(
      new IpcError({ code: "internal", message: "curl 退出码 28：连接超时" }),
    );
    open();
    const input = await openMarket();
    type(input, "lint");
    fireEvent.keyDown(input, { key: "Enter" });
    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent("搜索失败：curl 退出码 28：连接超时");
    spies.search.mockResolvedValue([marketHit("lint")]);
    fireEvent.click(within(alert).getByRole("button", { name: "重试" }));
    expect(await screen.findByText("lint")).toBeInTheDocument();
  });

  it("资产库里来源未知的搜索结果不能选", async () => {
    const spies = setup();
    spies.search.mockResolvedValue([
      { name: "mine", kind: "skill", source: null, origin: "library", add: null, installs: null },
    ]);
    open();
    const input = await openMarket();
    type(input, "mine");
    fireEvent.keyDown(input, { key: "Enter" });
    await screen.findByText("mine");
    expect(radio("mine").disabled).toBe(true);
    expect(screen.getByText(/来源未知，先在技能库绑定来源后再加入/)).toBeInTheDocument();
  });
});

describe("添加资产：自定义 MCP", () => {
  it("不预填示例值，名称和命令为空时禁用；不下钥匙串结论", async () => {
    const spies = setup();
    open();
    const name = await openCustom();
    for (const label of ["服务名称", "启动命令", "环境变量名", "密钥引用名"]) {
      const field = screen.getByLabelText(label) as HTMLInputElement;
      expect(field.value).toBe("");
      expect(field.placeholder).toMatch(/^例如 /);
    }
    expect(primary()).toBeDisabled();
    expect(screen.getByText("填写服务名称和启动命令")).toBeInTheDocument();
    expect(screen.queryByText(/钥匙串条目/)).not.toBeInTheDocument();
    type(name, "linear");
    expect(primary()).toBeDisabled();
    expect(spies.planMcp).not.toHaveBeenCalled();
    type(screen.getByLabelText("启动命令"), "npx -y @linear/mcp-server");
    await ready("安装 linear");
    expect(spies.planMcp).toHaveBeenLastCalledWith(DEMO, {
      name: "linear",
      command: "npx",
      args: ["-y", "@linear/mcp-server"],
      env: {},
    });
  });

  it("环境变量名和引用名只填一个时禁用", async () => {
    setup();
    open();
    type(await openCustom(), "linear");
    type(screen.getByLabelText("启动命令"), "npx linear");
    await ready("安装 linear");
    type(screen.getByLabelText("环境变量名"), "LINEAR_API_KEY");
    expect(primary()).toBeDisabled();
    expect(screen.getByText("环境变量名和引用名要么都填，要么都不填")).toBeInTheDocument();
    type(screen.getByLabelText("密钥引用名"), "secret:linear-api-key");
    await ready("安装 linear");
    expect(await screen.findByText("钥匙串里没有 linear-api-key")).toBeInTheDocument();
  });
});

describe("添加资产：读取状态、计划与写入", () => {
  it("项目和技能库没读到时不下结论", async () => {
    setup();
    vi.spyOn(kernel, "projects").mockReturnValue(new Promise(() => {}));
    vi.spyOn(kernel, "libraryOverview").mockReturnValue(new Promise(() => {}));
    open();
    expect(await screen.findByText("正在读取项目列表")).toBeInTheDocument();
    const dialog = screen.getByRole("dialog");
    expect(dialog).not.toHaveTextContent("请先接入");
    expect(dialog).not.toHaveTextContent("没有资产");
    expect(primary()).toBeDisabled();
  });

  it("读取失败写原因和重试，空的技能库写结论", async () => {
    setup([]);
    const lib = vi
      .spyOn(kernel, "libraryOverview")
      .mockRejectedValueOnce(new IpcError({ code: "internal", message: "index.sqlite 打不开" }))
      .mockResolvedValue(libraryOverview([]));
    open();
    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent("读取技能库失败：index.sqlite 打不开");
    fireEvent.click(within(alert).getByRole("button", { name: "重试" }));
    expect(await screen.findByText("本机技能库里没有资产")).toBeInTheDocument();
    expect(lib).toHaveBeenCalledTimes(2);
  });

  it("只读模式不出计划，写原因", async () => {
    const spies = setup();
    vi.spyOn(kernel, "settings").mockResolvedValue({ ...SETTINGS, readOnly: true } as SettingsForm);
    open({ asset: "tdd" });
    expect(await screen.findByText("只读模式，不写入任何文件")).toBeInTheDocument();
    expect(primary()).toBeDisabled();
    expect(spies.planAdd).not.toHaveBeenCalled();
  });

  it.each([
    [
      "读取设置失败",
      () =>
        vi
          .spyOn(kernel, "settings")
          .mockRejectedValue(new IpcError({ code: "io", message: "格式坏了" })),
      "读取设置失败：格式坏了",
    ],
    [
      "设置状态还在读",
      () => vi.spyOn(kernel, "settingsIssue").mockReturnValue(new Promise(() => {})),
      "正在读取设置",
    ],
  ])("搜索页：%s时写实际原因，不说成只读模式", async (_name, arrange, reason) => {
    setup();
    arrange();
    open({ defaultTab: "market" });
    // 等设置读完再看，免得停在还没读到的那一刻。
    await act(async () => {});
    await waitFor(() => expect(screen.getByTestId("search-blocked")).toHaveTextContent(reason));
    expect(screen.getByRole("dialog")).not.toHaveTextContent("只读模式");
    expect(screen.getByRole("button", { name: "搜索" })).toBeDisabled();
  });

  it("列出全部路径和提示；blocked 时禁用并写原因", async () => {
    const spies = setup();
    spies.planAdd.mockResolvedValue(
      plan(5, "把 tdd 加进 demo", {
        changes: [
          { op: "modify", path: "~/work/demo/fangcun.toml", detail: "加入 tdd" },
          { op: "add", path: "~/work/demo/.agents/skills/tdd", detail: "链接" },
        ],
        notes: [{ tone: "danger", text: "tdd 目录里有不受管的文件" }],
        blocked: true,
      }),
    );
    open({ asset: "tdd" });
    expect(await screen.findByText("tdd 目录里有不受管的文件")).toBeInTheDocument();
    expect(screen.getByText("新增 1 · 修改 1 · 删除 0")).toBeInTheDocument();
    expect(screen.getByText("~/work/demo/fangcun.toml")).toBeInTheDocument();
    expect(screen.getByText("~/work/demo/.agents/skills/tdd")).toBeInTheDocument();
    expect(primary()).toBeDisabled();
    expect(screen.getByText("当前变更不能写入，原因见上方提示")).toBeInTheDocument();
  });

  it("已在清单里：没有变更，禁用并写明", async () => {
    const spies = setup();
    spies.planAdd.mockResolvedValue(plan(5, "tdd 已在 demo 的清单里", { changes: [] }));
    open({ asset: "tdd" });
    expect((await screen.findAllByText("tdd 已在 demo 的清单里")).length).toBeGreaterThan(0);
    expect(primary()).toBeDisabled();
  });

  it("出计划失败写原因，可以重试", async () => {
    const spies = setup();
    spies.planAdd.mockRejectedValueOnce(
      new IpcError({ code: "not-found", message: "demo 没有 fangcun.lock" }),
    );
    open({ asset: "tdd" });
    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent("demo 没有 fangcun.lock");
    expect(primary()).toBeDisabled();
    fireEvent.click(within(alert).getByRole("button", { name: "重试" }));
    await ready("安装 tdd");
  });

  it("stale-plan 留在弹窗里重新出计划，不自动应用", async () => {
    const spies = setup();
    spies.apply.mockRejectedValueOnce(
      new IpcError({ code: "stale-plan", message: "文件在预览之后变了" }),
    );
    const { onClose } = open({ asset: "tdd" });
    await ready("安装 tdd");
    fireEvent.click(primary());
    expect(await screen.findByRole("alert")).toHaveTextContent("文件在预览之后变了，没有写入");
    await waitFor(() => expect(spies.planAdd).toHaveBeenCalledTimes(2));
    await ready("安装 tdd");
    expect(spies.apply).toHaveBeenCalledTimes(1);
    expect(onClose).not.toHaveBeenCalled();
    fireEvent.click(primary());
    await waitFor(() => expect(onClose).toHaveBeenCalled());
    expect(spies.apply.mock.calls[1]?.[0]).toMatchObject({ id: 2 });
  });

  it("装完跳到项目页，成功提示带快照号和撤销，不被换页清掉", async () => {
    setup();
    const { onClose } = open({ asset: "tdd" });
    await ready("安装 tdd");
    fireEvent.click(primary());
    await waitFor(() => expect(onClose).toHaveBeenCalled());
    expect(await screen.findByText("✓ 已安装 tdd 到 demo · 快照 #7")).toBeInTheDocument();
    await act(async () => {
      await new Promise((r) => setTimeout(r, 20));
    });
    expect(useToast.getState().toast?.actionLabel).toBe("预览撤销");
  });

  it("写入失败留在原处，写对象和磁盘现状", async () => {
    const spies = setup();
    spies.apply.mockRejectedValueOnce(
      new IpcError({ code: "out-of-scope", message: "目标不在写入范围" }),
    );
    const { onClose } = open({ asset: "tdd" });
    await ready("安装 tdd");
    fireEvent.click(primary());
    expect(await screen.findByRole("alert")).toHaveTextContent(
      "安装 tdd 失败：目标不在写入范围。磁盘没有变化",
    );
    expect(onClose).not.toHaveBeenCalled();
  });

  it("不可撤销的计划写明，成功提示不给撤销", async () => {
    const spies = setup();
    spies.planAdd.mockResolvedValue(plan(5, "加入 tdd", { irrevocable: true }));
    open({ asset: "tdd" });
    await ready("安装 tdd");
    expect(screen.getByText("这次写入不能用快照撤销")).toBeInTheDocument();
    fireEvent.click(primary());
    await waitFor(() => expect(useToast.getState().toast).not.toBeNull());
    expect(useToast.getState().toast?.actionLabel).toBeUndefined();
  });
});
