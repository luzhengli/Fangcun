import { act, fireEvent, screen, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { kernel } from "@/ipc/commands";
import { useModals } from "@/state/modals";
import { useToast } from "@/state/toast";
import { useUi } from "@/state/ui";
import {
  makeContext,
  makeItem,
  makeManifest,
  mockKernel,
  ROOT,
  renderProject,
  resetStores,
} from "./testKit";

/** jsdom 没有剪贴板，`copyText` 返回 false。 */
async function expectCopyFailure(button: string, text: string) {
  fireEvent.click(screen.getByRole("button", { name: button }));
  await act(async () => {});
  expect(useToast.getState().toast).toBeNull();
  expect(useToast.getState().errors[0]?.message).toContain("复制失败，请手动复制：");
  expect(useToast.getState().errors[0]?.message).toContain(text);
}

describe("复制不了时不说已复制", () => {
  beforeEach(() => {
    resetStores();
    vi.spyOn(kernel, "manifestView").mockResolvedValue(makeManifest({}));
  });
  afterEach(() => vi.restoreAllMocks());

  it("清单页签的清单路径", async () => {
    mockKernel({ context: makeContext([makeItem({ name: "tdd" })]) });
    renderProject();
    await screen.findByTestId("budget-strip");
    fireEvent.click(screen.getByRole("button", { name: "清单文件" }));
    await screen.findByText("项目清单设置");
    await expectCopyFailure("复制清单路径", "~/code/demo/fangcun.toml");
  });

  it("Codex 信任配置片段", async () => {
    // 内核没有单独的字段，原因写在各项的说明里（adapters/codex.toml 的 `unmet`）。
    const note = "项目没有标为受信任，Codex 不读项目里的 .codex/config.toml";
    mockKernel({
      context: makeContext([makeItem({ name: "linear", kind: "mcp", reason: note })], {
        tool: "codex",
      }),
    });
    useUi.setState({ tool: "codex" });
    renderProject();
    await screen.findByText("Codex 尚未信任此项目");
    await expectCopyFailure("复制信任配置", 'trust_level = "trusted"');
  });

  it("详情抽屉的命令", async () => {
    mockKernel({ context: makeContext([makeItem({ name: "tdd" })]) });
    renderProject();
    await screen.findByTestId("budget-strip");
    act(() =>
      useModals.getState().openDrawer({
        kind: "item",
        projectRoot: ROOT,
        itemId: makeItem({ name: "tdd" }).id,
        tool: "claude-code",
      }),
    );
    const drawer = await screen.findByRole("dialog");
    fireEvent.click(within(drawer).getByRole("button", { name: "复制命令" }));
    await act(async () => {});
    expect(useToast.getState().toast).toBeNull();
    expect(useToast.getState().errors[0]?.message).toContain("复制失败，请手动复制：");
  });
});
