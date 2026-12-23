import { act, fireEvent, screen, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { kernel } from "@/ipc/commands";
import type { EffectiveItem } from "@/ipc/types";
import { useModals } from "@/state/modals";
import {
  makeContext,
  makeItem,
  mockKernel,
  ROOT,
  renderProject,
  resetStores,
  row,
} from "./testKit";

/** 参数或地址里写死的凭据：内核放在 `manualSecretFields`，不计入 `hasPlaintextSecret`。 */
const manual = (patch: Partial<EffectiveItem> = {}) =>
  makeItem({
    name: "search",
    kind: "mcp",
    location: "~/code/demo/.mcp.json · mcpServers.search",
    label: "近 30 天调用 3 次",
    manualSecretFields: ["args[1]", "url"],
    ...patch,
  });

async function openProject(items: EffectiveItem[]) {
  mockKernel({ context: makeContext([...items, makeItem({ name: "tdd" })]) });
  renderProject();
  await screen.findByTestId("budget-strip");
}

async function openDrawer(itemId: string) {
  act(() =>
    useModals
      .getState()
      .openDrawer({ kind: "item", projectRoot: ROOT, itemId, tool: "claude-code" }),
  );
  return screen.findByRole("dialog");
}

describe("只能手动改的明文凭据", () => {
  beforeEach(() => {
    resetStores();
    vi.spyOn(kernel, "manifestView").mockResolvedValue(null);
  });
  afterEach(() => vi.restoreAllMocks());

  it("这一行标红，并进「待处理」筛选", async () => {
    await openProject([manual()]);
    expect(row("search").querySelector(".text-danger")).not.toBeNull();
    fireEvent.click(screen.getByTestId("project-filter-issues"));
    expect(document.querySelector('[data-item-row="search"]')).not.toBeNull();
    expect(document.querySelector('[data-item-row="tdd"]')).toBeNull();
  });

  it("详情写明字段和手动改法，不给迁移入口", async () => {
    const item = manual();
    await openProject([item]);
    const drawer = await openDrawer(item.id);
    expect(drawer).toHaveTextContent(
      "args[1]、url 里直接写了凭据（~/code/demo/.mcp.json · mcpServers.search）",
    );
    expect(drawer).toHaveTextContent("打开这个文件，手动改成环境变量引用");
    expect(within(drawer).queryByRole("button", { name: "迁入钥匙串" })).toBeNull();
  });

  it("全局和项目合成一行时，全局那一份的也算上", async () => {
    const mine = manual({ manualSecretFields: undefined });
    const theirs = manual({
      scope: "global",
      location: "~/.claude.json · mcpServers.search",
      manualSecretFields: ["url"],
    });
    await openProject([mine, theirs]);
    const card = document.querySelector('[data-item-row="search"], [data-conflict-card]');
    expect(card).toHaveTextContent("参数或地址里有明文凭据");
    fireEvent.click(screen.getByTestId("project-filter-issues"));
    expect(screen.queryByText("没有待处理的项")).toBeNull();

    const drawer = await openDrawer(mine.id);
    expect(drawer).toHaveTextContent(
      "全局层的配置里 url 里直接写了凭据（~/.claude.json · mcpServers.search）",
    );
    expect(within(drawer).queryByRole("button", { name: "迁入钥匙串" })).toBeNull();
  });
});
