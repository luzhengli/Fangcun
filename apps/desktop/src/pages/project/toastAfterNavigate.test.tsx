import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { kernel } from "@/ipc/commands";
import { useModals } from "@/state/modals";
import {
  makeContext,
  makeItem,
  makePlan,
  makeProject,
  mockKernel,
  ROOT,
  renderProject,
  resetStores,
} from "./testKit";

/** 写完先换页再提示：换页会清成功提示，这几处的提示要留得住。 */
describe("换页后提示还在", () => {
  beforeEach(() => {
    resetStores();
    mockKernel({
      projects: [makeProject(), makeProject({ id: "/code/other", name: "other" })],
      context: makeContext([makeItem({ name: "tdd" })]),
    });
    vi.spyOn(kernel, "applyPlan").mockResolvedValue({ snapshots: [5], record: "rec-5" });
  });
  afterEach(() => vi.restoreAllMocks());

  async function confirm(button: RegExp) {
    const dialog = await screen.findByRole("dialog");
    const primary = within(dialog).getByRole("button", { name: button });
    await waitFor(() => expect(primary).toBeEnabled());
    fireEvent.click(primary);
    await act(async () => {
      await new Promise((r) => setTimeout(r, 30));
    });
  }

  it("接入项目", async () => {
    vi.spyOn(kernel, "suggestMode").mockResolvedValue({ mode: "vendor", committers: 3 });
    vi.spyOn(kernel, "planInit").mockResolvedValue(makePlan());
    const { router } = renderProject();
    await screen.findByTestId("budget-strip");
    act(() =>
      useModals.getState().openModal({
        kind: "onboard",
        projectRoot: "/code/other",
        projectName: "other",
        projectPath: "~/code/other",
      }),
    );
    await confirm(/确认接入 other/);
    expect(router.state.location.pathname).toBe("/projects/%2Fcode%2Fother");
    expect(screen.getByText("✓ 已接入 other · 快照 #5")).toBeInTheDocument();
  });

  it("移出管理列表", async () => {
    vi.spyOn(kernel, "planUnregisterProject").mockResolvedValue(makePlan());
    const { router } = renderProject();
    await screen.findByTestId("budget-strip");
    act(() =>
      useModals.getState().openModal({
        kind: "unregister",
        projectRoot: ROOT,
        projectName: "demo",
        projectPath: "~/code/demo",
      }),
    );
    await confirm(/移出管理列表/);
    expect(router.state.location.pathname).toBe("/projects/%2Fcode%2Fother");
    expect(screen.getByText("✓ 已将 demo 移出管理列表 · 快照 #5")).toBeInTheDocument();
  });
});
