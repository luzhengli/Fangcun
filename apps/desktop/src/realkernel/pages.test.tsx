/**
 * 各页面吃真实内核的返回（V1-23）。`it.fails` 是现在的界面缺陷：
 * 修好之后它会「意外通过」，那时改回 `it`。
 */
import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { ToolId } from "@/ipc/types";
import { fmtK } from "@/lib/format";
import { projectPath } from "@/shell/nav";
import { useModals } from "@/state/modals";
import { useUi } from "@/state/ui";
import { kernelFrom, renderApp, resetStores, type Scenario } from "./kit";

const bridge = vi.hoisted(() => ({
  invoke: async (_command: string, _args?: unknown): Promise<unknown> => undefined,
}));
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (command: string, args?: unknown) => bridge.invoke(command, args),
}));
vi.mock("@tauri-apps/api/event", () => ({ listen: async () => () => {} }));

const FULL_TOOLS: ToolId[] = ["claude-code", "codex", "antigravity"];
const DEMO = "/Users/demo/code/demo";
const CLIENT = "/Users/demo/code/client";

let kernel: ReturnType<typeof kernelFrom>;

function open(scenario: Scenario, path: string, tool: ToolId = "claude-code") {
  kernel = kernelFrom(scenario);
  bridge.invoke = kernel.invoke;
  useUi.setState({ tool, globalTool: tool });
  return renderApp(path);
}

beforeEach(() => {
  resetStores();
  Object.assign(window, { __TAURI_INTERNALS__: {} });
});

afterEach(() => {
  delete (window as unknown as { __TAURI_INTERNALS__?: unknown }).__TAURI_INTERNALS__;
});

const sidebar = () => screen.getByRole("complementary", { name: "主导航" });
const pendingFindings = () =>
  kernel.result("checkup").findings.filter((f) => f.status === "pending");

function element(selector: string): HTMLElement {
  const found = document.querySelector<HTMLElement>(selector);
  if (!found) throw new Error(`页面上没有 ${selector}`);
  return found;
}

/** 项目页上一行的名字；冲突卡片没有名字属性，按内核给的编号认。 */
async function contextLoaded() {
  await waitFor(() => expect(document.querySelector(".fc-ctx-container")).not.toBeNull());
}

describe("侧栏", () => {
  it("数字和内核一致", async () => {
    open("daily", "/inbox");
    const projects = kernel.result("projects");
    const badge = await within(sidebar()).findByText(String(pendingFindings().length), {
      selector: '[data-testid="sidebar-inbox-badge"]',
    });
    expect(badge).toBeInTheDocument();

    for (const project of projects.filter((p) => p.registered)) {
      const entry = await waitFor(() => element(`[data-project-nav="${project.name}"]`));
      const count = entry.querySelector(`[data-project-pending="${project.name}"]`);
      expect(count?.textContent ?? "0").toBe(String(project.pending));
    }
    for (const project of projects.filter((p) => !p.registered)) {
      expect(element(`[data-discovered-row="${project.name}"]`)).toBeInTheDocument();
    }
    const rows = kernel.result("global_overview", { tool: "claude-code" }).rows.length;
    await waitFor(() =>
      expect(within(sidebar()).getByTestId("sidebar-shared-badge")).toHaveTextContent(String(rows)),
    );
  });
});

describe("收件箱", () => {
  it("每一条待处理都在，各有一个入口", async () => {
    open("daily", "/inbox");
    await screen.findByTestId("inbox-conclusion");
    const pending = pendingFindings();
    expect(document.querySelectorAll("[data-finding]")).toHaveLength(pending.length);

    for (const finding of pending) {
      const row = element(`[data-finding="${finding.id}"]`);
      const actions = () =>
        within(row)
          .queryAllByRole("button")
          .filter((b) => !/^(展开|收起)详情/.test(b.getAttribute("aria-label") ?? ""));
      if (actions().length === 0) {
        fireEvent.click(within(row).getByRole("button", { name: /^展开详情/ }));
      }
      expect(actions().length, finding.id).toBeGreaterThan(0);
    }
  });

  it("超长规则点过去，看得到被截断的那一项", async () => {
    const { router } = open("daily", "/inbox");
    await screen.findByTestId("inbox-conclusion");
    const finding = pendingFindings().find((f) => f.id.endsWith("big.md"));
    const row = element(`[data-finding="${finding?.id}"]`);
    fireEvent.click(within(row).getByRole("button", { name: "查看指令文件" }));
    expect(router.state.location.pathname).toBe(projectPath(DEMO));
    expect(useUi.getState().tool).toBe("antigravity");
    await contextLoaded();
    expect(element('[data-item-row=".agents/rules/big.md"]')).toHaveTextContent("截断");
  });

  // 缺陷 1：两个工具都截断时发现不带 tool，停在当前工具（Claude Code）上，页面里看不到截断。
  it.fails("超长指令文件点过去，看得到被截断", async () => {
    open("daily", "/inbox");
    await screen.findByTestId("inbox-conclusion");
    const finding = pendingFindings().find((f) => f.category === "truncated" && !f.tool);
    const row = element(`[data-finding="${finding?.id}"]`);
    fireEvent.click(within(row).getByRole("button", { name: "查看指令文件" }));
    await contextLoaded();
    expect(element('[data-item-row="AGENTS.md"]')).toHaveTextContent("截断");
  });

  // 缺陷 2：项目页不显示读不出来的文件，点过去什么也看不到。
  it.fails("读不出来的文件点过去，看得到是哪个文件", async () => {
    open("daily", "/inbox");
    await screen.findByTestId("inbox-conclusion");
    const row = element('[data-finding="unreadable:files"]');
    fireEvent.click(within(row).getByRole("button", { name: "查看文件位置" }));
    await contextLoaded();
    expect(element("main")).toHaveTextContent(".mcp.json");
  });

  it("启动参数里的明文凭据点过去，认得出是哪一项", async () => {
    open("daily", "/inbox");
    await screen.findByTestId("inbox-conclusion");
    const row = element('[data-finding="secret-inline:mcp"]');
    fireEvent.click(within(row).getByRole("button", { name: "查看配置所在项目 →" }));
    await contextLoaded();
    expect(element('[data-item-row="notify"]')).toHaveTextContent("明文");
  });

  it("明文密钥打开迁移弹窗，弹窗读得到内核的清单", async () => {
    open("daily", "/inbox");
    await screen.findByTestId("inbox-conclusion");
    const row = element('[data-finding="secret:mcp"]');
    fireEvent.click(within(row).getByRole("button", { name: "迁入钥匙串" }));
    const dialog = await screen.findByRole("dialog");
    const items = kernel.result("secret_finding_status", { findingId: "secret:mcp" });
    expect(items.length).toBeGreaterThan(0);
    for (const item of items) {
      await waitFor(() => expect(dialog).toHaveTextContent(item.server));
    }
  });

  it("本地已改打开对应项目的弹窗", async () => {
    open("daily", "/inbox");
    await screen.findByTestId("inbox-conclusion");
    const finding = pendingFindings().find((f) => f.category === "drift" && f.asset === "helper");
    const row = element(`[data-finding="${finding?.id}"]`);
    fireEvent.click(within(row).getByRole("button", { name: "处理本地改动" }));
    await waitFor(() =>
      expect(useModals.getState().modal).toMatchObject({
        kind: "drift",
        projectRoot: DEMO,
        asset: "helper",
      }),
    );
  });

  it("可更新先选项目，再开那个项目的升级弹窗", async () => {
    open("daily", "/inbox");
    await screen.findByTestId("inbox-conclusion");
    const finding = pendingFindings().find((f) => f.category === "update");
    const row = element(`[data-finding="${finding?.id}"]`);
    fireEvent.click(within(row).getByRole("button", { name: "审阅更新" }));
    fireEvent.click(await within(row).findByRole("button", { name: "vendor-app" }));
    await waitFor(() =>
      expect(useModals.getState().modal).toMatchObject({
        kind: "upgrade",
        projectRoot: "/Users/demo/code/vendor-app",
        asset: "harness",
      }),
    );
  });

  it("同名冲突打开冲突弹窗", async () => {
    open("daily", "/inbox");
    await screen.findByTestId("inbox-conclusion");
    const finding = pendingFindings().find((f) => f.category === "conflict");
    const row = element(`[data-finding="${finding?.id}"]`);
    fireEvent.click(within(row).getByRole("button", { name: "解决冲突" }));
    await waitFor(() =>
      expect(useModals.getState().modal).toMatchObject({
        kind: "conflict",
        projectRoot: DEMO,
        asset: "tdd",
      }),
    );
  });

  it("空机器没有待处理项", async () => {
    open("empty", "/inbox");
    expect(await screen.findByText("没有待处理项")).toBeInTheDocument();
    expect(kernel.misses).toEqual([]);
  });
});

describe("项目页", () => {
  for (const project of [DEMO, CLIENT, "/Users/demo/code/vendor-app"]) {
    for (const tool of FULL_TOOLS) {
      it(`${project.split("/").pop()} · ${tool}：内核给的每一项都在`, async () => {
        open("daily", projectPath(project), tool);
        const context = kernel.result("effective_context", { projectRoot: project, tool });
        await contextLoaded();
        const { instructions, skills, mcp } = context.budget;
        expect(screen.getByTestId("live-budget-num")).toHaveTextContent(
          fmtK(instructions + skills + mcp),
        );
        const groups = [
          ["instruction", tool === "antigravity" ? "指令与规则" : "指令文件"],
          ["skill", "Skills"],
          ["mcp", "MCP 服务"],
        ] as const;
        for (const [kind, title] of groups) {
          // 同名的全局与项目两份合成一行。
          const names = new Set(context.items.filter((i) => i.kind === kind).map((i) => i.name));
          if (names.size === 0) continue;
          expect(await screen.findByText(`${title} (${names.size})`)).toBeInTheDocument();
          for (const name of names) {
            expect(screen.getAllByText(name, { exact: true }).length).toBeGreaterThan(0);
          }
        }
        expect(kernel.misses).toEqual([]);
      });
    }
  }

  it("每一行和只读观察项都能打开详情", async () => {
    open("daily", projectPath(DEMO));
    await contextLoaded();
    const rows = document.querySelectorAll<HTMLElement>("[data-item-row], [data-observed-row]");
    expect(rows.length).toBeGreaterThan(0);
    for (const row of rows) {
      const name = row.dataset.itemRow ?? row.dataset.observedRow ?? "";
      fireEvent.click(row.dataset.itemRow ? (within(row).getAllByText(name)[0] as Element) : row);
      const drawer = await screen.findByRole("dialog");
      await waitFor(() => expect(drawer).toHaveTextContent(name));
      act(() => useModals.getState().closeDrawer());
      await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    }
    expect(kernel.misses).toEqual([]);
  });

  // 缺陷 3：被 git 忽略的配置里的密钥内核不迁（secretBlocked = git-ignored），仍给迁移按钮。
  it.fails("迁不了的密钥不给迁移按钮", async () => {
    open("daily", projectPath(CLIENT), "antigravity");
    await contextLoaded();
    const row = element('[data-item-row="slack"]');
    expect(within(row).queryByRole("button", { name: "迁入钥匙串" })).toBeNull();
  });

  // 缺陷 4：全局层的明文密钥算进「待处理」，这一行没有任何处理入口，收件箱里也没有这一条。
  it.fails("「待处理」里的每一项都有处理入口", async () => {
    open("daily", projectPath(CLIENT));
    await contextLoaded();
    fireEvent.click(screen.getByTestId("project-filter-issues"));
    const rows = [...document.querySelectorAll<HTMLElement>("[data-item-row]")];
    expect(rows.length).toBeGreaterThan(0);
    for (const row of rows) {
      const actions = within(row)
        .queryAllByRole("button")
        .filter((b) => b.getAttribute("aria-label") !== "查看详情" && b.tabIndex !== -1);
      expect(actions.length, row.dataset.itemRow).toBeGreaterThan(0);
    }
  });

  it("目录没了的项目写明原因", async () => {
    open("missing-project", projectPath("/Users/demo/code/gone"));
    expect(await screen.findByRole("button", { name: /移出管理列表/ })).toBeInTheDocument();
    expect(kernel.misses).toEqual([]);
  });
});

describe("全局与技能库", () => {
  for (const tool of FULL_TOOLS) {
    it(`${tool}：全局页和技能库的条数与内核一致`, async () => {
      open("daily", "/shared", tool);
      const global = kernel.result("global_overview", { tool }).rows;
      expect(await screen.findByText(`共 ${global.length} 项全局资产`)).toBeInTheDocument();
      expect(document.querySelectorAll("[data-global-row]")).toHaveLength(global.length);

      fireEvent.mouseDown(screen.getByRole("tab", { name: /技能库/ }), { button: 0 });
      const library = kernel.result("library_overview").rows;
      expect(await screen.findByText(`共 ${library.length} 项本机技能库资产`)).toBeInTheDocument();
      expect(document.querySelectorAll("[data-library-asset]")).toHaveLength(library.length);
      expect(kernel.misses).toEqual([]);
    });
  }

  it("空机器两个页签都写明没有", async () => {
    open("empty", "/shared");
    expect(await screen.findByText("Claude Code 的全局层没有资产")).toBeInTheDocument();
    fireEvent.mouseDown(screen.getByRole("tab", { name: /技能库/ }), { button: 0 });
    expect(await screen.findByText("本机技能库里没有资产")).toBeInTheDocument();
  });
});

describe("时光机", () => {
  for (const scenario of ["empty", "daily", "missing-project"] as const) {
    it(`${scenario}：每条记录都能展开`, async () => {
      open(scenario, "/timemachine");
      const records = kernel.result("activity", { filter: { kind: null, project: null } });
      await waitFor(() =>
        expect(document.querySelectorAll("[data-record-card]")).toHaveLength(records.length),
      );
      for (const button of screen.getAllByRole("button", { name: /^展开「/ })) {
        fireEvent.click(button);
      }
      expect(screen.getAllByRole("button", { name: /^收起「/ })).toHaveLength(records.length);
      expect(kernel.misses).toEqual([]);
    });
  }
});

describe("欢迎页", () => {
  it("空机器：写出内核检测到的工具", async () => {
    open("empty", "/projects");
    const detected = kernel
      .result("tools")
      .filter((t) => t.detected)
      .map((t) => t.name);
    expect(await screen.findByText(`本机检测到：${detected.join(" · ")}`)).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "接入第一个项目" })).toBeEnabled();
    expect(within(sidebar()).getByText("还没有接入的项目")).toBeInTheDocument();
    expect(kernel.misses).toEqual([]);
  });
});

describe("设置文件坏了（只读）", () => {
  it("写明原因，写入按钮不可点", async () => {
    open("broken-settings", projectPath(DEMO));
    const issue = kernel.result("settings_issue") ?? "?";
    expect(await screen.findByText(issue)).toBeInTheDocument();
    await contextLoaded();
    expect(screen.getByRole("button", { name: "添加" })).toBeDisabled();
    expect(screen.getByRole("button", { name: /接入本地项目/ })).toBeDisabled();
  });

  // 缺陷 5：内核这时 `settings` 查询报错，全局与技能库页一直说「正在读取设置」。
  it.fails("全局与技能库页的按钮不说「正在读取设置」", async () => {
    open("broken-settings", "/shared");
    await screen.findByText(/共 \d+ 项全局资产/);
    await waitFor(() =>
      expect(screen.getByRole("button", { name: "安装" })).not.toHaveAttribute(
        "title",
        "正在读取设置",
      ),
    );
  });
});
