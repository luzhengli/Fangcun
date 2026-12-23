import { fireEvent, render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { useListKeys } from "./useListKeys";

function List({ onOpen, onButton }: { onOpen: (id: string) => void; onButton: () => void }) {
  const list = useListKeys();
  return (
    <div {...list.listProps}>
      {["a", "b"].map((id) => (
        <div key={id} data-testid={id} {...list.rowProps(() => onOpen(id))}>
          <span>名称{id}</span>
          <button type="button" onClick={onButton}>
            按钮{id}
          </button>
        </div>
      ))}
    </div>
  );
}

describe("useListKeys（7.9）", () => {
  it("整行可点；行内按钮不触发整行", () => {
    const onOpen = vi.fn();
    const onButton = vi.fn();
    render(<List onOpen={onOpen} onButton={onButton} />);
    fireEvent.click(screen.getByText("名称a"));
    expect(onOpen).toHaveBeenCalledWith("a");
    onOpen.mockClear();
    fireEvent.click(screen.getByRole("button", { name: "按钮a" }));
    fireEvent.keyDown(screen.getByRole("button", { name: "按钮a" }), { key: "Enter" });
    expect(onButton).toHaveBeenCalled();
    expect(onOpen).not.toHaveBeenCalled();
  });

  it("↑↓ 在行间移动焦点，↩ 打开，⌘↩ 留给提交", () => {
    const onOpen = vi.fn();
    render(<List onOpen={onOpen} onButton={() => {}} />);
    const a = screen.getByTestId("a");
    const b = screen.getByTestId("b");
    a.focus();
    fireEvent.keyDown(a, { key: "ArrowDown" });
    expect(document.activeElement).toBe(b);
    fireEvent.keyDown(b, { key: "ArrowDown" });
    expect(document.activeElement).toBe(b);
    fireEvent.keyDown(b, { key: "Enter", metaKey: true });
    expect(onOpen).not.toHaveBeenCalled();
    fireEvent.keyDown(b, { key: "Enter" });
    expect(onOpen).toHaveBeenCalledWith("b");
    fireEvent.keyDown(screen.getByRole("button", { name: "按钮b" }), { key: "ArrowUp" });
    expect(document.activeElement).toBe(a);
  });
});
