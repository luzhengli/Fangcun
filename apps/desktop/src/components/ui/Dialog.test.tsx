import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { useState } from "react";
import { describe, expect, it, vi } from "vitest";
import { ModalDialog, type ModalDialogProps } from "./Dialog";

function Harness(props: Partial<ModalDialogProps>) {
  const [open, setOpen] = useState(false);
  return (
    <>
      <button type="button" onClick={() => setOpen(true)}>
        打开
      </button>
      <ModalDialog open={open} onOpenChange={setOpen} title="确认写入" {...props}>
        <p>正文</p>
      </ModalDialog>
    </>
  );
}

const cmdEnter = () =>
  fireEvent.keyDown(document.activeElement ?? document.body, { key: "Enter", metaKey: true });

function open(props: Partial<ModalDialogProps>) {
  const utils = render(<Harness {...props} />);
  const opener = screen.getByRole("button", { name: "打开" });
  opener.focus();
  fireEvent.click(opener);
  return { ...utils, opener };
}

function Two({ second, lower, upper }: { second: boolean; lower: () => void; upper: () => void }) {
  return (
    <>
      <ModalDialog
        open
        onOpenChange={() => {}}
        title="下层"
        primaryAction={{ label: "下层写入", onAction: lower }}
      >
        下
      </ModalDialog>
      {second ? (
        <ModalDialog
          open
          onOpenChange={() => {}}
          title="上层"
          primaryAction={{ label: "上层写入", onAction: upper }}
        >
          上
        </ModalDialog>
      ) : null}
    </>
  );
}

describe("ModalDialog（7.8、7.9）", () => {
  it("初始焦点落在弹窗容器，关闭后回到打开它的元素", async () => {
    const { opener } = open({});
    const dialog = await screen.findByRole("dialog");
    await waitFor(() => expect(document.activeElement).toBe(dialog));
    fireEvent.click(within(dialog).getByRole("button", { name: "关闭弹窗" }));
    await waitFor(() => expect(document.activeElement).toBe(opener));
  });

  it("primaryAction：点击和 ⌘↩ 触发同一个函数，裸 ↩ 不触发", async () => {
    const onAction = vi.fn();
    open({ primaryAction: { label: "写入", onAction } });
    const dialog = await screen.findByRole("dialog");
    fireEvent.click(within(dialog).getByRole("button", { name: "写入" }));
    cmdEnter();
    fireEvent.keyDown(document.activeElement ?? document.body, { key: "Enter" });
    expect(onAction).toHaveBeenCalledTimes(2);
  });

  it("禁用时写原因，⌘↩ 不触发", async () => {
    const onAction = vi.fn();
    open({
      primaryAction: { label: "写入", onAction, disabled: true, disabledReason: "先选一个项目" },
    });
    const dialog = await screen.findByRole("dialog");
    const btn = within(dialog).getByRole("button", { name: "写入" });
    expect(btn).toBeDisabled();
    expect(btn).toHaveAccessibleDescription("先选一个项目");
    cmdEnter();
    expect(onAction).not.toHaveBeenCalled();
  });

  it("处理中换成 busyLabel，⌘↩ 不触发", async () => {
    const onAction = vi.fn();
    open({ primaryAction: { label: "写入", busyLabel: "写入中…", busy: true, onAction } });
    const dialog = await screen.findByRole("dialog");
    expect(within(dialog).getByRole("button", { name: "写入中…" })).toBeDisabled();
    cmdEnter();
    expect(onAction).not.toHaveBeenCalled();
  });

  it("失败显示在弹窗底部，带「重试」，弹窗不关", async () => {
    const onRetry = vi.fn();
    open({ error: { message: "写入失败：磁盘没有变化", onRetry } });
    const dialog = await screen.findByRole("dialog");
    expect(within(dialog).getByRole("alert")).toHaveTextContent("写入失败：磁盘没有变化");
    fireEvent.click(within(dialog).getByRole("button", { name: "重试" }));
    expect(onRetry).toHaveBeenCalled();
    expect(screen.getByRole("dialog")).toBeInTheDocument();
  });

  it("旧的 footerRight 照常渲染，没有 primaryAction 时 ⌘↩ 不拦截", async () => {
    open({ footerRight: <button type="button">旧按钮</button> });
    const dialog = await screen.findByRole("dialog");
    expect(within(dialog).getByRole("button", { name: "旧按钮" })).toBeInTheDocument();
    expect(cmdEnter()).toBe(true);
  });

  it("叠开两个弹窗时只有最上面那个响应 ⌘↩", () => {
    const lower = vi.fn();
    const upper = vi.fn();
    const actions = { lower, upper };
    const { rerender } = render(<Two {...actions} second={false} />);
    rerender(<Two {...actions} second />);
    cmdEnter();
    expect(upper).toHaveBeenCalledTimes(1);
    expect(lower).not.toHaveBeenCalled();
    rerender(<Two {...actions} second={false} />);
    cmdEnter();
    expect(lower).toHaveBeenCalledTimes(1);
  });
});
