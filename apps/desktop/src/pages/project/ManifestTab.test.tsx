import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { kernel } from "@/ipc/commands";
import { useDrafts } from "@/state/drafts";
import { useModals } from "@/state/modals";
import { useToast } from "@/state/toast";
import {
  makeContext,
  makeItem,
  makeManifest,
  makePlan,
  makeProject,
  mockKernel,
  ROOT,
  renderProject,
  resetStores,
} from "./testKit";

async function openManifest() {
  mockKernel({ context: makeContext([makeItem({ name: "tdd" })]) });
  renderProject();
  await screen.findByTestId("budget-strip");
  fireEvent.click(screen.getByRole("button", { name: "清单文件" }));
}

describe("清单页签", () => {
  beforeEach(resetStores);
  afterEach(() => vi.restoreAllMocks());

  it("读取中写在读什么，不说没有清单", async () => {
    vi.spyOn(kernel, "manifestView").mockReturnValue(new Promise(() => {}));
    await openManifest();
    expect(await screen.findByText("正在读取项目清单…")).toBeInTheDocument();
    expect(screen.queryByText(/尚未生成/)).not.toBeInTheDocument();
  });

  it("读取失败写原因和重试，不说没有清单", async () => {
    vi.spyOn(kernel, "manifestView")
      .mockRejectedValueOnce(new Error("fangcun.lock 无法解析"))
      .mockResolvedValue(makeManifest({}));
    await openManifest();
    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent("读取项目清单失败：fangcun.lock 无法解析");
    expect(screen.queryByText(/尚未生成/)).not.toBeInTheDocument();
    fireEvent.click(within(alert).getByRole("button", { name: "重试" }));
    expect(await screen.findByText("[project]")).toBeInTheDocument();
  });

  it("内核说没有清单时给接入入口", async () => {
    vi.spyOn(kernel, "manifestView").mockResolvedValue(null);
    await openManifest();
    expect(await screen.findByText("当前项目尚未生成 fangcun.toml")).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "立即接入生成清单" }));
    expect(useModals.getState().modal).toMatchObject({ kind: "onboard", projectRoot: ROOT });
  });

  it("目标工具的计划算不出来时用不自动消失的错误提示", async () => {
    vi.spyOn(kernel, "manifestView").mockResolvedValue(makeManifest({}));
    vi.spyOn(kernel, "planSync").mockRejectedValue(new Error("找不到来源"));
    await openManifest();
    const targets = screen.getByText("目标工具").nextElementSibling as HTMLElement;
    fireEvent.click(within(targets).getByRole("button", { name: "调整" }));
    fireEvent.click(within(targets).getByRole("button", { name: "预览变更" }));
    await waitFor(() =>
      expect(useToast.getState().errors[0]?.message).toBe("计算目标工具的改动失败：找不到来源"),
    );
  });

  it("换项目后页签、搜索和目标工具的编辑都不带过去", async () => {
    const OTHER = "/Users/dev/code/other";
    mockKernel({
      projects: [makeProject(), makeProject({ id: OTHER, name: "other", path: "~/code/other" })],
      context: null,
    });
    vi.spyOn(kernel, "effectiveContext").mockImplementation(async (root) =>
      makeContext([makeItem({ name: root === ROOT ? "tdd" : "pdf" })], {
        targets: root === ROOT ? ["claude-code"] : ["codex"],
      }),
    );
    vi.spyOn(kernel, "manifestView").mockResolvedValue(makeManifest({}));
    const { router } = renderProject(`/projects/${encodeURIComponent(ROOT)}`);
    await screen.findByTestId("budget-strip");
    fireEvent.change(screen.getByPlaceholderText("筛选技能与 MCP…"), {
      target: { value: "zzz" },
    });
    fireEvent.click(screen.getByRole("button", { name: "清单文件" }));
    const targets = () => screen.getByText("目标工具").nextElementSibling as HTMLElement;
    fireEvent.click(within(targets()).getByRole("button", { name: "调整" }));

    await act(() => router.navigate(`/projects/${encodeURIComponent(OTHER)}`));
    await screen.findByTestId("budget-strip");
    expect(screen.getByPlaceholderText("筛选技能与 MCP…")).toHaveValue("");
    fireEvent.click(screen.getByRole("button", { name: "清单文件" }));
    expect(targets()).toHaveTextContent("Codex");
    expect(within(targets()).queryByRole("button", { name: "预览变更" })).toBeNull();
  });

  it("有待写入改动时指向上下文视图，这一页底部没有待写入条", async () => {
    vi.spyOn(kernel, "manifestView").mockResolvedValue(makeManifest({}));
    vi.spyOn(kernel, "planSync").mockResolvedValue(makePlan());
    useDrafts.getState().setBudget(ROOT, 12000, 20000);
    await openManifest();
    expect(await screen.findByText("[project]")).toBeInTheDocument();
    expect(screen.queryByTestId("apply-dock")).toBeNull();
    expect(document.body).toHaveTextContent("返回上下文视图写入后再提交清单");
    expect(document.body).not.toHaveTextContent("请在底部确认写入");
  });
});
