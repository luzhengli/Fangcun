import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { MemoryRouter, Route, Routes, useLocation } from "react-router";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { ModalHost } from "@/components/modals/ModalHost";
import { IpcError } from "@/ipc/client";
import { kernel } from "@/ipc/commands";
import type {
  ChangePlanExt,
  CheckupReport,
  EffectiveContextExt,
  Finding,
  SettingsForm,
  ToolInfo,
} from "@/ipc/types";
import { useModals, type WriteResult } from "@/state/modals";
import { useToast } from "@/state/toast";
import { useUi } from "@/state/ui";
import { InboxPage } from "./InboxPage";
import * as data from "./testData";
import { ALPHA, BETA, finding, project } from "./testData";

const SETTINGS: SettingsForm = {
  readOnly: false,
  notifyDrift: false,
  snapshotDays: 30,
  snapshotKeep: 10,
};

const TOOLS: ToolInfo[] = [
  { id: "claude-code", name: "Claude Code", support: "full", detected: true },
  { id: "codex", name: "Codex", support: "full", detected: true },
];

const PLAN: ChangePlanExt = {
  id: 1,
  title: "收录 pdf",
  changes: [
    { op: "add", path: "~/.fangcun/library/skills/pdf", detail: "存进资产库" },
    { op: "modify", path: "~/.claude/skills/pdf", detail: "换成软链" },
    { op: "modify", path: "~/.codex/skills/pdf", detail: "换成软链" },
  ],
  notes: [],
  blocked: false,
  writesKeychain: false,
  irrevocable: false,
  externalPaths: [],
};

function report(findings: Finding[]): CheckupReport {
  return {
    scannedAt: "2026-12-24T01:00:00Z",
    toolsScanned: 2,
    projectDirsScanned: 2,
    sessionsRead: 0,
    assetsFound: 3,
    duplicateCopies: 0,
    unknownSource: 0,
    findings,
    progress: { handled: 0, total: findings.length },
  };
}

/** 读得到 tdd 本地改动的上下文，只放弹窗用到的字段。 */
const DRIFTED = {
  projectName: "alpha",
  items: [{ name: "tdd", drift: { summary: "改了 SKILL.md", files: [] } }],
} as unknown as EffectiveContextExt;

let findings: Finding[] = [];
let settings: SettingsForm = SETTINGS;

beforeEach(() => {
  vi.restoreAllMocks();
  findings = [];
  settings = SETTINGS;
  useModals.setState({ modal: null, drawer: null });
  useToast.setState({ toast: null, errors: [] });
  useUi.setState({ tool: "claude-code", globalTool: "claude-code", sharedTab: "global" });
  vi.spyOn(kernel, "checkup").mockImplementation(async () => report(findings));
  vi.spyOn(kernel, "projects").mockResolvedValue([project(ALPHA), project(BETA)]);
  vi.spyOn(kernel, "tools").mockResolvedValue(TOOLS);
  vi.spyOn(kernel, "settings").mockImplementation(async () => settings);
  vi.spyOn(kernel, "lastUpstreamCheck").mockResolvedValue(null);
  vi.spyOn(kernel, "upstreamErrors").mockResolvedValue([]);
  vi.spyOn(kernel, "planFinding").mockResolvedValue(PLAN);
  vi.spyOn(kernel, "effectiveContext").mockResolvedValue(DRIFTED);
});

function Where() {
  return <div data-testid="where">{useLocation().pathname}</div>;
}

function renderInbox(url = "/inbox") {
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  const view = render(
    <QueryClientProvider client={client}>
      <MemoryRouter initialEntries={[url]}>
        <Routes>
          <Route path="/inbox" element={<InboxPage />} />
          <Route path="*" element={<div />} />
        </Routes>
        <Where />
        <ModalHost />
      </MemoryRouter>
    </QueryClientProvider>,
  );
  return { ...view, client };
}

const row = (id: string) => {
  const element = document.querySelector<HTMLElement>(`[data-finding="${id}"]`);
  if (!element) throw new Error(`没有这一行：${id}`);
  return element;
};
const ready = () => screen.findByTestId("inbox-conclusion");
const button = (id: string, name: string | RegExp) => within(row(id)).getByRole("button", { name });
/** 设置读到之前写入按钮是禁用的。 */
async function press(id: string, name: string) {
  await waitFor(() => expect(button(id, name)).toBeEnabled());
  fireEvent.click(button(id, name));
}
const expand = (id: string) =>
  fireEvent.click(within(row(id)).getByRole("button", { name: /^展开详情/ }));
const where = () => screen.getByTestId("where").textContent;
const modal = () => useModals.getState().modal;

describe("一行结论和分组", () => {
  it("写几件要处理、先看哪一件，组按影响排序，空组不出现", async () => {
    findings = [data.globalTax, data.drift, data.secretMcp];
    renderInbox();
    expect(await ready()).toHaveTextContent("3 件要处理，先看 1 处已提交的 MCP 配置里有明文密钥");
    expect(screen.getAllByRole("heading", { level: 2 }).map((h) => h.textContent)).toEqual([
      "明文密钥 · 1",
      "本地已改 · 1",
      "全局税 · 1",
    ]);
    await waitFor(() => expect(row(data.secretMcp.id)).toHaveTextContent("项目：alpha"));
    expect(row(data.secretMcp.id)).toHaveTextContent("1 处");
    expect(row(data.globalTax.id)).toHaveTextContent("每个项目 −0.6k");
  });

  it("搜索时写匹配数，搜不到时能清除", async () => {
    findings = [data.secretMcp, data.globalTax];
    renderInbox();
    await ready();
    const search = screen.getByPlaceholderText("搜索待处理项或路径…");
    fireEvent.change(search, { target: { value: "lark" } });
    expect(await ready()).toHaveTextContent("2 件要处理");
    expect(await ready()).toHaveTextContent("匹配 1 件");
    fireEvent.change(search, { target: { value: "zzz" } });
    expect(screen.getByText("没有匹配「zzz」的待处理项")).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "清除筛选" }));
    expect(row(data.globalTax.id)).toBeInTheDocument();
  });
});

describe("四种状态", () => {
  it("读取中不说没有", async () => {
    vi.spyOn(kernel, "checkup").mockReturnValue(new Promise(() => {}));
    renderInbox();
    expect(await screen.findByText("正在读取体检结果…")).toBeInTheDocument();
    expect(screen.queryByText("没有待处理项")).not.toBeInTheDocument();
  });

  it("失败写原因、给重试，计数写「—」", async () => {
    vi.spyOn(kernel, "checkup")
      .mockRejectedValueOnce(new Error("扫描缓存读不出来"))
      .mockImplementation(async () => report([data.drift]));
    renderInbox();
    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent("读取体检结果失败：扫描缓存读不出来");
    expect(screen.getByRole("heading", { level: 1 })).toHaveTextContent("收件箱—");
    fireEvent.click(within(alert).getByRole("button", { name: "重试" }));
    expect(await ready()).toHaveTextContent("1 件要处理");
  });

  it("空态给一个动作", async () => {
    renderInbox();
    expect(await screen.findByText("没有待处理项")).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "进入项目" }));
    expect(where()).toBe("/projects");
  });
});

describe("入口", () => {
  it("可收录的重复打开收录弹窗", async () => {
    findings = [data.duplicate];
    renderInbox();
    await ready();
    await press(data.duplicate.id, "收录到资产库");
    expect(modal()).toMatchObject({
      kind: "backup-keep",
      asset: "pdf",
      findingId: "duplicate:pdf",
      assetKind: "skill",
    });
  });

  it("可迁移的密钥打开迁移弹窗", async () => {
    findings = [data.secretMcp];
    vi.spyOn(kernel, "secretFindingStatus").mockResolvedValue([]);
    renderInbox();
    await ready();
    await press(data.secretMcp.id, "迁入钥匙串");
    expect(modal()).toMatchObject({ kind: "secret-migrate", findingId: "secret:mcp" });
  });

  it("内联凭据不开迁移弹窗，写明手动改哪里", async () => {
    findings = [data.secretInline];
    renderInbox();
    await ready();
    expand(data.secretInline.id);
    const card = row(data.secretInline.id);
    expect(card).toHaveTextContent("beta/.mcp.json");
    expect(card).toHaveTextContent("linear.args.1");
    expect(card).toHaveTextContent("不能一键迁移：手动改成环境变量引用。");
    await press(data.secretInline.id, "查看配置所在项目 →");
    expect(modal()).toBeNull();
    expect(where()).toBe(`/projects/${encodeURIComponent(BETA)}`);
  });

  it("资产库入口切到资产库页签", async () => {
    findings = [data.duplicateRepos];
    renderInbox();
    await ready();
    await press(data.duplicateRepos.id, "去技能库查看 →");
    expect(useUi.getState().sharedTab).toBe("library");
    expect(where()).toBe("/shared");
  });

  it("全局页入口带上工具", async () => {
    findings = [data.globalTax];
    useUi.setState({ sharedTab: "library" });
    renderInbox();
    await ready();
    await press(data.globalTax.id, "去全局页清理");
    expect(useUi.getState()).toMatchObject({ sharedTab: "global", globalTool: "codex" });
    expect(where()).toBe("/shared");
  });

  it("项目页入口带上工具，不写死 antigravity", async () => {
    findings = [data.truncated];
    renderInbox();
    await ready();
    await press(data.truncated.id, "查看指令文件");
    expect(useUi.getState().tool).toBe("codex");
    expect(where()).toBe(`/projects/${encodeURIComponent(ALPHA)}`);
  });

  it("全局加项目的发现让人选去哪", async () => {
    findings = [data.invalidRuleMixed];
    renderInbox();
    await ready();
    await press(data.invalidRuleMixed.id, "查看规则文件");
    const card = row(data.invalidRuleMixed.id);
    expect(within(card).getByRole("button", { name: "全局页" })).toBeInTheDocument();
    await waitFor(() => expect(within(card).getByRole("button", { name: "alpha" })).toHaveFocus());
    fireEvent.click(within(card).getByRole("button", { name: "alpha" }));
    expect(useUi.getState().tool).toBe("antigravity");
    expect(where()).toBe(`/projects/${encodeURIComponent(ALPHA)}`);
  });

  it("多个项目的更新先选项目再开弹窗", async () => {
    findings = [data.update];
    renderInbox();
    await ready();
    await press(data.update.id, "审阅更新");
    expect(modal()).toBeNull();
    fireEvent.click(within(row(data.update.id)).getByRole("button", { name: "beta" }));
    await waitFor(() =>
      expect(modal()).toMatchObject({ kind: "upgrade", projectRoot: BETA, asset: "review" }),
    );
  });

  it("当前工具读不到那一项时，换到读得到的工具再开弹窗", async () => {
    findings = [data.drift];
    vi.spyOn(kernel, "effectiveContext").mockImplementation(async (_root, tool) => {
      return tool === "codex" ? DRIFTED : ({ items: [] } as unknown as EffectiveContextExt);
    });
    renderInbox();
    await ready();
    await press(data.drift.id, "处理本地改动");
    await waitFor(() =>
      expect(modal()).toMatchObject({ kind: "drift", projectRoot: ALPHA, asset: "tdd" }),
    );
    expect(useUi.getState().tool).toBe("codex");
  });

  it("读取工具期间离开了收件箱，不再弹窗", async () => {
    findings = [data.drift];
    let done: (context: EffectiveContextExt) => void = () => {};
    vi.spyOn(kernel, "effectiveContext").mockReturnValue(
      new Promise((resolve) => {
        done = resolve;
      }),
    );
    const { unmount } = renderInbox();
    await ready();
    await press(data.drift.id, "处理本地改动");
    await waitFor(() => expect(kernel.effectiveContext).toHaveBeenCalled());
    unmount();
    await act(async () => done(DRIFTED));
    expect(modal()).toBeNull();
  });

  it("冲突带上工具打开冲突弹窗；MCP 的冲突不开弹窗", async () => {
    findings = [data.conflictSkill, data.conflictMcp];
    vi.spyOn(kernel, "globalOverview").mockReturnValue(new Promise(() => {}));
    renderInbox();
    await ready();
    await press(data.conflictMcp.id, "去项目查看 →");
    expect(modal()).toBeNull();
    expect(row(data.conflictMcp.id)).toHaveTextContent("同名冲突弹窗只处理技能");
    expect(
      within(row(data.conflictMcp.id)).getByRole("button", { name: "全局页" }),
    ).toBeInTheDocument();
    await press(data.conflictSkill.id, "解决冲突");
    await waitFor(() => expect(modal()).toMatchObject({ kind: "conflict", asset: "tdd" }));
    expect(useUi.getState().tool).toBe("codex");
  });

  it("没有入口的发现不给按钮，展开看位置和原因", async () => {
    const bare = finding({
      id: "x",
      category: "drift",
      locations: [{ path: "alpha/.agents/skills/x", detail: "abc", note: "本地已改", tone: null }],
    });
    findings = [bare];
    renderInbox();
    await ready();
    expect(within(row("x")).getAllByRole("button")).toHaveLength(1);
    expand("x");
    expect(row("x")).toHaveTextContent("这条没有给出处理入口。");
    expect(row("x")).toHaveTextContent("alpha/.agents/skills/x");
  });

  it("项目列表里没有的项目不给跳转", async () => {
    findings = [{ ...data.secretInline, project: "/gone", projects: ["/gone"] }];
    renderInbox();
    await ready();
    await waitFor(() =>
      expect(
        within(row("secret-inline:mcp")).queryByRole("button", { name: "查看配置所在项目 →" }),
      ).toBeNull(),
    );
    expand("secret-inline:mcp");
    expect(row("secret-inline:mcp")).toHaveTextContent("没有可打开的项目页：/gone");
  });
});

describe("可收录的重复就地列出会写入的位置", () => {
  it("展开后列出内核计划里的全部路径，不写任何文件", async () => {
    findings = [data.duplicate];
    const apply = vi.spyOn(kernel, "applyPlan");
    renderInbox();
    await ready();
    expect(kernel.planFinding).not.toHaveBeenCalled();
    expand(data.duplicate.id);
    const card = row(data.duplicate.id);
    expect(await within(card).findByText("会写入 · 3 处")).toBeInTheDocument();
    for (const change of PLAN.changes) expect(card).toHaveTextContent(change.path);
    expect(apply).not.toHaveBeenCalled();
  });

  it("同样的计划提示只写一次", async () => {
    findings = [data.duplicate];
    const note = { tone: "warning" as const, text: "有一份副本内容不同，另存为独立版本" };
    vi.spyOn(kernel, "planFinding").mockResolvedValue({ ...PLAN, notes: [note, note] });
    renderInbox();
    await ready();
    expand(data.duplicate.id);
    expect(await screen.findAllByText(note.text)).toHaveLength(1);
  });

  it("出计划失败写原因", async () => {
    findings = [data.duplicate];
    vi.spyOn(kernel, "planFinding").mockRejectedValue(new Error("副本读不出来"));
    renderInbox();
    await ready();
    expand(data.duplicate.id);
    expect(await screen.findByRole("alert")).toHaveTextContent("副本读不出来");
  });
});

describe("处理完停在原处", () => {
  it("收录后那一行标「已处理」，给结果和撤销，全部处理完给下一步", async () => {
    findings = [data.duplicate];
    vi.spyOn(kernel, "applyPlan").mockImplementation(async () => {
      findings = [
        {
          ...data.duplicate,
          status: "resolved",
          record: "rec-9",
          ready: false,
          action: "",
          title: "pdf 的副本都已收录",
          intro: "扫到的副本都已收录。",
        },
      ];
      return { snapshots: [42], record: "rec-9" };
    });
    renderInbox();
    await ready();
    await press(data.duplicate.id, "收录到资产库");
    const dialog = await screen.findByRole("dialog");
    await waitFor(() => expect(within(dialog).getByRole("button", { name: "收录" })).toBeEnabled());
    fireEvent.click(within(dialog).getByRole("button", { name: "收录" }));

    const card = await waitFor(() => {
      expect(row(data.duplicate.id)).toHaveTextContent("已处理");
      return row(data.duplicate.id);
    });
    expect(card).toHaveTextContent("已收录 pdf 到资产库 · 快照 #42");
    expect(await ready()).toHaveTextContent("1 件都处理完了。下一步：进入项目看看生效上下文。");
    expect(screen.getByRole("button", { name: "进入项目" })).toBeInTheDocument();
    await waitFor(() => expect(card.firstElementChild).toHaveFocus());
    fireEvent.click(within(card).getByRole("button", { name: "撤销" }));
    expect(modal()).toMatchObject({ kind: "rollback-preview", recordId: "rec-9" });
  });

  /** 弹窗写成功后回传结果再关掉（回传本身在各弹窗的测试里）。 */
  const applied = (result: WriteResult) => {
    const open = modal();
    act(() => {
      if (open && "onApplied" in open) open.onApplied?.(result);
      useModals.getState().closeModal();
    });
  };

  it("处理后内核不再报这一条，它仍留在原来的位置", async () => {
    findings = [data.secretMcp, data.drift, data.globalTax];
    const { client } = renderInbox();
    await ready();
    await press(data.drift.id, "处理本地改动");
    await waitFor(() => expect(modal()?.kind).toBe("drift"));
    const undo = vi.fn();
    findings = [data.secretMcp, data.globalTax];
    applied({ message: "已把 tdd 还原为锁定版 · 快照 #7", undo });
    await act(() => client.invalidateQueries({ queryKey: ["checkup"] }));

    await waitFor(() => expect(row(data.drift.id)).toHaveTextContent("已处理"));
    const card = row(data.drift.id);
    expect(card).toHaveTextContent("已把 tdd 还原为锁定版 · 快照 #7");
    expect(
      [...document.querySelectorAll("[data-finding]")].map((e) => e.getAttribute("data-finding")),
    ).toEqual([data.secretMcp.id, data.drift.id, data.globalTax.id]);
    expect(await ready()).toHaveTextContent("2 件要处理");
    fireEvent.click(within(card).getByRole("button", { name: "撤销" }));
    expect(undo).toHaveBeenCalled();
  });

  it("不能撤销的写入不给撤销", async () => {
    findings = [data.drift];
    const { client } = renderInbox();
    await ready();
    await press(data.drift.id, "处理本地改动");
    await waitFor(() => expect(modal()?.kind).toBe("drift"));
    findings = [];
    applied({ message: "已把 tdd 写回源仓库" });
    await act(() => client.invalidateQueries({ queryKey: ["checkup"] }));
    await waitFor(() => expect(row(data.drift.id)).toHaveTextContent("已处理"));
    expect(within(row(data.drift.id)).queryByRole("button", { name: "撤销" })).toBeNull();
  });

  it("取消弹窗后，之后的提示和消失都不算处理", async () => {
    findings = [data.drift, data.globalTax];
    const { client } = renderInbox();
    await ready();
    await press(data.drift.id, "处理本地改动");
    await waitFor(() => expect(modal()?.kind).toBe("drift"));
    act(() => useModals.getState().closeModal());
    await act(() => new Promise((resolve) => setTimeout(resolve, 5)));
    act(() => useToast.getState().show("别处的提示"));
    findings = [data.globalTax];
    await act(() => client.invalidateQueries({ queryKey: ["checkup"] }));
    await waitFor(() =>
      expect(document.querySelector(`[data-finding="${data.drift.id}"]`)).toBeNull(),
    );
  });
});

describe("从菜单栏带着 finding 进来", () => {
  it("展开那一条并把焦点放上去", async () => {
    findings = [data.secretMcp, data.detached];
    renderInbox(`/inbox?finding=${encodeURIComponent(data.detached.id)}`);
    await ready();
    const card = row(data.detached.id);
    await waitFor(() => expect(card.firstElementChild).toHaveFocus());
    expect(card).toHaveTextContent(data.detached.intro);
    expect(screen.queryByText("这件已经不在列表里。")).not.toBeInTheDocument();
  });

  it("找不到时说明已经不在列表里", async () => {
    findings = [data.secretMcp];
    renderInbox("/inbox?finding=drift%3Agone");
    expect(await screen.findByText("这件已经不在列表里。")).toBeInTheDocument();
  });
});

describe("键盘", () => {
  it("上下移动，回车展开和收起", async () => {
    findings = [data.secretMcp, data.globalTax];
    renderInbox();
    await ready();
    const first = row(data.secretMcp.id).firstElementChild as HTMLElement;
    const second = row(data.globalTax.id).firstElementChild as HTMLElement;
    first.focus();
    fireEvent.keyDown(first, { key: "ArrowDown" });
    expect(second).toHaveFocus();
    fireEvent.keyDown(second, { key: "ArrowUp" });
    expect(first).toHaveFocus();
    fireEvent.keyDown(first, { key: "Enter" });
    expect(row(data.secretMcp.id)).toHaveTextContent(data.secretMcp.intro);
    fireEvent.keyDown(first, { key: "Enter" });
    expect(row(data.secretMcp.id)).not.toHaveTextContent(data.secretMcp.intro);
  });
});

describe("只读模式", () => {
  it("写入按钮禁用并写原因，只查看的入口照常", async () => {
    settings = { ...SETTINGS, readOnly: true };
    findings = [data.secretMcp, data.duplicate, data.globalTax];
    renderInbox();
    await ready();
    await waitFor(() =>
      expect(button(data.secretMcp.id, "迁入钥匙串")).toHaveAttribute(
        "title",
        "只读模式，不写入任何文件",
      ),
    );
    expect(button(data.duplicate.id, "收录到资产库")).toBeDisabled();
    expect(screen.getByRole("button", { name: "检查更新" })).toBeDisabled();
    expect(button(data.globalTax.id, "去全局页清理")).toBeEnabled();
    expand(data.duplicate.id);
    expect(row(data.duplicate.id)).toHaveTextContent("只读模式，不写入任何文件");
    expect(kernel.planFinding).not.toHaveBeenCalled();
  });
});

describe("检查更新", () => {
  const check = async () => {
    const trigger = await screen.findByRole("button", { name: "检查更新" });
    await waitFor(() => expect(trigger).toBeEnabled());
    fireEvent.click(trigger);
  };

  it("写上次检查时间和没查到的来源", async () => {
    vi.spyOn(kernel, "lastUpstreamCheck").mockResolvedValue("2026-01-02T03:04:00");
    vi.spyOn(kernel, "upstreamErrors").mockResolvedValue([
      "review（github:a/b）：连接超时",
      "tdd（github:c/d）：没有权限",
    ]);
    renderInbox();
    expect(await screen.findByText(/上次检查更新：01-02 03:04/)).toBeInTheDocument();
    expect(screen.getByText("上次检查更新有 2 个来源没查到")).toBeInTheDocument();
    expect(screen.getByText("review（github:a/b）：连接超时")).toBeInTheDocument();
    expect(screen.getByText("tdd（github:c/d）：没有权限")).toBeInTheDocument();
  });

  it("没查过时写没查过", async () => {
    renderInbox();
    expect(await screen.findByText("还没有检查过更新")).toBeInTheDocument();
  });

  it("部分来源没查到时不报成功", async () => {
    vi.spyOn(kernel, "checkUpstream").mockResolvedValue({
      items: [],
      errors: ["review（github:a/b）：连接超时"],
    });
    renderInbox();
    await check();
    await waitFor(() => expect(useToast.getState().errors).toHaveLength(1));
    expect(useToast.getState().errors[0]?.message).toContain("1 个来源没查到");
    expect(useToast.getState().toast).toBeNull();
  });

  it("整个失败写原因，可重试", async () => {
    const run = vi
      .spyOn(kernel, "checkUpstream")
      .mockRejectedValue(new IpcError({ code: "internal", message: "断网了" }));
    renderInbox();
    await check();
    await waitFor(() =>
      expect(useToast.getState().errors[0]?.message).toBe("检查更新失败：断网了"),
    );
    act(() => useToast.getState().errors[0]?.onRetry?.());
    await waitFor(() => expect(run).toHaveBeenCalledTimes(2));
  });
});

describe("读取失败和处理过的行", () => {
  const refetch = (client: QueryClient) =>
    act(() => client.invalidateQueries({ queryKey: ["checkup"] }));
  const heading = () => screen.getByRole("heading", { level: 1 });
  const applied = (result: WriteResult) => {
    const open = modal();
    act(() => {
      if (open && "onApplied" in open) open.onApplied?.(result);
      useModals.getState().closeModal();
    });
  };

  it("读过是空的、刷新失败：页头写「—」，不写 0", async () => {
    const { client } = renderInbox();
    await screen.findByText("没有待处理项");
    vi.spyOn(kernel, "checkup").mockRejectedValue(new Error("扫描失败"));
    await refetch(client);
    expect(await screen.findByRole("alert")).toHaveTextContent("读取体检结果失败：扫描失败");
    expect(heading()).toHaveTextContent("收件箱—");
    expect(screen.queryByText("没有待处理项")).toBeNull();
  });

  it("有旧数据时刷新失败：件数留着并标出这次没读到", async () => {
    findings = [data.drift];
    const { client } = renderInbox();
    await ready();
    vi.spyOn(kernel, "checkup").mockRejectedValue(new Error("扫描失败"));
    await refetch(client);
    expect(await within(heading()).findByRole("img", { name: "这次没读到" })).toBeInTheDocument();
    expect(heading()).toHaveTextContent("收件箱1");
    expect(row(data.drift.id)).toBeInTheDocument();
  });

  it("多个项目的一条只处理了一部分：旧结果作废，之后消失也不拿它来配", async () => {
    findings = [data.update];
    const { client } = renderInbox();
    await ready();
    await press(data.update.id, "审阅更新");
    fireEvent.click(within(row(data.update.id)).getByRole("button", { name: "alpha" }));
    await waitFor(() => expect(modal()?.kind).toBe("upgrade"));
    findings = [{ ...data.update, projects: [BETA] }];
    applied({ message: "已升级 alpha 的 review" });
    await refetch(client);
    await waitFor(() => expect(row(data.update.id)).not.toHaveTextContent("alpha、beta · 项目"));
    await waitFor(() => expect(row(data.update.id)).toHaveTextContent("项目：beta"));
    findings = [];
    await refetch(client);
    expect(await screen.findByText("没有待处理项")).toBeInTheDocument();
    expect(screen.queryByText("已升级 alpha 的 review")).toBeNull();
  });

  it("主动重新体检后，处理过的行清掉；写入后的刷新照样停在原处", async () => {
    findings = [data.drift, data.globalTax];
    const { client } = renderInbox();
    await ready();
    await press(data.drift.id, "处理本地改动");
    await waitFor(() => expect(modal()?.kind).toBe("drift"));
    findings = [data.globalTax];
    applied({ message: "已把 tdd 还原为锁定版" });
    await refetch(client);
    await waitFor(() => expect(row(data.drift.id)).toHaveTextContent("已处理"));
    act(() => useUi.getState().noteRescan());
    expect(document.querySelector(`[data-finding="${data.drift.id}"]`)).toBeNull();
    expect(row(data.globalTax.id)).toBeInTheDocument();
  });

  it("冲突没带工具时，换到真的冲突的那个工具再开弹窗", async () => {
    findings = [{ ...data.conflictSkill, tool: undefined }];
    useUi.setState({ tool: "antigravity" });
    const copy = (scope: string, state: string | null) => ({
      name: "tdd",
      kind: "skill",
      scope,
      state,
    });
    vi.spyOn(kernel, "effectiveContext").mockImplementation(
      async (_root, tool) =>
        ({
          items:
            tool === "antigravity"
              ? [copy("project", null), copy("global", "overridden")]
              : [copy("project", "overridden"), copy("global", null)],
        }) as unknown as EffectiveContextExt,
    );
    vi.spyOn(kernel, "globalOverview").mockResolvedValue({
      rows: [{ kind: "skill", name: "tdd", members: ["tdd"] }],
    } as never);
    renderInbox();
    await ready();
    await press(data.conflictSkill.id, "解决冲突");
    await waitFor(() => expect(modal()).toMatchObject({ kind: "conflict", asset: "tdd" }));
    expect(useUi.getState().tool).toBe("claude-code");
  });
});
