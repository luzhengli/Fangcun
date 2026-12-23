import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { MemoryRouter } from "react-router";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { kernel } from "@/ipc/commands";
import type { SettingsForm, ToolInfo } from "@/ipc/types";
import { useModals } from "@/state/modals";
import { useToast } from "@/state/toast";
import { WelcomePage } from "./WelcomePage";

const SETTINGS: SettingsForm = {
  readOnly: false,
  notifyDrift: false,
  snapshotDays: 30,
  snapshotKeep: 10,
};

const tool = (id: string, name: string, detected: boolean): ToolInfo => ({
  id,
  name,
  support: "full",
  detected,
});

beforeEach(() => {
  vi.restoreAllMocks();
  useModals.setState({ modal: null });
  useToast.setState({ toast: null, errors: [] });
  vi.spyOn(kernel, "settings").mockResolvedValue(SETTINGS);
  vi.spyOn(kernel, "tools").mockResolvedValue([
    tool("claude-code", "Claude Code", true),
    tool("codex", "Codex", false),
    { ...tool("cursor", "Cursor", true), support: "scan-only" },
  ]);
});

function renderWelcome() {
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  return render(
    <QueryClientProvider client={client}>
      <MemoryRouter>
        <WelcomePage />
      </MemoryRouter>
    </QueryClientProvider>,
  );
}

const onboard = () => screen.getByRole("button", { name: "接入第一个项目" });
const add = () => screen.getByRole("button", { name: "添加技能或 MCP" });

describe("欢迎页", () => {
  it("只写检测到的工具", async () => {
    renderWelcome();
    const line = await screen.findByText(/本机检测到/);
    expect(line).toHaveTextContent("本机检测到：Claude Code · Cursor（只读扫描）");
    expect(line).not.toHaveTextContent("Codex");
  });

  it("读取中和失败各有说法，不拿默认名单顶替", async () => {
    vi.spyOn(kernel, "tools")
      .mockRejectedValueOnce(new Error("适配器读不出来"))
      .mockResolvedValue([tool("codex", "Codex", true)]);
    renderWelcome();
    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent("检测本机工具失败：适配器读不出来");
    expect(screen.queryByText(/Claude Code/)).not.toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "重试" }));
    expect(await screen.findByText("本机检测到：Codex")).toBeInTheDocument();
  });

  it("读取中写在做什么", async () => {
    vi.spyOn(kernel, "tools").mockReturnValue(new Promise(() => {}));
    renderWelcome();
    expect(await screen.findByText("正在检测本机工具…")).toBeInTheDocument();
  });

  it("一个都没检测到时说没有", async () => {
    vi.spyOn(kernel, "tools").mockResolvedValue([tool("codex", "Codex", false)]);
    renderWelcome();
    expect(await screen.findByText("没有检测到支持的工具（支持 Codex）。")).toBeInTheDocument();
  });

  it("主按钮只有一个，页头不再重复", async () => {
    renderWelcome();
    await waitFor(() => expect(onboard()).toBeEnabled());
    expect(screen.getAllByRole("button", { name: /接入/ })).toHaveLength(1);
    expect(document.querySelector("[data-header-actions]")).toBeNull();
  });

  it("选了目录打开接入弹窗；取消什么也不做", async () => {
    const pick = vi.spyOn(kernel, "pickDirectory").mockResolvedValueOnce(null);
    renderWelcome();
    await waitFor(() => expect(onboard()).toBeEnabled());
    fireEvent.click(onboard());
    await waitFor(() => expect(pick).toHaveBeenCalledTimes(1));
    expect(pick).toHaveBeenCalledWith("选择要接入的项目目录");
    expect(useModals.getState().modal).toBeNull();
    pick.mockResolvedValue("/Users/dev/code/alpha");
    fireEvent.click(onboard());
    await waitFor(() =>
      expect(useModals.getState().modal).toMatchObject({
        kind: "onboard",
        projectRoot: "/Users/dev/code/alpha",
        projectName: "alpha",
      }),
    );
  });

  it("选目录失败写原因", async () => {
    vi.spyOn(kernel, "pickDirectory").mockRejectedValue(new Error("没有权限"));
    renderWelcome();
    await waitFor(() => expect(onboard()).toBeEnabled());
    fireEvent.click(onboard());
    await waitFor(() =>
      expect(useToast.getState().errors[0]?.message).toBe("选择目录失败：没有权限"),
    );
  });

  it("添加资产打开添加弹窗，说明里写清要先接入项目", async () => {
    renderWelcome();
    await waitFor(() => expect(add()).toBeEnabled());
    expect(screen.getByText(/还没有接入项目时要先在添加窗口里选目录接入/)).toBeInTheDocument();
    fireEvent.click(add());
    expect(useModals.getState().modal).toMatchObject({
      kind: "add-asset",
      defaultProjectRoot: null,
    });
  });

  it("只读时两个按钮禁用并写原因", async () => {
    vi.spyOn(kernel, "settings").mockResolvedValue({ ...SETTINGS, readOnly: true });
    renderWelcome();
    expect(await screen.findByText("只读模式，不写入任何文件")).toBeInTheDocument();
    expect(onboard()).toBeDisabled();
    expect(add()).toBeDisabled();
  });
});
