import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import type { ReactNode } from "react";
import { MemoryRouter } from "react-router";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { IpcError } from "@/ipc/client";
import { kernel } from "@/ipc/commands";
import type {
  Applied,
  ChangePlanExt,
  DriftChoice,
  DriftInfo,
  EffectiveContextExt,
  EffectiveItemExt,
  GlobalOverviewExt,
  GlobalRowExt,
  ProjectSummaryExt,
  SecretFindingItem,
  SettingsForm,
  UpdateInfo,
} from "@/ipc/types";
import { useModals } from "@/state/modals";
import { useToast } from "@/state/toast";
import { useUi } from "@/state/ui";
import {
  ConflictModal,
  DriftModal,
  OnboardModal,
  SecretMigrateModal,
  UpgradeModal,
} from "./WorkflowModals";

/* ---------- 内核 DTO 形状的数据 ---------- */

function plan(id: number, over: Partial<ChangePlanExt> = {}): ChangePlanExt {
  return {
    id,
    title: `计划 ${id}`,
    changes: [{ op: "modify", path: `file-${id}.toml`, detail: "改内容" }],
    notes: [],
    blocked: false,
    writesKeychain: false,
    irrevocable: false,
    externalPaths: [],
    ...over,
  };
}

const APPLIED: Applied = { snapshots: [127], record: "rec-127" };

const SETTINGS: SettingsForm = {
  readOnly: false,
  notifyDrift: false,
  snapshotDays: 30,
  snapshotKeep: 10,
};

function item(over: Partial<EffectiveItemExt>): EffectiveItemExt {
  return {
    id: "skill:tdd",
    name: "tdd",
    kind: "skill",
    version: "a1b2c3",
    scope: "project",
    bundle: null,
    state: "drifted",
    label: "本地已改",
    resident: null,
    counted: true,
    location: ".agents/skills/tdd",
    linkTarget: null,
    source: "local:mine",
    hasScripts: false,
    members: [],
    command: null,
    declared: [],
    reason: "",
    triggers: 0,
    toolUsage: [],
    files: [],
    secrets: [],
    recent: [],
    drift: null,
    update: null,
    overriddenBy: null,
    disable: null,
    ruleTrigger: null,
    ruleGlobs: null,
    truncated: false,
    aboveRoot: false,
    manualOnly: false,
    lazy: false,
    hasPlaintextSecret: false,
    ...over,
  };
}

function context(items: EffectiveItemExt[]): EffectiveContextExt {
  return {
    tool: "claude-code",
    projectName: "demo",
    projectPath: "~/code/demo",
    hasManifest: true,
    mode: "vendor",
    targets: ["claude-code"],
    budget: { limit: 20000, used: { tokens: 0, chars: 0 } } as never,
    items,
    observed: [],
    observedMissing: [],
  };
}

const DRIFT: DriftInfo = {
  locked: "4d9b1eb",
  summary: "多 1 行。",
  files: [
    {
      path: "SKILL.md",
      op: "modify",
      added: 1,
      removed: 0,
      script: false,
      binary: false,
      truncated: 0,
      lines: [{ kind: "add", text: "新的一行" }],
    },
  ],
  shared: false,
  original: true,
  promoteBlocked: null,
  others: [],
};

const UPDATE: UpdateInfo = {
  from: "a1b2c3",
  to: "b7e9f0",
  scripts: true,
  files: [
    {
      path: "scripts/run.sh",
      op: "add",
      added: 80,
      removed: 0,
      script: true,
      binary: false,
      truncated: 20,
      lines: [{ kind: "add", text: "echo hi" }],
    },
  ],
  others: [
    { project: "/p/free", name: "free", note: "跟随 main · 链接" },
    { project: "/p/dirty", name: "dirty", note: "跟随 main · 链接", blocked: "local-changes" },
    { project: "/p/bundle", name: "bundled", note: "固定 a1 · 链接", blocked: "bundle" },
  ],
};

function summaryOf(id: string, name: string, registered = true): ProjectSummaryExt {
  return {
    id,
    name,
    path: `~${id}`,
    state: null,
    lastSeen: null,
    sessions: 0,
    tools: [],
    registered,
    missing: false,
    pending: 0,
  };
}

function globalRow(over: Partial<GlobalRowExt>): GlobalRowExt {
  return {
    id: "g1",
    name: "design",
    kind: "skill",
    count: 1,
    members: ["design"],
    location: "~/.claude/skills/design",
    source: null,
    version: "v1",
    resident: null,
    usedBy: 0,
    status: "same-name-conflict" as GlobalRowExt["status"],
    overridden: 0,
    conflicts: 1,
    hasScripts: false,
    command: null,
    usage: [],
    distribution: [],
    summary: "",
    advice: "",
    actions: [],
    inLibrary: false,
    recent: [],
    ...over,
  };
}

function overviewOf(rows: GlobalRowExt[]): GlobalOverviewExt {
  return { rows } as unknown as GlobalOverviewExt;
}

function secret(over: Partial<SecretFindingItem>): SecretFindingItem {
  return {
    id: "/p/demo/.mcp.json::mcpServers.stripe::env.STRIPE_API_KEY",
    projectRoot: "/p/demo",
    projectName: "demo",
    registered: true,
    file: ".mcp.json",
    server: "stripe",
    field: "env.STRIPE_API_KEY",
    tool: "claude-code",
    suggestedRef: "stripe-api-key",
    collision: false,
    alreadyStoredSame: false,
    toolNote: "将改写为环境变量引用并同步写入本机个人配置 ~/.claude.json，MCP 保持不断连",
    ...over,
  };
}

/** 内核 `manual_reason` 的原样说法。 */
const MANUAL_REASON = "需要手动处理：Antigravity 没有声明 env 能引用环境变量，方寸不改 env.API_KEY";
const MANUAL = secret({
  id: "/p/demo/.agents/mcp_config.json::mcpServers.agy::env.API_KEY",
  file: ".agents/mcp_config.json",
  server: "agy",
  field: "env.API_KEY",
  tool: "antigravity",
  suggestedRef: "agy-api-key",
  toolNote: MANUAL_REASON,
  manual: true,
});

/* ---------- 渲染 ---------- */

function renderModal(node: ReactNode) {
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  return render(
    <QueryClientProvider client={client}>
      <MemoryRouter>{node}</MemoryRouter>
    </QueryClientProvider>,
  );
}

function deferred<T>() {
  let resolve!: (value: T) => void;
  let reject!: (error: unknown) => void;
  const promise = new Promise<T>((res, rej) => {
    resolve = res;
    reject = rej;
  });
  return { promise, resolve, reject };
}

const primary = () => document.querySelector("[data-dialog-primary]") as HTMLButtonElement;
const dialog = () => screen.getByRole("dialog");
const cmdEnter = () => fireEvent.keyDown(dialog(), { key: "Enter", metaKey: true });

async function ready() {
  await waitFor(() => expect(primary()).toBeEnabled());
}

const stale = () =>
  new IpcError({
    code: "stale-plan",
    message: "预览期间文件已变动（/p/demo/x），未执行任何写入，请重新生成预览",
  });

beforeEach(() => {
  useToast.setState({ toast: null, errors: [] });
  useModals.setState({ modal: null, drawer: null });
  useUi.setState({ tool: "claude-code" });
  vi.spyOn(kernel, "settings").mockResolvedValue(SETTINGS);
  vi.spyOn(kernel, "tools").mockResolvedValue([]);
});

afterEach(() => {
  vi.restoreAllMocks();
});

/* ==================== 本地改动 ==================== */

describe("DriftModal", () => {
  const open = (onClose = vi.fn(), onApplied = vi.fn()) =>
    renderModal(
      <DriftModal
        projectRoot="/p/demo"
        asset="tdd"
        itemName="tdd"
        onClose={onClose}
        onApplied={onApplied}
      />,
    );

  const mockContext = (drift: DriftInfo = DRIFT) =>
    vi.spyOn(kernel, "effectiveContext").mockResolvedValue(context([item({ drift })]));

  const mockPlans = () => {
    let id = 0;
    const made: ChangePlanExt[] = [];
    const spy = vi.spyOn(kernel, "planDrift").mockImplementation(async (_r, _a, choice) => {
      id += 1;
      const next = plan(id, {
        changes: [{ op: "modify", path: `${choice}-${id}.md`, detail: "改内容" }],
        irrevocable: choice === "promote",
      });
      made.push(next);
      return next;
    });
    return { spy, made };
  };

  it("三项按固定顺序、都不预选，没选之前不出计划、不能写入", async () => {
    mockContext();
    const { spy } = mockPlans();
    open();

    const radios = await screen.findAllByRole("radio");
    expect(radios.map((r) => (r as HTMLInputElement).checked)).toEqual([false, false, false]);
    const text = dialog().textContent ?? "";
    const order = ["写回源仓库", "还原锁定版", "转为项目独立文件"].map((t) => text.indexOf(t));
    expect([...order].sort((a, b) => a - b)).toEqual(order);
    expect(order.every((i) => i >= 0)).toBe(true);
    expect(primary()).toBeDisabled();
    expect(within(dialog()).getByText("先选一种处理方式")).toBeInTheDocument();
    cmdEnter();
    expect(spy).not.toHaveBeenCalled();
  });

  it("选中后列出清单，写入的就是屏幕上那一份，提示带快照号和撤销", async () => {
    mockContext();
    const { made } = mockPlans();
    const apply = vi.spyOn(kernel, "applyPlan").mockResolvedValue(APPLIED);
    const onClose = vi.fn();
    const onApplied = vi.fn();
    open(onClose, onApplied);

    fireEvent.click(await screen.findByRole("radio", { name: /还原锁定版/ }));
    expect(await screen.findByText("discard-1.md")).toBeInTheDocument();
    await ready();
    expect(primary()).toHaveTextContent("还原锁定版");
    fireEvent.click(primary());

    await waitFor(() => expect(onClose).toHaveBeenCalled());
    expect(apply).toHaveBeenCalledTimes(1);
    expect(apply.mock.calls[0]?.[0]).toBe(made[0]);
    expect(useToast.getState().toast?.message).toContain("快照 #127");
    expect(useToast.getState().toast?.actionLabel).toBe("预览撤销");
    // 结果明确回传给打开它的页面，带撤销入口。
    expect(onApplied).toHaveBeenCalledWith({
      message: expect.stringContaining("快照 #127"),
      undo: expect.any(Function),
    });
    act(() => onApplied.mock.calls[0]?.[0].undo());
    expect(useModals.getState().modal).toMatchObject({ kind: "rollback-preview" });
  });

  it("换选项时旧清单消失、旧计划不能写入，换回去也重新出计划", async () => {
    mockContext();
    const slow = deferred<ChangePlanExt>();
    const spy = vi
      .spyOn(kernel, "planDrift")
      .mockImplementationOnce(async () =>
        plan(1, { changes: [{ op: "modify", path: "old.md", detail: "" }] }),
      )
      .mockImplementationOnce(() => slow.promise)
      .mockImplementationOnce(async () =>
        plan(3, { changes: [{ op: "modify", path: "again.md", detail: "" }] }),
      );
    const apply = vi.spyOn(kernel, "applyPlan").mockResolvedValue(APPLIED);
    open();

    fireEvent.click(await screen.findByRole("radio", { name: /还原锁定版/ }));
    await screen.findByText("old.md");
    await ready();
    fireEvent.click(screen.getByRole("radio", { name: /转为项目独立文件/ }));
    expect(screen.queryByText("old.md")).not.toBeInTheDocument();
    expect(primary()).toBeDisabled();
    cmdEnter();
    expect(apply).not.toHaveBeenCalled();

    fireEvent.click(screen.getByRole("radio", { name: /还原锁定版/ }));
    expect(await screen.findByText("again.md")).toBeInTheDocument();
    expect(screen.queryByText("old.md")).not.toBeInTheDocument();
    expect(spy).toHaveBeenCalledTimes(3);
  });

  it("stale-plan 留在弹窗里，重新出计划，不自动应用", async () => {
    mockContext();
    const { spy, made } = mockPlans();
    const apply = vi.spyOn(kernel, "applyPlan").mockRejectedValueOnce(stale());
    const onClose = vi.fn();
    open(onClose);

    fireEvent.click(await screen.findByRole("radio", { name: /还原锁定版/ }));
    await ready();
    fireEvent.click(primary());

    expect(await screen.findByText(/文件在预览之后变了/)).toBeInTheDocument();
    expect(await screen.findByText("discard-2.md")).toBeInTheDocument();
    expect(screen.queryByText("discard-1.md")).not.toBeInTheDocument();
    await ready();
    expect(spy).toHaveBeenCalledTimes(2);
    expect(apply).toHaveBeenCalledTimes(1);
    expect(onClose).not.toHaveBeenCalled();

    apply.mockResolvedValueOnce(APPLIED);
    fireEvent.click(primary());
    await waitFor(() => expect(onClose).toHaveBeenCalled());
    expect(apply.mock.calls[1]?.[0]).toBe(made[1]);
  });

  it("应用失败留在弹窗里，写明磁盘现状，再确认用的是新计划", async () => {
    mockContext();
    const { made } = mockPlans();
    const apply = vi
      .spyOn(kernel, "applyPlan")
      .mockRejectedValueOnce(new IpcError({ code: "io", message: "写入失败。磁盘没有变化" }));
    open();

    fireEvent.click(await screen.findByRole("radio", { name: /还原锁定版/ }));
    await ready();
    fireEvent.click(primary());

    expect(await screen.findByText(/处理 tdd 的本地改动失败.*磁盘没有变化/)).toBeInTheDocument();
    await screen.findByText("discard-2.md");
    await ready();
    apply.mockResolvedValueOnce(APPLIED);
    fireEvent.click(primary());
    await waitFor(() => expect(apply).toHaveBeenCalledTimes(2));
    expect(apply.mock.calls[1]?.[0]).toBe(made[1]);
  });

  it("写回源仓库在选项和主按钮旁写明不能撤销，成功提示不给撤销", async () => {
    mockContext();
    mockPlans();
    vi.spyOn(kernel, "applyPlan").mockResolvedValue(APPLIED);
    const onClose = vi.fn();
    const onApplied = vi.fn();
    open(onClose, onApplied);

    const radio = await screen.findByRole("radio", { name: /写回源仓库/ });
    expect(radio.closest("label")).toHaveTextContent("不能用快照撤销");
    fireEvent.click(radio);
    await ready();
    expect(screen.getByTestId("irreversible-note")).toHaveTextContent("不能用快照撤销");
    fireEvent.click(primary());

    await waitFor(() => expect(onClose).toHaveBeenCalled());
    expect(useToast.getState().toast?.message).toContain("写回");
    expect(useToast.getState().toast?.actionLabel).toBeUndefined();
    expect(onApplied).toHaveBeenCalledWith({ message: expect.stringContaining("写回") });
  });

  it("来源有未提交改动时照实显示内核原因，不能写入", async () => {
    mockContext();
    const reason = "写回源仓库：源仓库 ~/code/mine 里的 tdd 有还没提交的改动，写回会覆盖它们。";
    vi.spyOn(kernel, "planDrift").mockRejectedValue(
      new IpcError({ code: "blocked", message: reason }),
    );
    open();

    fireEvent.click(await screen.findByRole("radio", { name: /写回源仓库/ }));
    expect(await screen.findByText(/还没提交的改动/)).toBeInTheDocument();
    expect(primary()).toBeDisabled();
  });

  it("plan.blocked 时禁用并写原因，清单和提示照常列出", async () => {
    mockContext();
    vi.spyOn(kernel, "planDrift").mockResolvedValue(
      plan(1, { blocked: true, notes: [{ tone: "danger", text: "不能应用的原因" }] }),
    );
    open();

    fireEvent.click(await screen.findByRole("radio", { name: /还原锁定版/ }));
    expect(await screen.findByText("不能应用的原因")).toBeInTheDocument();
    expect(screen.getByText("file-1.toml")).toBeInTheDocument();
    expect(primary()).toBeDisabled();
    expect(within(dialog()).getByText(/当前变更不能写入/)).toBeInTheDocument();
  });

  it("写不回、取不回原版的选项禁用并写原因", async () => {
    mockContext({ ...DRIFT, promoteBlocked: "GitHub 来源的回流还没开放", original: false });
    mockPlans();
    open();

    expect(await screen.findByRole("radio", { name: /写回源仓库/ })).toBeDisabled();
    expect(screen.getByText("GitHub 来源的回流还没开放")).toBeInTheDocument();
    expect(screen.getByRole("radio", { name: /还原锁定版/ })).toBeDisabled();
    expect(screen.getByRole("radio", { name: /转为项目独立文件/ })).toBeEnabled();
  });

  it("只读模式不出计划，写明原因", async () => {
    vi.spyOn(kernel, "settings").mockResolvedValue({ ...SETTINGS, readOnly: true });
    mockContext();
    const { spy } = mockPlans();
    open();

    fireEvent.click(await screen.findByRole("radio", { name: /还原锁定版/ }));
    expect(await screen.findByText("只读模式，不写入任何文件")).toBeInTheDocument();
    expect(primary()).toBeDisabled();
    expect(spy).not.toHaveBeenCalled();
  });

  it("读取中不显示结论", async () => {
    vi.spyOn(kernel, "effectiveContext").mockReturnValue(new Promise(() => {}));
    open();
    expect(await screen.findByText("正在读取本地改动…")).toBeInTheDocument();
    expect(screen.queryByRole("radio")).not.toBeInTheDocument();
    expect(primary()).toBeDisabled();
  });

  it("读取失败写原因", async () => {
    vi.spyOn(kernel, "effectiveContext").mockRejectedValue(
      new IpcError({ code: "parse", message: "解析 fangcun.lock 失败" }),
    );
    open();
    expect(await screen.findByText(/读取本地改动失败/)).toBeInTheDocument();
    expect(screen.getByText(/解析 fangcun.lock 失败/)).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "重试" })).toBeInTheDocument();
  });

  it("没有本地改动时给空态", async () => {
    vi.spyOn(kernel, "effectiveContext").mockResolvedValue(context([item({ drift: null })]));
    open();
    expect(await screen.findByText(/没有找到 tdd 的本地改动/)).toBeInTheDocument();
    expect(primary()).toBeDisabled();
  });
});

/* ==================== 升级 ==================== */

describe("UpgradeModal", () => {
  const open = (onClose = vi.fn()) =>
    renderModal(
      <UpgradeModal projectRoot="/p/demo" asset="tdd" itemName="tdd" onClose={onClose} />,
    );

  const mockContext = (update: UpdateInfo | null = UPDATE) =>
    vi
      .spyOn(kernel, "effectiveContext")
      .mockResolvedValue(context([item({ state: "updatable", update })]));

  const mockPlans = () => {
    let id = 0;
    const made: ChangePlanExt[] = [];
    const spy = vi.spyOn(kernel, "planSync").mockImplementation(async () => {
      id += 1;
      const next = plan(id, {
        changes: [{ op: "modify", path: `lock-${id}`, detail: "升级" }],
      });
      made.push(next);
      return next;
    });
    return { spy, made };
  };

  const review = () => fireEvent.click(screen.getByTestId("toggle-script-diff-btn"));

  it("默认只选当前项目，升不了的项目不可选并写原因", async () => {
    mockContext();
    const { spy } = mockPlans();
    open();

    await screen.findByText("lock-1");
    expect(spy).toHaveBeenCalledWith("/p/demo", [
      { op: "upgrade", asset: "tdd", projects: ["/p/demo"] },
    ]);
    expect(screen.getByRole("checkbox", { name: /free/ })).not.toBeChecked();
    expect(screen.getByRole("checkbox", { name: /dirty/ })).toBeDisabled();
    expect(screen.getByRole("checkbox", { name: /bundled/ })).toBeDisabled();
    expect(screen.getByRole("checkbox", { name: /dirty/ }).closest("label")).toHaveTextContent(
      "本地已改",
    );
    expect(screen.getByRole("checkbox", { name: /bundled/ }).closest("label")).toHaveTextContent(
      "套装",
    );
  });

  it("差异列表为空时写明取不到内容，不说没有差异", async () => {
    mockContext({
      ...UPDATE,
      files: [],
      scripts: false,
      others: [{ project: "/p/gone", name: "gone", note: "跟随 main", blocked: "unavailable" }],
    });
    vi.spyOn(kernel, "planSync").mockResolvedValue(
      plan(1, {
        changes: [],
        notes: [{ tone: "warning", text: "demo 取不到新版本内容，这次没有升" }],
      }),
    );
    open();
    const dialog = await screen.findByRole("dialog");
    expect(await screen.findByTestId("update-content-missing")).toHaveTextContent(
      "取不到新版本内容，看不到改了什么。重新检查更新后再试。",
    );
    expect(dialog).not.toHaveTextContent(/没有差异|0 个文件/);
    expect(screen.getByRole("checkbox", { name: /gone/ })).toBeDisabled();
    expect(screen.getByRole("checkbox", { name: /gone/ }).closest("label")).toHaveTextContent(
      "取不到新版本内容，重新检查更新后再试",
    );
    expect(await screen.findByText("demo 取不到新版本内容，这次没有升")).toBeInTheDocument();
    expect(primary()).toBeDisabled();
  });

  it("看不到改了什么时，计划非空也不能写入", async () => {
    mockContext({ ...UPDATE, files: [], scripts: false });
    mockPlans();
    open();
    await screen.findByText("lock-1");
    expect(primary()).toBeDisabled();
  });

  it("脚本没展开复核时不能写入，截断的行数照实写出", async () => {
    mockContext();
    mockPlans();
    const apply = vi.spyOn(kernel, "applyPlan").mockResolvedValue(APPLIED);
    open();

    await screen.findByText("lock-1");
    expect(primary()).toBeDisabled();
    cmdEnter();
    expect(apply).not.toHaveBeenCalled();
    review();
    expect(await screen.findByText(/还有 20 行没有列出/)).toBeInTheDocument();
    await ready();
  });

  it("换选项目重新出清单，旧计划不能写入，写入的是新清单", async () => {
    mockContext();
    const slow = deferred<ChangePlanExt>();
    const spy = vi
      .spyOn(kernel, "planSync")
      .mockImplementationOnce(async () =>
        plan(1, { changes: [{ op: "modify", path: "one-project", detail: "" }] }),
      )
      .mockImplementationOnce(() => slow.promise);
    const apply = vi.spyOn(kernel, "applyPlan").mockResolvedValue(APPLIED);
    open();

    await screen.findByText("one-project");
    review();
    await ready();
    fireEvent.click(screen.getByRole("checkbox", { name: /free/ }));
    expect(screen.queryByText("one-project")).not.toBeInTheDocument();
    expect(primary()).toBeDisabled();
    cmdEnter();
    expect(apply).not.toHaveBeenCalled();
    expect(spy).toHaveBeenLastCalledWith("/p/demo", [
      { op: "upgrade", asset: "tdd", projects: ["/p/demo", "/p/free"] },
    ]);

    const second = plan(2, { changes: [{ op: "modify", path: "two-projects", detail: "" }] });
    await act(async () => slow.resolve(second));
    await screen.findByText("two-projects");
    await ready();
    fireEvent.click(primary());
    await waitFor(() => expect(apply).toHaveBeenCalledTimes(1));
    expect(apply.mock.calls[0]?.[0]).toBe(second);
  });

  it("stale-plan 重新出清单，不自动应用", async () => {
    mockContext();
    const { spy } = mockPlans();
    const apply = vi.spyOn(kernel, "applyPlan").mockRejectedValue(stale());
    const onClose = vi.fn();
    open(onClose);

    await screen.findByText("lock-1");
    review();
    await ready();
    fireEvent.click(primary());

    expect(await screen.findByText(/文件在预览之后变了/)).toBeInTheDocument();
    expect(await screen.findByText("lock-2")).toBeInTheDocument();
    expect(spy).toHaveBeenCalledTimes(2);
    expect(apply).toHaveBeenCalledTimes(1);
    expect(onClose).not.toHaveBeenCalled();
  });

  it("本项目这一项本地已改时写明会跳过", async () => {
    vi.spyOn(kernel, "effectiveContext").mockResolvedValue(
      context([item({ update: UPDATE, drift: DRIFT })]),
    );
    vi.spyOn(kernel, "planSync").mockRejectedValue(
      new IpcError({ code: "blocked", message: "没有升级任何项。demo 的 tdd 本地已改" }),
    );
    open();
    expect(await screen.findByText(/本地已改，这次会跳过/)).toBeInTheDocument();
    expect(await screen.findByText(/没有升级任何项/)).toBeInTheDocument();
    expect(primary()).toBeDisabled();
  });

  it("读取失败和没有更新各有说法", async () => {
    vi.spyOn(kernel, "effectiveContext").mockRejectedValueOnce(
      new IpcError({ code: "io", message: "读不了清单" }),
    );
    const first = open();
    expect(await screen.findByText(/读取更新内容失败/)).toBeInTheDocument();
    first.unmount();

    mockContext(null);
    const spy = vi.spyOn(kernel, "planSync");
    open();
    expect(await screen.findByText(/没有找到 tdd 可升级的版本/)).toBeInTheDocument();
    expect(spy).not.toHaveBeenCalled();
  });

  it("读取中", async () => {
    vi.spyOn(kernel, "effectiveContext").mockReturnValue(new Promise(() => {}));
    open();
    expect(await screen.findByText("正在读取更新内容…")).toBeInTheDocument();
    expect(primary()).toBeDisabled();
  });
});

/* ==================== 同名冲突 ==================== */

describe("ConflictModal", () => {
  const open = () =>
    renderModal(
      <ConflictModal projectRoot="/p/demo" asset="design" itemName="design" onClose={vi.fn()} />,
    );

  const rows = [
    globalRow({
      usage: [
        { name: "other", path: "~/p/other", mark: "used", triggers: 2 },
        { name: "loose", path: "~/p/loose", mark: "used", triggers: 1 },
      ],
    }),
  ];
  const projects = [
    summaryOf("/p/demo", "demo"),
    summaryOf("/p/other", "other"),
    summaryOf("/p/loose", "loose", false),
  ];

  const mockData = () => {
    vi.spyOn(kernel, "globalOverview").mockResolvedValue(overviewOf(rows));
    vi.spyOn(kernel, "projects").mockResolvedValue(projects);
  };

  const spies = () => ({
    demote: vi
      .spyOn(kernel, "planDemoteGlobal")
      .mockResolvedValue(plan(1, { notes: [{ tone: "warning", text: "loose 移除后读不到" }] })),
    adopt: vi.spyOn(kernel, "planAdoptAndRemoveGlobal").mockResolvedValue(plan(2)),
    drop: vi.spyOn(kernel, "planSync").mockResolvedValue(plan(3)),
  });

  it("全局层没读完之前不出任何计划", async () => {
    vi.spyOn(kernel, "globalOverview").mockReturnValue(new Promise(() => {}));
    vi.spyOn(kernel, "projects").mockResolvedValue(projects);
    const s = spies();
    open();

    expect(await screen.findByText("正在读取全局层和项目列表…")).toBeInTheDocument();
    expect(s.demote).not.toHaveBeenCalled();
    expect(s.adopt).not.toHaveBeenCalled();
    expect(primary()).toBeDisabled();
  });

  it("全局层读取失败时不出计划", async () => {
    vi.spyOn(kernel, "globalOverview").mockRejectedValue(
      new IpcError({ code: "io", message: "扫描失败" }),
    );
    vi.spyOn(kernel, "projects").mockResolvedValue(projects);
    const s = spies();
    open();

    expect(await screen.findByText(/读取全局层和项目列表失败/)).toBeInTheDocument();
    expect(s.demote).not.toHaveBeenCalled();
    expect(s.adopt).not.toHaveBeenCalled();
    expect(primary()).toBeDisabled();
  });

  it("写清两项后果，计划提示照显示，换选项后重新出计划", async () => {
    mockData();
    const s = spies();
    const apply = vi.spyOn(kernel, "applyPlan").mockResolvedValue(APPLIED);
    open();

    expect(await screen.findByText("loose 移除后读不到")).toBeInTheDocument();
    expect(s.demote).toHaveBeenCalledWith(["design"], ["/p/other"]);
    expect(dialog()).toHaveTextContent("1 个已接入项目");
    expect(dialog()).toHaveTextContent("loose");
    expect(screen.getByRole("button", { name: "确认解决" })).toBeEnabled();

    fireEvent.click(screen.getByRole("radio", { name: /移除本项目那一份/ }));
    expect(screen.queryByText("file-1.toml")).not.toBeInTheDocument();
    expect(await screen.findByText("file-3.toml")).toBeInTheDocument();
    expect(s.drop).toHaveBeenCalledWith("/p/demo", [
      { op: "remove", kind: "skill", name: "design" },
    ]);
    await ready();
    fireEvent.click(primary());
    await waitFor(() => expect(apply).toHaveBeenCalledTimes(1));
    expect(apply.mock.calls[0]?.[0]?.id).toBe(3);
  });

  it("全局层那一项是 MCP 时不按技能处理", async () => {
    vi.spyOn(kernel, "globalOverview").mockResolvedValue(overviewOf([globalRow({ kind: "mcp" })]));
    vi.spyOn(kernel, "projects").mockResolvedValue(projects);
    const s = spies();
    open();

    expect(await screen.findByText(/是 MCP 服务/)).toBeInTheDocument();
    expect(s.demote).not.toHaveBeenCalled();
    expect(s.adopt).not.toHaveBeenCalled();
    expect(s.drop).not.toHaveBeenCalled();
    expect(primary()).toBeDisabled();
  });
});

/* ==================== 接入 ==================== */

describe("OnboardModal", () => {
  const open = () =>
    renderModal(
      <OnboardModal
        projectRoot="/p/demo"
        projectName="demo"
        projectPathDisplay="~/p/demo"
        onClose={vi.fn()}
      />,
    );

  const suggest = () =>
    vi.spyOn(kernel, "suggestMode").mockResolvedValue({ mode: "vendor", committers: 3 });

  it("计划没算出来时不显示假清单", async () => {
    suggest();
    vi.spyOn(kernel, "planInit").mockReturnValue(new Promise(() => {}));
    open();
    expect(await screen.findByText("正在计算会改哪些文件")).toBeInTheDocument();
    expect(screen.queryByText("fangcun.toml")).not.toBeInTheDocument();
    expect(screen.queryByText("fangcun.lock")).not.toBeInTheDocument();
    expect(primary()).toBeDisabled();
  });

  it("出计划失败时写原因，不显示假清单", async () => {
    suggest();
    vi.spyOn(kernel, "planInit").mockRejectedValue(
      new IpcError({ code: "blocked", message: "~/p 是主目录，不能接入" }),
    );
    open();
    expect(await screen.findByText(/是主目录，不能接入/)).toBeInTheDocument();
    expect(screen.queryByText("fangcun.toml")).not.toBeInTheDocument();
    expect(primary()).toBeDisabled();
  });

  it("本机来源和迁入钥匙串的项都列出，写入的是屏幕上那一份", async () => {
    suggest();
    const shown = plan(5, {
      changes: [
        { op: "add", path: "fangcun.toml", detail: "1 项" },
        { op: "add", path: "~/.fangcun/sources.toml", detail: "记下本机来源 mine" },
        { op: "add", path: "钥匙串 github-token", detail: "存入 · 值不记录" },
      ],
      writesKeychain: true,
    });
    const init = vi.spyOn(kernel, "planInit").mockResolvedValue(shown);
    const apply = vi.spyOn(kernel, "applyPlan").mockResolvedValue(APPLIED);
    open();

    expect(await screen.findByText("记下本机来源 mine")).toBeInTheDocument();
    expect(screen.getByText("钥匙串 github-token")).toBeInTheDocument();
    expect(screen.getByText(/3 位提交者/)).toBeInTheDocument();
    expect(init).toHaveBeenCalledWith("/p/demo", "vendor");
    expect(screen.getByText(/钥匙串条目不随文件回滚删除/)).toBeInTheDocument();
    await ready();
    fireEvent.click(primary());
    await waitFor(() => expect(apply).toHaveBeenCalledTimes(1));
    expect(apply.mock.calls[0]?.[0]).toBe(shown);
  });

  it("换同步方式重新出清单", async () => {
    suggest();
    const init = vi
      .spyOn(kernel, "planInit")
      .mockImplementation(async (_r, mode) =>
        plan(1, { changes: [{ op: "add", path: `manifest-${mode}`, detail: "" }] }),
      );
    open();
    await screen.findByText("manifest-vendor");
    fireEvent.click(screen.getByRole("button", { name: "修改" }));
    fireEvent.click(screen.getByRole("radio", { name: /本机软链/ }));
    expect(screen.queryByText("manifest-vendor")).not.toBeInTheDocument();
    expect(await screen.findByText("manifest-link")).toBeInTheDocument();
    expect(init).toHaveBeenLastCalledWith("/p/demo", "link");
  });

  it("读不到建议时写原因，手动选了才出计划", async () => {
    vi.spyOn(kernel, "suggestMode").mockRejectedValue(
      new IpcError({ code: "io", message: "读不了 git 历史" }),
    );
    const init = vi.spyOn(kernel, "planInit").mockResolvedValue(plan(1));
    open();
    expect(await screen.findByText(/读不了 git 历史/)).toBeInTheDocument();
    expect(init).not.toHaveBeenCalled();
    fireEvent.click(screen.getByRole("radio", { name: /拷入仓库/ }));
    expect(await screen.findByText("file-1.toml")).toBeInTheDocument();
  });

  it("已经登记过的项目没有要写的内容", async () => {
    suggest();
    vi.spyOn(kernel, "planInit").mockResolvedValue(
      plan(1, { title: "demo 已经登记过", changes: [] }),
    );
    open();
    expect(await screen.findByText("没有列出要写入的内容")).toBeInTheDocument();
    expect(primary()).toBeDisabled();
  });
});

/* ==================== 迁移密钥 ==================== */

describe("SecretMigrateModal", () => {
  const open = () =>
    renderModal(<SecretMigrateModal findingId="secret:mcp" title="明文密钥" onClose={vi.fn()} />);

  const manualNote = {
    tone: "warning" as const,
    text: `${MANUAL_REASON}（~/p/demo/.agents/mcp_config.json · agy）`,
  };

  const mockStatus = (items: SecretFindingItem[]) => {
    vi.spyOn(kernel, "secretFindingStatus").mockResolvedValue(items);
  };

  it("手动处理的项单列并写原因，只迁能迁的，同一句提示只出现一次", async () => {
    mockStatus([secret({}), MANUAL]);
    const backup =
      "~/.claude.json 里另有 1 处明文这次不改；为了能撤销，也备份进钥匙串（快照里只放占位）";
    const migrate = vi.spyOn(kernel, "planSecretMigrate").mockResolvedValue(
      plan(1, {
        writesKeychain: true,
        notes: [manualNote, { tone: "info", text: backup }],
      }),
    );
    open();

    const manual = await screen.findByTestId("manual-secrets");
    expect(manual).toHaveTextContent("agy");
    expect(manual).toHaveTextContent("没有声明 env 能引用环境变量");
    expect(await screen.findByText(backup)).toBeInTheDocument();
    expect(screen.getAllByText(/没有声明 env 能引用环境变量/)).toHaveLength(1);
    expect(screen.getAllByLabelText("钥匙串引用名")).toHaveLength(1);
    expect(migrate).toHaveBeenCalledWith("secret:mcp", [
      { id: secret({}).id, refName: "stripe-api-key", overwrite: false },
    ]);
  });

  it("钥匙串提示不重复（V-27）", async () => {
    mockStatus([secret({})]);
    vi.spyOn(kernel, "planSecretMigrate").mockResolvedValue(
      plan(1, {
        writesKeychain: true,
        notes: [{ tone: "warning", text: "钥匙串条目不随文件回滚自动删除。" }],
      }),
    );
    open();
    await screen.findByText("file-1.toml");
    expect(screen.getAllByText(/钥匙串条目不随/)).toHaveLength(1);
  });

  it("能不能自动迁看 manual 字段，不看说明怎么开头", async () => {
    mockStatus([
      secret({ server: "locked", manual: true, toolNote: "这个字段方寸不改。" }),
      secret({
        id: "other",
        server: "other",
        manual: false,
        toolNote: "需要手动处理的旧说法，实际能迁。",
      }),
    ]);
    vi.spyOn(kernel, "planSecretMigrate").mockResolvedValue(plan(1));
    open();
    const box = await screen.findByTestId("manual-secrets");
    expect(box).toHaveTextContent("需要手动处理 1 处");
    expect(box).toHaveTextContent("locked");
    expect(screen.getAllByLabelText("钥匙串引用名")).toHaveLength(1);
  });

  it("全部要手动处理时写明要改哪里", async () => {
    mockStatus([MANUAL]);
    open();
    const manual = await screen.findByTestId("manual-secrets");
    expect(manual).toHaveTextContent(".agents/mcp_config.json · agy.env.API_KEY");
    expect(manual).toHaveTextContent("要改的是上面列出的文件和字段");
    expect(screen.getByRole("dialog")).not.toHaveTextContent("写入钥匙串");
  });

  it("全部要手动处理时不给写入按钮，也不出计划", async () => {
    mockStatus([MANUAL]);
    const migrate = vi.spyOn(kernel, "planSecretMigrate");
    open();
    expect(await screen.findByTestId("manual-secrets")).toHaveTextContent("agy");
    expect(screen.queryByRole("button", { name: /迁入钥匙串/ })).not.toBeInTheDocument();
    expect(primary()).toBeNull();
    expect(migrate).not.toHaveBeenCalled();
  });

  it("勾选覆盖后迁到原名并标不可撤销，改引用名会取消覆盖", async () => {
    mockStatus([secret({ collision: true })]);
    const migrate = vi
      .spyOn(kernel, "planSecretMigrate")
      .mockImplementation(async (_id, overrides) =>
        plan(1, {
          irrevocable: Boolean(overrides[0]?.overwrite),
          writesKeychain: true,
        }),
      );
    vi.spyOn(kernel, "applyPlan").mockResolvedValue(APPLIED);
    open();

    const input = await screen.findByLabelText("钥匙串引用名");
    expect(input).toHaveValue("demo-stripe-api-key");
    fireEvent.click(screen.getByRole("checkbox", { name: /覆盖/ }));
    expect(input).toHaveValue("stripe-api-key");
    await waitFor(() =>
      expect(migrate).toHaveBeenLastCalledWith("secret:mcp", [
        { id: secret({}).id, refName: "stripe-api-key", overwrite: true },
      ]),
    );
    await ready();
    expect(screen.getByTestId("irreversible-note")).toHaveTextContent("不能用快照撤销");

    fireEvent.change(input, { target: { value: "stripe-work" } });
    expect(screen.getByRole("checkbox", { name: /覆盖/ })).not.toBeChecked();
    await waitFor(() =>
      expect(migrate).toHaveBeenLastCalledWith("secret:mcp", [
        { id: secret({}).id, refName: "stripe-work", overwrite: false },
      ]),
    );
    await ready();
    fireEvent.click(primary());
    await waitFor(() => expect(useToast.getState().toast?.message).toContain("钥匙串"));
  });

  it("不可撤销的迁移成功后提示不给撤销", async () => {
    mockStatus([secret({})]);
    vi.spyOn(kernel, "planSecretMigrate").mockResolvedValue(
      plan(1, { irrevocable: true, writesKeychain: true }),
    );
    vi.spyOn(kernel, "applyPlan").mockResolvedValue(APPLIED);
    open();
    await ready();
    fireEvent.click(primary());
    await waitFor(() => expect(useToast.getState().toast?.message).toContain("快照 #127"));
    expect(useToast.getState().toast?.actionLabel).toBeUndefined();
  });

  it("填了像密钥的引用名不送内核，旧计划不能应用", async () => {
    mockStatus([secret({})]);
    const migrate = vi.spyOn(kernel, "planSecretMigrate").mockResolvedValue(plan(1));
    const apply = vi.spyOn(kernel, "applyPlan");
    open();
    await ready();
    migrate.mockClear();
    fireEvent.change(screen.getByLabelText("钥匙串引用名"), {
      target: { value: "sk-live-abcdefgh12345678" },
    });
    expect(screen.queryByText("file-1.toml")).not.toBeInTheDocument();
    expect(primary()).toBeDisabled();
    cmdEnter();
    expect(migrate).not.toHaveBeenCalled();
    expect(apply).not.toHaveBeenCalled();
  });

  it("读取中和读取失败不显示空结论", async () => {
    vi.spyOn(kernel, "secretFindingStatus").mockReturnValueOnce(new Promise(() => {}));
    const first = open();
    expect(await screen.findByText("正在读取明文密钥位置…")).toBeInTheDocument();
    expect(screen.queryByText(/当前未发现/)).not.toBeInTheDocument();
    first.unmount();

    vi.spyOn(kernel, "secretFindingStatus").mockRejectedValue(
      new IpcError({ code: "secret", message: "读钥匙串失败" }),
    );
    open();
    expect(await screen.findByText(/读钥匙串失败/)).toBeInTheDocument();
    expect(screen.queryByText(/当前未发现/)).not.toBeInTheDocument();
    expect(primary()).toBeDisabled();
  });
});

// 保证 DriftChoice 三个值都在类型里（内核改名时这里先报错）。
const _choices: DriftChoice[] = ["promote", "discard", "fork"];
void _choices;

/* ==================== 弹窗关掉、对象换掉 ==================== */

describe("改动类弹窗的边界", () => {
  const tdd = () =>
    vi
      .spyOn(kernel, "effectiveContext")
      .mockResolvedValue(
        context([item({ drift: DRIFT }), item({ id: "skill:grill", name: "grill", drift: DRIFT })]),
      );

  it("换了处理对象就回到三项都不选", async () => {
    tdd();
    vi.spyOn(kernel, "planDrift").mockResolvedValue(plan(1));
    const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
    const tree = (asset: string) => (
      <QueryClientProvider client={client}>
        <MemoryRouter>
          <DriftModal projectRoot="/p/demo" asset={asset} itemName={asset} onClose={vi.fn()} />
        </MemoryRouter>
      </QueryClientProvider>
    );
    const view = render(tree("tdd"));
    fireEvent.click(await screen.findByRole("radio", { name: /还原锁定版/ }));
    await ready();

    view.rerender(tree("grill"));
    const radios = await screen.findAllByRole("radio");
    expect(radios.map((r) => (r as HTMLInputElement).checked)).toEqual([false, false, false]);
    expect(primary()).toBeDisabled();
  });

  it("写入中关掉弹窗，失败照样报出来", async () => {
    tdd();
    vi.spyOn(kernel, "planDrift").mockResolvedValue(plan(1));
    const slow = deferred<Applied>();
    vi.spyOn(kernel, "applyPlan").mockReturnValue(slow.promise);
    const view = renderModal(
      <DriftModal projectRoot="/p/demo" asset="tdd" itemName="tdd" onClose={vi.fn()} />,
    );
    fireEvent.click(await screen.findByRole("radio", { name: /还原锁定版/ }));
    await ready();
    fireEvent.click(primary());
    expect(primary()).toHaveTextContent("写入中…");
    view.unmount();

    await act(async () => slow.reject(new IpcError({ code: "io", message: "写入失败" })));
    expect(useToast.getState().errors[0]?.message).toBe(
      "处理 tdd 的本地改动失败：写入失败。磁盘是否已改动未知，请到时光机核对",
    );
  });

  it("写入中点右上角关闭不关弹窗", async () => {
    tdd();
    vi.spyOn(kernel, "planDrift").mockResolvedValue(plan(1));
    const slow = deferred<Applied>();
    vi.spyOn(kernel, "applyPlan").mockReturnValue(slow.promise);
    const onClose = vi.fn();
    renderModal(<DriftModal projectRoot="/p/demo" asset="tdd" itemName="tdd" onClose={onClose} />);
    fireEvent.click(await screen.findByRole("radio", { name: /还原锁定版/ }));
    await ready();
    fireEvent.click(primary());
    fireEvent.click(screen.getByRole("button", { name: "关闭弹窗" }));
    fireEvent.keyDown(document.activeElement ?? document.body, { key: "Escape" });
    expect(onClose).not.toHaveBeenCalled();
  });

  it("没有可处理的内容时，原因不写成还没做选择", async () => {
    vi.spyOn(kernel, "secretFindingStatus").mockResolvedValue([]);
    renderModal(<SecretMigrateModal findingId="secret:mcp" title="明文密钥" onClose={vi.fn()} />);
    expect(await screen.findByText("没有可迁入的明文密钥")).toBeInTheDocument();
  });
});

describe("失败提示不因内核数据变化而消失", () => {
  it("迁移写到一半失败、重读后没有可迁的项，失败原因仍在", async () => {
    vi.spyOn(kernel, "secretFindingStatus")
      .mockResolvedValueOnce([secret({})])
      .mockResolvedValue([]);
    vi.spyOn(kernel, "planSecretMigrate").mockResolvedValue(plan(1, { writesKeychain: true }));
    vi.spyOn(kernel, "applyPlan").mockRejectedValue(
      new IpcError({ code: "io", message: "写 .mcp.json 失败" }),
    );
    renderModal(<SecretMigrateModal findingId="secret:mcp" title="明文密钥" onClose={vi.fn()} />);
    await ready();
    fireEvent.click(primary());

    expect(await screen.findByText(/当前未发现需要迁移/)).toBeInTheDocument();
    expect(screen.getByText(/迁入钥匙串失败：写 .mcp.json 失败/)).toBeInTheDocument();
    expect(primary()).toBeDisabled();
  });
});
