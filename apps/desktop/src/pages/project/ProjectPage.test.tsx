import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { createMemoryRouter, RouterProvider } from "react-router";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { routes } from "@/app/router";
import { kernel } from "@/ipc/commands";
import { fixtureStore, resetFixtures } from "@/ipc/fixtures/store";
import {
  isValidSecretRefName,
  looksLikePlaintextSecret,
  normalizeSecretRefName,
} from "@/lib/format";
import { useDrafts } from "@/state/drafts";
import { useModals } from "@/state/modals";
import { useToast } from "@/state/toast";
import { useUi } from "@/state/ui";

function bindFixtureSpies() {
  vi.spyOn(kernel, "tools").mockImplementation(async () => fixtureStore.tools());
  vi.spyOn(kernel, "overview").mockImplementation(async () => fixtureStore.overview());
  vi.spyOn(kernel, "projects").mockImplementation(async () => fixtureStore.projects());
  vi.spyOn(kernel, "checkup").mockImplementation(async () => fixtureStore.checkup());
  vi.spyOn(kernel, "settings").mockImplementation(async () => fixtureStore.settings());
  vi.spyOn(kernel, "effectiveContext").mockImplementation(async (r, t) =>
    fixtureStore.effectiveContext(r, t),
  );
  vi.spyOn(kernel, "globalOverview").mockImplementation(async (t) =>
    fixtureStore.globalOverview(t),
  );
  vi.spyOn(kernel, "libraryOverview").mockImplementation(async () =>
    fixtureStore.libraryOverview(),
  );
  vi.spyOn(kernel, "activity").mockImplementation(async (f) => fixtureStore.activity(f));
  vi.spyOn(kernel, "planSync").mockImplementation(async (r, e = []) => fixtureStore.planSync(r, e));
  vi.spyOn(kernel, "applyPlan").mockImplementation(async (p) => fixtureStore.applyPlan(p));
  vi.spyOn(kernel, "planRollbackRecord").mockImplementation(async (id) =>
    fixtureStore.planRollbackRecord(id),
  );
  vi.spyOn(kernel, "inspectObserved").mockImplementation(async (path) =>
    fixtureStore.inspectObserved(path),
  );
  vi.spyOn(kernel, "secrets").mockImplementation(async () => fixtureStore.secrets());
  vi.spyOn(kernel, "recheckProject").mockResolvedValue([]);
}

function renderProject(path = "/projects") {
  const router = createMemoryRouter(routes, { initialEntries: [path] });
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  render(
    <QueryClientProvider client={client}>
      <RouterProvider router={router} />
    </QueryClientProvider>,
  );
  return { router, client };
}

describe("项目上下文工作台（方案 B Round 2 + Antigravity 原生支持）", () => {
  beforeEach(() => {
    resetFixtures("daily");
    bindFixtureSpies();
    useUi.setState({
      theme: "light",
      tool: "claude-code",
      globalTool: "claude-code",
      sharedTab: "global",
      budgetMode: "kind",
      settingsOpen: false,
      paletteOpen: false,
    });
    useDrafts.setState({ byProject: {} });
    useModals.setState({ drawer: null, modal: null });
    useToast.setState({ toast: null });
  });

  afterEach(() => {
    vi.restoreAllMocks();
  });

  it("紧凑预算条与 MCP 大小未知展示，行内 0 个实心蓝主钮，开关仅出现在安全全局项", async () => {
    renderProject();
    await screen.findByTestId("budget-strip");

    // 零虚构 MCP token，显示「大小未知」
    expect(screen.getAllByText("大小未知").length).toBeGreaterThan(0);

    // 项目级 MCP `github` 绝不画行内开关，仅给「移除」
    const githubRow = document.querySelector('[data-item-row="github"]') as HTMLElement;
    expect(within(githubRow).queryByRole("switch")).not.toBeInTheDocument();
    expect(within(githubRow).getByRole("button", { name: "移除" })).toBeInTheDocument();

    // 冲突卡片绝不画行内开关，仅给描边「解决冲突」
    const conflictCard = document.querySelector("[data-conflict-card]") as HTMLElement;
    expect(within(conflictCard).queryByRole("switch")).not.toBeInTheDocument();
    expect(within(conflictCard).getByRole("button", { name: "解决冲突" })).toBeInTheDocument();

    // 全局安全项 `lark-doc` 具备行内开关
    const larkRow = document.querySelector('[data-item-row^="lark-doc"]') as HTMLElement;
    const sw = within(larkRow).getByRole("switch");
    expect(sw).toHaveAttribute("aria-checked", "true");
  });

  it("整行可点并用底色标选中，行内开关不打开抽屉，↑↓ 移动、↩ 打开", async () => {
    renderProject();
    await screen.findByTestId("budget-strip");
    const row = document.querySelector('[data-item-row="lark-doc"]') as HTMLElement;

    fireEvent.click(within(row).getByRole("switch"));
    expect(useModals.getState().drawer).toBeNull();

    // 真实浏览器里点可聚焦的行会先聚焦它
    row.focus();
    fireEvent.click(row);
    expect(useModals.getState().drawer).toMatchObject({ kind: "item" });
    await waitFor(() => expect(row.className).toContain(" bg-fill-1"));
    act(() => useModals.getState().closeDrawer());
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    await waitFor(() => expect(document.activeElement).toBe(row));
    // 选中底色只在抽屉打开时有
    expect(row.className).not.toContain(" bg-fill-1");

    const rows = Array.from(document.querySelectorAll<HTMLElement>("[data-list-row]"));
    const at = rows.indexOf(row);
    row.focus();
    fireEvent.keyDown(row, { key: "ArrowDown" });
    expect(document.activeElement).toBe(rows[at + 1]);
    fireEvent.keyDown(rows[at + 1] as HTMLElement, { key: "ArrowUp" });
    expect(document.activeElement).toBe(row);
    fireEvent.keyDown(row, { key: "Enter" });
    expect(useModals.getState().drawer).toMatchObject({ kind: "item" });
  });

  it("停用全局技能 → 实时更新预算预览 → 落盘后立即移出预算条并撤销先看回滚清单", async () => {
    renderProject();
    const budgetNum = await screen.findByTestId("live-budget-num");
    expect(budgetNum.textContent).toBe("10.7k");

    // 拨关独立全局技能 lark-doc (1.2k) -> 预算实时降至 9.5k 并亮出底部确认条
    const larkRow = document.querySelector('[data-item-row="lark-doc"]') as HTMLElement;
    fireEvent.click(within(larkRow).getByRole("switch"));

    expect(screen.getByTestId("live-budget-num").textContent).toBe("9.5k");
    const dock = await screen.findByTestId("apply-dock");
    const applyBtn = within(dock).getByTestId("dock-apply-btn");
    expect(applyBtn).toHaveTextContent("写入");

    // 落盘写入后：等待最新 plan 就绪再点击写入，底条收起，预算条固定为 9.5k，Toast 出现「预览撤销」
    await waitFor(() => expect(applyBtn).toBeEnabled());
    fireEvent.click(applyBtn);
    const toast = await screen.findByTestId("toast-host");
    expect(within(toast).getByRole("button", { name: "预览撤销" })).toBeInTheDocument();
    await waitFor(() => {
      expect(screen.queryByTestId("apply-dock")).not.toBeInTheDocument();
      expect(screen.getByTestId("live-budget-num").textContent).toBe("9.5k");
    });

    // 点 Toast「预览撤销」-> 回滚清单确认后，磁盘与预算真实还原为 10.7k
    fireEvent.click(within(toast).getByRole("button", { name: "预览撤销" }));
    const preview = await screen.findByRole("dialog");
    const confirm = within(preview).getByRole("button", { name: "确认回滚" });
    await waitFor(() => expect(confirm).toBeEnabled());
    expect(screen.getByTestId("live-budget-num").textContent).toBe("9.5k");
    fireEvent.click(confirm);
    await waitFor(() => {
      expect(screen.getByTestId("live-budget-num").textContent).toBe("10.7k");
    });
  });

  it("Wave 2 回归：lark-* 技能逐个独立展示（零分组折叠）、统一 SearchInput 实时过滤、52px 可拖拽顶栏", async () => {
    renderProject();
    await screen.findByTestId("budget-strip");

    // Item 1: 独立 lark-* 技能，绝无合并分组文案
    for (const skill of [
      "lark-doc",
      "lark-im",
      "lark-base",
      "lark-calendar",
      "lark-sheets",
      "lark-drive",
    ]) {
      expect(document.querySelector(`[data-item-row="${skill}"]`)).toBeInTheDocument();
    }
    expect(screen.queryByText(/等\s*\d+\s*项/)).not.toBeInTheDocument();
    expect(screen.queryByText(/lark-\*/)).not.toBeInTheDocument();

    // Item 2: 统一 28px 紧凑 SearchInput 置于 PageHeader 固定搜索槽位，支持过滤与清空
    const searchSlot = document.querySelector("[data-header-search-slot]") as HTMLElement;
    expect(searchSlot).toBeInTheDocument();
    const searchWrap = searchSlot.querySelector("[data-unified-search]") as HTMLElement;
    expect(searchWrap).toBeInTheDocument();
    expect(searchWrap.className).toContain("h-[28px]");
    const searchBox = within(searchWrap).getByRole("textbox");
    fireEvent.change(searchBox, { target: { value: "lark-im" } });
    expect(document.querySelector('[data-item-row="lark-im"]')).toBeInTheDocument();
    expect(document.querySelector('[data-item-row="lark-doc"]')).not.toBeInTheDocument();
    fireEvent.click(within(searchWrap).getByRole("button", { name: "清空搜索" }));
    expect(document.querySelector('[data-item-row="lark-doc"]')).toBeInTheDocument();

    // Item 1 & 5: AgentDropdown 锚定于固定槽位，52px 顶栏具备拖拽与动态磨砂材质
    const agentSlot = document.querySelector("[data-header-agent-slot]") as HTMLElement;
    expect(agentSlot).toBeInTheDocument();
    expect(agentSlot.querySelector("#project-agent-dropdown")).toBeInTheDocument();
    const header = document.querySelector("[data-page-header]") as HTMLElement;
    expect(header).toHaveAttribute("data-tauri-drag-region");
    expect(header.className).toContain("h-[52px]");
    expect(header.className).toContain("bg-glass-header");
    expect(header.className).toContain("fc-glass-bar");

    // Item 3: 冲突卡片采用统一 1px 语义细描边，不再使用粗左竖条
    const conflictCard = document.querySelector("[data-conflict-card]") as HTMLElement;
    expect(conflictCard.className).not.toContain("border-l-[2.5px]");
    expect(conflictCard.className).toContain("border-warn-border");
  });

  it("停用全局 MCP 触及 ~/.claude.json 自动升格为「核对并写入」弹层并警示 Antigravity 保持加载", async () => {
    renderProject();
    await screen.findByTestId("budget-strip");

    const ctx7Row = document.querySelector('[data-item-row="context7"]') as HTMLElement;
    fireEvent.click(within(ctx7Row).getByRole("switch"));

    const dock = await screen.findByTestId("apply-dock");
    expect(within(dock).getByTestId("dock-apply-btn")).toHaveTextContent("核对并写入");
    expect(within(dock).getByText(/Antigravity 不支持按项目停用全局 MCP/)).toBeInTheDocument();

    // 切到 Antigravity 视图：全局 MCP 不画开关且仍保持生效态
    useUi.getState().setTool("antigravity");
    await waitFor(() => {
      const agyRow = document.querySelector('[data-item-row="context7"]') as HTMLElement;
      expect(within(agyRow).queryByRole("switch")).not.toBeInTheDocument();
      expect(within(agyRow).getByText(/仅可在全局停用（其他工具已停用）/)).toBeInTheDocument();
    });
  });

  it("Antigravity 视图正确展示规则四态、失效规则、grill-me 0.0k、与整行可点只读观察项", async () => {
    useUi.getState().setTool("antigravity");
    renderProject();

    await screen.findByText("code-style.md");
    expect(screen.getByText("db-migrations.md")).toBeInTheDocument();
    expect(screen.getByText("frontend-css.md")).toBeInTheDocument();
    expect(screen.getByText("release-notes.md")).toBeInTheDocument();
    expect(screen.getByText("legacy-draft.md")).toBeInTheDocument();
    expect(screen.getByText(/配置有误 · 未加载/)).toBeInTheDocument();

    // grill-me 仅手动触发计 0.0k
    const grillRow = document.querySelector('[data-item-row="grill-me"]') as HTMLElement;
    expect(within(grillRow).getByText("0.0k")).toBeInTheDocument();

    // 整行点击只读观察项 Hook 打开 440px 脱敏预览抽屉
    const obsRow = document.querySelector('[data-observed-row="orca-status"]') as HTMLElement;
    fireEvent.click(obsRow);
    expect(await screen.findByText("内容预览（只读）")).toBeInTheDocument();
    expect(await screen.findByText(/notify-status running/)).toBeInTheDocument();
  });

  it("含脚本更新弹层强制展开真实代码 Diff 后才解锁提交按钮；自定义 MCP 拦截 sk- 明文密钥", async () => {
    renderProject();
    await screen.findByTestId("budget-strip");

    // 1) 含脚本升级门禁
    const tddRow = document.querySelector('[data-item-row="tdd"]') as HTMLElement;
    fireEvent.click(within(tddRow).getByRole("button", { name: "审阅更新" }));
    const submitBtn = await screen.findByTestId("upgrade-submit-btn");
    expect(submitBtn).toBeDisabled();

    fireEvent.click(screen.getByTestId("toggle-script-diff-btn"));
    expect(await screen.findByText(/\+ #!\/bin\/sh/)).toBeInTheDocument();
    expect(submitBtn).toBeEnabled();

    fireEvent.click(screen.getByRole("button", { name: "取消" }));

    // 2) 自定义 MCP 明文密钥拦截
    fireEvent.click(screen.getByRole("button", { name: "添加" }));
    const customMcpTab = await screen.findByRole("tab", { name: "自定义 MCP" });
    fireEvent.mouseDown(customMcpTab, { button: 0 });
    fireEvent.click(customMcpTab);
    const secInput = await screen.findByLabelText("密钥引用名");
    fireEvent.change(secInput, { target: { value: "sk-live-secret1234567890" } });
    expect(await screen.findByTestId("mcp-plaintext-error")).toBeInTheDocument();
    expect(screen.getByTestId("add-asset-submit")).toBeDisabled();
  });

  it("真实内核形态：未备份全局技能支持行内开关、同名双行自动合卡、首次新建 .agents/skills.json 不误升格弹层", async () => {
    useUi.getState().setTool("antigravity");
    vi.spyOn(kernel, "effectiveContext").mockResolvedValue({
      tool: "antigravity",
      projectName: "payments",
      projectPath: "~/code/payments",
      hasManifest: true,
      mode: "vendor",
      targets: ["antigravity"],
      budget: { instructions: 0, skills: 3400, mcp: 0, mcpUnestimated: 0, limit: 20000 },
      items: [
        {
          id: "skill:global:lark-doc",
          name: "lark-doc",
          kind: "skill",
          version: "a1b2c3d",
          scope: "global",
          bundle: null,
          state: "unknown-source",
          label: "来源未知",
          resident: 2000,
          counted: true,
          location: "~/.agents/skills/lark-doc",
          linkTarget: null,
          source: null,
          hasScripts: false,
          members: [],
          command: null,
          declared: [],
          reason: "外部手动安装",
          triggers: 0,
          toolUsage: [],
          drift: null,
          update: null,
          files: [],
          secrets: [],
          recent: [],
          overriddenBy: null,
          disable: {
            active: false,
            idle: false,
            names: ["lark-doc"],
            note: "Antigravity 通过 .agents/skills.json 的 exclude 停用",
            unsupported: null,
          },
          ruleTrigger: null,
          ruleGlobs: null,
          truncated: false,
          aboveRoot: false,
          manualOnly: false,
          lazy: false,
          hasPlaintextSecret: false,
        },
        {
          id: "skill:project:frontend-design",
          name: "frontend-design",
          kind: "skill",
          version: "p999999",
          scope: "project",
          bundle: null,
          state: "synced",
          label: "覆盖全局层同名项",
          resident: 1400,
          counted: true,
          location: ".agents/skills/frontend-design",
          linkTarget: null,
          source: "github:anthropics/skills",
          hasScripts: false,
          members: [],
          command: null,
          declared: [],
          reason: "项目优先",
          triggers: 5,
          toolUsage: [],
          drift: null,
          update: null,
          files: [],
          secrets: [],
          recent: [],
          overriddenBy: null,
          disable: null,
          ruleTrigger: null,
          ruleGlobs: null,
          truncated: false,
          aboveRoot: false,
          manualOnly: false,
          lazy: false,
          hasPlaintextSecret: false,
        },
        {
          id: "skill:global:frontend-design",
          name: "frontend-design",
          kind: "skill",
          version: "g111111",
          scope: "global",
          bundle: null,
          state: "overridden",
          label: "被项目层同名项覆盖",
          resident: 1400,
          counted: false,
          location: "~/.agents/skills/frontend-design",
          linkTarget: null,
          source: "github:anthropics/skills",
          hasScripts: false,
          members: [],
          command: null,
          declared: [],
          reason: "被覆盖",
          triggers: 0,
          toolUsage: [],
          drift: null,
          update: null,
          files: [],
          secrets: [],
          recent: [],
          overriddenBy: "skill:project:frontend-design",
          disable: null,
          ruleTrigger: null,
          ruleGlobs: null,
          truncated: false,
          aboveRoot: false,
          manualOnly: false,
          lazy: false,
          hasPlaintextSecret: false,
        },
      ],
      observed: [],
      observedMissing: [],
    });
    vi.spyOn(kernel, "planSync").mockResolvedValue({
      id: 42,
      title: "同步 2 处变更",
      changes: [
        { op: "modify", path: "fangcun.toml", detail: "更新停用列表", diff: null },
        { op: "add", path: ".agents/skills.json", detail: "加入 exclude", diff: null },
        {
          op: "modify",
          path: "~/.fangcun/state/projects/payments.json",
          detail: "记录台账",
          diff: null,
        },
      ],
      notes: [],
      blocked: false,
      writesKeychain: false,
      irrevocable: false,
      externalPaths: [],
    });

    renderProject();
    await screen.findByTestId("budget-strip");

    // 1) 同名双行已自动聚合为单张冲突卡（Antigravity 1px 语义细描边，零粗左竖条）
    const conflictCards = document.querySelectorAll("[data-conflict-card]");
    expect(conflictCards.length).toBe(1);
    expect((conflictCards[0] as HTMLElement).className).toContain("border-ok-border");
    expect((conflictCards[0] as HTMLElement).className).not.toContain("border-l-[2.5px]");
    expect(
      within(conflictCards[0] as HTMLElement).getByText("项目优先自动覆盖全局"),
    ).toBeInTheDocument();

    // 2) 未备份全局技能 lark-doc 既归一化文案又保留行内开关
    const larkRow = document.querySelector('[data-item-row="lark-doc"]') as HTMLElement;
    expect(within(larkRow).getByText("外部手动安装（未备份）")).toBeInTheDocument();
    fireEvent.click(within(larkRow).getByRole("switch"));

    // 3) 首次新增 .agents/skills.json 与写入内部 ~/.fangcun/ 不误升格为弹层，也绝不打印 MCP ~/.claude.json 误报
    const dock = await screen.findByTestId("apply-dock");
    await waitFor(() => {
      const btn = within(dock).getByTestId("dock-apply-btn");
      expect(btn).toHaveTextContent("写入");
      expect(btn).toBeEnabled();
    });
    expect(within(dock).queryByText(/~\/\.claude\.json/)).not.toBeInTheDocument();
  });

  it("B08/N12/B19/B20/B21 回归：拦截内嵌凭据参数、新旧草稿不误清空、升级基准项目锁定、冲突走真实内核命令", async () => {
    // 1) B08 + N12 校验器
    expect(looksLikePlaintextSecret("npx mcp --token=abc123456789")).toBe(true);
    expect(looksLikePlaintextSecret("Bearer supersecret999")).toBe(true);
    expect(normalizeSecretRefName("secret:my-token")).toBe("my-token");
    expect(isValidSecretRefName("secret:my-token")).toBe(true);
    expect(isValidSecretRefName("sk-live-secret1234567890")).toBe(false);

    // 2) B19 clearAppliedEdits 只清除已应用的编辑项，保留期间新增的草稿
    useDrafts.getState().toggleDisable("/p1", {
      itemId: "a",
      itemName: "a",
      kind: "skill",
      names: ["a"],
      nextEnabled: false,
      originalEnabled: true,
      residentTokens: 500,
    });
    useDrafts.getState().toggleDisable("/p1", {
      itemId: "b",
      itemName: "b",
      kind: "skill",
      names: ["b"],
      nextEnabled: false,
      originalEnabled: true,
      residentTokens: 500,
    });
    useDrafts.getState().clearAppliedEdits("/p1", { disables: { a: false } });
    expect(useDrafts.getState().byProject["/p1"]?.disables.a).toBeUndefined();
    expect(useDrafts.getState().byProject["/p1"]?.disables.b?.nextEnabled).toBe(false);
    useDrafts.getState().clearProject("/p1");

    // 3) B20 升级弹层：基准项目勾选锁定不可取消
    const planFindingSpy = vi.spyOn(kernel, "planFinding");
    const planAdoptRemoveSpy = vi
      .spyOn(kernel, "planAdoptAndRemoveGlobal")
      .mockImplementation((scope, refs) =>
        Promise.resolve(fixtureStore.planAdoptAndRemoveGlobal(scope, refs)),
      );

    renderProject();
    await screen.findByTestId("budget-strip");

    const tddRow = document.querySelector('[data-item-row="tdd"]') as HTMLElement;
    fireEvent.click(within(tddRow).getByRole("button", { name: "审阅更新" }));
    const dialog = await screen.findByRole("dialog");
    const baseCheckbox = within(dialog).getAllByRole("checkbox")[0] as HTMLInputElement;
    expect(baseCheckbox.checked).toBe(true);
    expect(baseCheckbox.disabled).toBe(true);
    fireEvent.click(within(dialog).getByRole("button", { name: "取消" }));

    // 4) B21 冲突弹层：绝不调用未实现的 planFinding("conflict:...")，走真实 planAdoptAndRemoveGlobal 预览
    const conflictCard = document.querySelector("[data-conflict-card]") as HTMLElement;
    fireEvent.click(within(conflictCard).getByRole("button", { name: "解决冲突" }));
    const conflictDialog = await screen.findByRole("dialog");
    await waitFor(() => {
      expect(within(conflictDialog).getByRole("button", { name: "确认解决" })).toBeEnabled();
    });
    expect(planAdoptRemoveSpy).toHaveBeenCalled();
    expect(planFindingSpy).not.toHaveBeenCalledWith(expect.stringContaining("conflict:"));
    fireEvent.click(within(conflictDialog).getByRole("button", { name: "取消" }));

    // 5) B08 自定义 MCP 命令行内嵌 --token=... 参数拦截
    fireEvent.click(screen.getByRole("button", { name: "添加" }));
    const customMcpTab = await screen.findByRole("tab", { name: "自定义 MCP" });
    fireEvent.mouseDown(customMcpTab, { button: 0 });
    fireEvent.click(customMcpTab);
    const cmdInput = await screen.findByLabelText("启动命令");
    fireEvent.change(cmdInput, {
      target: { value: "npx -y @linear/mcp-server --token=abc123456" },
    });
    expect(await screen.findByTestId("mcp-plaintext-error")).toBeInTheDocument();
    expect(screen.getByTestId("add-asset-submit")).toBeDisabled();
  });
});
