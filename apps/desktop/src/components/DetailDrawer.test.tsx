import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { IpcError } from "@/ipc/client";
import { kernel } from "@/ipc/commands";
import type { EffectiveItem } from "@/ipc/types";
import {
  makeContext,
  makeItem,
  makeManifest,
  makePlan,
  mockKernel,
  ROOT,
  renderProject,
  resetStores,
} from "@/pages/project/testKit";
import { useModals } from "@/state/modals";
import { useToast } from "@/state/toast";

async function openDrawer(item: EffectiveItem, settings?: { readOnly: boolean }) {
  mockKernel({ context: makeContext([item]), settings });
  renderProject();
  await screen.findByTestId("budget-strip");
  act(() =>
    useModals
      .getState()
      .openDrawer({ kind: "item", projectRoot: ROOT, itemId: item.id, tool: "claude-code" }),
  );
  return screen.findByRole("dialog");
}

const COMMIT = "abc1234def5678900000000000000000000000ff";

async function openPolicy(extra: Partial<EffectiveItem> = { lockedCommit: COMMIT }) {
  const drawer = await openDrawer(makeItem({ name: "tdd", ...extra }));
  fireEvent.click(await within(drawer).findByRole("button", { name: "切换固定 / 跟随策略" }));
  return screen.findByRole("dialog", { name: "版本策略 · tdd" });
}

const save = () => screen.getByRole("button", { name: "保存策略" });

describe("详情抽屉", () => {
  beforeEach(() => {
    resetStores();
    vi.spyOn(kernel, "manifestView").mockResolvedValue(makeManifest({}));
  });
  afterEach(() => vi.restoreAllMocks());

  it("顶部显示状态、原因和与列表行同一个处理动作", async () => {
    const drawer = await openDrawer(
      makeItem({
        name: "harness",
        state: "drifted",
        label: "本地已改",
        reason: "Agent 改了副本。",
        drift: {
          locked: "4d9b1eb",
          summary: "多 3 行",
          files: [],
          shared: false,
          original: true,
          promoteBlocked: null,
          others: [],
        },
      }),
    );
    const status = within(drawer).getByTestId("drawer-status");
    expect(status).toHaveTextContent("本地已改");
    expect(status).toHaveTextContent("Agent 改了副本。");
    fireEvent.click(within(status).getByRole("button", { name: "处理改动" }));
    expect(useModals.getState().modal).toMatchObject({
      kind: "drift",
      projectRoot: ROOT,
      asset: "harness",
    });
  });

  it("只读模式下处理按钮禁用并写原因", async () => {
    const drawer = await openDrawer(
      makeItem({ name: "mine", state: "unknown-source", label: "来源未知" }),
      { readOnly: true },
    );
    const button = within(drawer).getByRole("button", { name: "收录" });
    expect(button).toBeDisabled();
    expect(button).toHaveAttribute("title", "只读模式下不能写入");
  });

  it("全局层明文密钥写明要手动处理", async () => {
    const drawer = await openDrawer(
      makeItem({
        name: "ctx7",
        kind: "mcp",
        scope: "global",
        hasPlaintextSecret: true,
        secretBlocked: "global-layer",
      }),
    );
    expect(drawer).toHaveTextContent("全局层配置里有明文密钥。方寸只迁移项目层配置里的明文");
    expect(within(drawer).queryByRole("button", { name: "迁入钥匙串" })).toBeNull();
  });

  it("合并卡片里只有全局那一份有明文时，抽屉说明要手动处理", async () => {
    const mine = makeItem({ name: "github", kind: "mcp" });
    const theirs = makeItem({
      name: "github",
      kind: "mcp",
      scope: "global",
      hasPlaintextSecret: true,
      secretBlocked: "global-layer",
    });
    mockKernel({ context: makeContext([mine, theirs]) });
    renderProject();
    await screen.findByTestId("budget-strip");
    act(() =>
      useModals
        .getState()
        .openDrawer({ kind: "item", projectRoot: ROOT, itemId: mine.id, tool: "claude-code" }),
    );
    const drawer = await screen.findByRole("dialog");
    expect(drawer).toHaveTextContent("全局层配置里有明文密钥");
    expect(within(drawer).queryByRole("button", { name: "迁入钥匙串" })).toBeNull();
  });

  it("上下文读取失败时抽屉写原因，不是悄悄不出现", async () => {
    mockKernel({ context: null });
    vi.spyOn(kernel, "effectiveContext").mockRejectedValue(new Error("读不到会话目录"));
    renderProject();
    await screen.findByRole("alert");
    act(() =>
      useModals
        .getState()
        .openDrawer({ kind: "item", projectRoot: ROOT, itemId: "x", tool: "claude-code" }),
    );
    const drawer = await screen.findByRole("dialog");
    // 抽屉挂上时会再读一次，读完才有结论。
    await waitFor(() => expect(drawer).toHaveTextContent("读取这一项失败：读不到会话目录"));
  });

  it("版本策略先列清单，确认后应用同一份计划；固定用锁里的提交号", async () => {
    const plan = makePlan({
      changes: [
        { op: "modify", path: "fangcun.toml", detail: "固定版本", diff: null },
        { op: "modify", path: "fangcun.lock", detail: "记下提交", diff: null },
      ],
      notes: [{ tone: "warning", text: "harness 有本地改动，这次不覆盖" }],
    });
    const planSync = vi.spyOn(kernel, "planSync").mockResolvedValue(plan);
    const apply = vi
      .spyOn(kernel, "applyPlan")
      .mockResolvedValue({ snapshots: [128], record: "rec-1" });

    const dialog = await openPolicy();
    expect(await within(dialog).findByText("fangcun.lock")).toBeInTheDocument();
    expect(dialog).toHaveTextContent("harness 有本地改动，这次不覆盖");
    expect(planSync).toHaveBeenLastCalledWith(ROOT, [
      { op: "setVersion", kind: "skill", name: "tdd", policy: { policy: "pin", value: COMMIT } },
    ]);
    expect(dialog).toHaveTextContent("固定当前版本（abc1234）");
    expect(apply).not.toHaveBeenCalled();

    fireEvent.click(save());
    await waitFor(() => expect(apply).toHaveBeenCalledWith(plan));
    await waitFor(() =>
      expect(useToast.getState().toast?.message).toBe("✓ 已保存 tdd 版本策略 · 快照 #128"),
    );
    expect(useToast.getState().toast?.actionLabel).toBe("预览撤销");
  });

  it("换选项后重新出计划，新计划没回来前不能应用", async () => {
    const planSync = vi
      .spyOn(kernel, "planSync")
      .mockResolvedValueOnce(makePlan({ id: 1 }))
      .mockReturnValue(new Promise(() => {}));
    const dialog = await openPolicy();
    await waitFor(() => expect(save()).toBeEnabled());
    fireEvent.click(within(dialog).getByRole("radio", { name: /跟随 main 分支/ }));
    await waitFor(() => expect(planSync).toHaveBeenCalledTimes(2));
    expect(save()).toBeDisabled();
    expect(dialog).toHaveTextContent("正在计算会改哪些文件");
  });

  it.each([
    [{ pin: "v1.0.0" }, "现在：固定 v1.0.0"],
    [{ pin: "a".repeat(40) }, "现在：固定 aaaaaaa"],
    [{ track: "dev" }, "现在：跟随 dev 分支"],
    [{}, "现在：没有固定版本，也没有指定分支"],
  ])("写明清单里现在的策略 %#", async (fields, text) => {
    const dialog = await openPolicy({ lockedCommit: COMMIT, ...fields });
    expect(dialog).toHaveTextContent(text);
  });

  it("已经在跟随某个分支时，跟随选项用那个分支", async () => {
    const planSync = vi.spyOn(kernel, "planSync").mockResolvedValue(makePlan({ changes: [] }));
    const dialog = await openPolicy({ lockedCommit: COMMIT, track: "dev" });
    expect(dialog).toHaveTextContent("现在：跟随 dev 分支");
    await waitFor(() =>
      expect(planSync).toHaveBeenLastCalledWith(ROOT, [
        { op: "setVersion", kind: "skill", name: "tdd", policy: { policy: "track", value: "dev" } },
      ]),
    );
    await waitFor(() => expect(dialog).toHaveTextContent("清单已经是这个策略，没有要写的"));
    expect(save()).toBeDisabled();
  });

  it("锁里没有提交号时固定不可选并写原因，不拿行上的内容哈希顶替", async () => {
    vi.spyOn(kernel, "planSync").mockResolvedValue(makePlan());
    const dialog = await openPolicy({});
    expect(
      await within(dialog).findByText("版本锁里没有这一项的提交号，不能固定。"),
    ).toBeInTheDocument();
    expect(within(dialog).getByRole("radio", { name: /固定当前版本/ })).toBeDisabled();
    expect(dialog).not.toHaveTextContent("c0ffee1");
  });

  it("计划被拦下时不能应用，原因照显示", async () => {
    vi.spyOn(kernel, "planSync").mockResolvedValue(
      makePlan({ blocked: true, notes: [{ tone: "danger", text: "tdd 有本地改动" }] }),
    );
    const dialog = await openPolicy();
    expect(await within(dialog).findByText("tdd 有本地改动")).toBeInTheDocument();
    expect(save()).toBeDisabled();
  });

  it("出计划失败写原因", async () => {
    vi.spyOn(kernel, "planSync").mockRejectedValue(new Error("找不到分支 main"));
    const dialog = await openPolicy();
    expect(await within(dialog).findByRole("alert")).toHaveTextContent("找不到分支 main");
    expect(save()).toBeDisabled();
  });

  it("文件在预览之后变了：留在弹窗里重新出计划，不自动应用", async () => {
    const planSync = vi
      .spyOn(kernel, "planSync")
      .mockResolvedValueOnce(makePlan({ id: 1 }))
      .mockResolvedValue(makePlan({ id: 2 }));
    const apply = vi
      .spyOn(kernel, "applyPlan")
      .mockRejectedValueOnce(new IpcError({ code: "stale-plan", message: "计划过期" }))
      .mockResolvedValue({ snapshots: [129], record: "rec-2" });
    const dialog = await openPolicy();
    await waitFor(() => expect(save()).toBeEnabled());
    fireEvent.click(save());

    await waitFor(() => expect(dialog).toHaveTextContent("文件在预览之后变了"));
    await waitFor(() => expect(planSync).toHaveBeenCalledTimes(2));
    expect(apply).toHaveBeenCalledTimes(1);
    await waitFor(() => expect(save()).toBeEnabled());
    fireEvent.click(save());
    await waitFor(() => expect(apply).toHaveBeenLastCalledWith(expect.objectContaining({ id: 2 })));
  });

  it("应用失败写磁盘现状，弹窗不关", async () => {
    vi.spyOn(kernel, "planSync").mockResolvedValue(makePlan());
    vi.spyOn(kernel, "applyPlan").mockRejectedValue(
      new IpcError({ code: "out-of-scope", message: "路径不在写入范围" }),
    );
    const dialog = await openPolicy();
    await waitFor(() => expect(save()).toBeEnabled());
    fireEvent.click(save());
    await waitFor(() =>
      expect(dialog).toHaveTextContent("保存 tdd 版本策略失败：路径不在写入范围。磁盘没有变化"),
    );
  });

  it("应用失败后换一份新计划，再点不会报计划已用过", async () => {
    vi.spyOn(kernel, "planSync")
      .mockResolvedValueOnce(makePlan({ id: 1 }))
      .mockResolvedValue(makePlan({ id: 2 }));
    // 内核的计划只能应用一次，失败了也算用掉。
    const used = new Set<number>();
    const apply = vi.spyOn(kernel, "applyPlan").mockImplementation(async (p) => {
      if (used.has(p.id)) {
        throw new IpcError({ code: "plan-not-found", message: "计划不存在或已经用过" });
      }
      used.add(p.id);
      if (p.id === 1) throw new IpcError({ code: "io", message: "写入失败。磁盘没有变化" });
      return { snapshots: [131], record: "rec-4" };
    });
    const dialog = await openPolicy();
    await waitFor(() => expect(save()).toBeEnabled());
    fireEvent.click(save());
    await waitFor(() => expect(dialog).toHaveTextContent("写入失败。磁盘没有变化"));
    await waitFor(() => expect(save()).toBeEnabled());
    fireEvent.click(save());
    await waitFor(() => expect(useToast.getState().toast?.message).toContain("快照 #131"));
    expect(apply).toHaveBeenLastCalledWith(expect.objectContaining({ id: 2 }));
  });

  it("预览已经过期（plan-not-found）：重新出计划，写明原因，不自动应用", async () => {
    const planSync = vi
      .spyOn(kernel, "planSync")
      .mockResolvedValueOnce(makePlan({ id: 1 }))
      .mockResolvedValue(makePlan({ id: 2 }));
    const apply = vi
      .spyOn(kernel, "applyPlan")
      .mockRejectedValueOnce(new IpcError({ code: "plan-not-found", message: "计划不存在" }));
    const dialog = await openPolicy();
    await waitFor(() => expect(save()).toBeEnabled());
    fireEvent.click(save());
    await waitFor(() => expect(dialog).toHaveTextContent("这份预览已经过期，没有写入"));
    await waitFor(() => expect(planSync).toHaveBeenCalledTimes(2));
    expect(apply).toHaveBeenCalledTimes(1);
  });

  it("不可撤销的计划写明，成功提示不给撤销", async () => {
    vi.spyOn(kernel, "planSync").mockResolvedValue(makePlan({ irrevocable: true }));
    vi.spyOn(kernel, "applyPlan").mockResolvedValue({ snapshots: [130], record: "rec-3" });
    const dialog = await openPolicy();
    await waitFor(() => expect(dialog).toHaveTextContent("这次写入不能用快照撤销"));
    fireEvent.click(save());
    await waitFor(() => expect(useToast.getState().toast).not.toBeNull());
    expect(useToast.getState().toast?.actionLabel).toBeUndefined();
  });
});
