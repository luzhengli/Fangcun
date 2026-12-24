import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { kernel } from "@/ipc/commands";
import type { SettingsForm } from "@/ipc/types";
import { useModals } from "@/state/modals";
import { useToast } from "@/state/toast";
import { useUi } from "@/state/ui";
import { SettingsModal } from "./SettingsModal";

const SETTINGS: SettingsForm = {
  readOnly: false,
  snapshotDays: 30,
  snapshotKeep: 20,
  notifyDrift: false,
};

function setup() {
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  render(
    <QueryClientProvider client={client}>
      <SettingsModal />
    </QueryClientProvider>,
  );
  act(() => useUi.getState().setSettingsOpen(true));
  return { client };
}

const notify = () => screen.findByRole("switch", { name: "本地改动系统通知" });

beforeEach(() => {
  useUi.setState({ settingsOpen: false });
  useModals.setState({ drawer: null, modal: null });
  useToast.setState({ toast: null, errors: [] });
  vi.spyOn(kernel, "settings").mockResolvedValue(SETTINGS);
  vi.spyOn(kernel, "saveSettings").mockImplementation(async (form) => form);
});

afterEach(() => {
  vi.restoreAllMocks();
});

describe("设置浮层（6.1）", () => {
  it("通知开关默认关，打开后保存 notifyDrift", async () => {
    setup();
    const toggle = await notify();
    expect(toggle).not.toBeChecked();
    expect(screen.getByText("发现新的本地改动时发一条系统通知")).toBeInTheDocument();

    fireEvent.click(toggle);
    await waitFor(() => expect(toggle).toBeChecked());
    expect(vi.mocked(kernel.saveSettings).mock.calls[0]?.[0]).toEqual({
      ...SETTINGS,
      notifyDrift: true,
    });
  });

  it("分写入、快照、通知、隐私、卸载准备五组，只读开关写明拒绝什么", async () => {
    setup();
    await notify();
    for (const name of ["写入", "快照", "通知", "隐私", "卸载准备"]) {
      expect(screen.getByRole("heading", { name })).toBeInTheDocument();
    }
    expect(screen.getByText("拒绝一切写入，只体检和查看")).toBeInTheDocument();
    expect(screen.getByText("本地优先 · 零遥测")).toBeInTheDocument();
    expect(screen.getByText("不需要账号，不上报使用数据")).toBeInTheDocument();
  });

  it("卸载准备：点「换回…」关掉设置，打开确认弹窗", async () => {
    setup();
    await notify();
    expect(screen.getByText("把软链换回实体文件")).toBeInTheDocument();
    expect(screen.getByText("卸载前做，删掉资产库后工具照常读取")).toBeInTheDocument();
    const button = screen.getByRole("button", { name: "把软链换回实体文件…" });
    expect(button).toHaveTextContent("换回…");

    fireEvent.click(button);
    expect(useUi.getState().settingsOpen).toBe(false);
    expect(useModals.getState().modal).toEqual({ kind: "release-all" });
  });

  it("只读模式下「换回…」照样能点，原因由弹窗写", async () => {
    vi.spyOn(kernel, "settings").mockResolvedValue({ ...SETTINGS, readOnly: true });
    setup();
    await notify();
    expect(screen.getByRole("button", { name: "把软链换回实体文件…" })).toBeEnabled();
  });

  it("隐私说明列出什么时候联网、联到哪、发什么", async () => {
    setup();
    await notify();
    fireEvent.click(screen.getByRole("button", { name: "了解什么时候联网" }));
    const pop = await screen.findByTestId("privacy-network");
    expect(pop).toHaveTextContent("只在下面三种情况联网");
    expect(pop).toHaveTextContent("检查更新");
    expect(pop).toHaveTextContent("在线搜索");
    expect(pop).toHaveTextContent("skills.sh，发送搜索词");
    expect(pop).toHaveTextContent("拉取来源");
    expect(pop).toHaveTextContent("github.com，发送仓库名");
  });

  it("快捷键说明和实际绑定一致", async () => {
    setup();
    await notify();
    fireEvent.click(screen.getByRole("button", { name: "查看键盘快捷键" }));
    for (const key of ["⌘K", "⌘↩", "⌘F", "⌘1–3", "⌘\\", "↑↓", "Esc"]) {
      expect(await screen.findByText(key, { selector: "span" })).toBeInTheDocument();
    }
    expect(screen.getByText("打开或关闭命令面板")).toBeInTheDocument();
  });

  it("打开时焦点落在弹窗容器，不落在关闭按钮", async () => {
    setup();
    await notify();
    await waitFor(() => expect(document.activeElement).toBe(screen.getByRole("dialog")));
  });

  it("读取中不显示示例值", async () => {
    vi.spyOn(kernel, "settings").mockReturnValue(new Promise(() => {}));
    setup();
    expect(await screen.findByText("正在读取设置…")).toBeInTheDocument();
    expect(screen.queryByRole("switch")).not.toBeInTheDocument();
    expect(screen.queryByText(/30 天/)).not.toBeInTheDocument();
  });

  it("读取失败写原因、能重试，不给开关", async () => {
    const read = vi
      .spyOn(kernel, "settings")
      .mockRejectedValueOnce(new Error("解析 /x/settings.toml 失败：第 3 行解析失败"))
      .mockResolvedValue(SETTINGS);
    setup();
    expect(await screen.findByRole("alert")).toHaveTextContent(
      "读取设置失败：解析 /x/settings.toml 失败：第 3 行解析失败",
    );
    expect(screen.queryByRole("switch")).not.toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: "重试" }));
    await notify();
    expect(read).toHaveBeenCalledTimes(2);
  });

  it("保存失败在弹窗里写原因，重试发同一份；关掉后不再带着旧错误", async () => {
    const save = vi
      .spyOn(kernel, "saveSettings")
      .mockRejectedValueOnce(new Error("写 settings.toml 失败：磁盘已满"))
      .mockImplementation(async (form) => form);
    setup();
    fireEvent.click(await notify());
    expect(await screen.findByRole("alert")).toHaveTextContent(
      "保存设置失败：写 settings.toml 失败：磁盘已满",
    );
    expect(await notify()).not.toBeChecked();
    expect(screen.getByRole("dialog")).toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: "重试" }));
    await waitFor(() => expect(screen.queryByRole("alert")).not.toBeInTheDocument());
    expect(save.mock.calls[1]?.[0]).toEqual(save.mock.calls[0]?.[0]);

    save.mockRejectedValueOnce(new Error("磁盘已满"));
    fireEvent.click(await notify());
    await screen.findByRole("alert");
    act(() => useUi.getState().setSettingsOpen(false));
    act(() => useUi.getState().setSettingsOpen(true));
    await notify();
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
  });

  it("最下面一行写设置文件在哪，能在访达显示；打不开时写原因", async () => {
    const reveal = vi.spyOn(kernel, "revealSettings").mockRejectedValue(new Error("打不开访达"));
    setup();
    await notify();
    expect(screen.getByText("~/.fangcun/settings.toml")).toBeInTheDocument();
    expect(screen.getByText(/可手改/)).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "在访达显示" }));
    await waitFor(() =>
      expect(useToast.getState().errors[0]?.message).toBe("在访达显示设置文件失败：打不开访达"),
    );
    expect(reveal).toHaveBeenCalled();
  });
});
