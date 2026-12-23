import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { fireEvent, render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { ModalDialog } from "@/components/ui/Dialog";
import { SearchInput } from "@/components/ui/SearchInput";
import { kernel } from "@/ipc/commands";
import { PageHeader } from "./PageHeader";

function view(dialog: boolean) {
  return (
    <QueryClientProvider client={new QueryClient()}>
      <PageHeader
        searchSlot={<SearchInput value="abc" onChange={() => {}} placeholder="搜索技能" />}
      >
        <h1>页面</h1>
      </PageHeader>
      <ModalDialog open={dialog} onOpenChange={() => {}} title="弹窗">
        正文
      </ModalDialog>
    </QueryClientProvider>
  );
}

describe("顶栏 ⌘F（7.9）", () => {
  it("聚焦当前页搜索框并选中；弹窗打开时不抢焦点", () => {
    vi.spyOn(kernel, "settings").mockReturnValue(new Promise(() => {}));
    const { rerender } = render(view(false));
    const input = screen.getByRole("textbox", { name: "搜索技能" }) as HTMLInputElement;
    expect(fireEvent.keyDown(window, { key: "f", metaKey: true })).toBe(false);
    expect(document.activeElement).toBe(input);
    expect(input.selectionEnd).toBe(3);
    input.blur();
    rerender(view(true));
    fireEvent.keyDown(window, { key: "f", metaKey: true });
    expect(document.activeElement).not.toBe(input);
  });
});
