import { fireEvent, render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { Button } from "./Button";

describe("Button（7.1）", () => {
  it("busy：禁用、aria-busy、文字换成进行时", () => {
    const onClick = vi.fn();
    render(
      <Button busy busyLabel="写入中…" onClick={onClick}>
        写入
      </Button>,
    );
    const btn = screen.getByRole("button", { name: "写入中…" });
    expect(btn).toBeDisabled();
    expect(btn).toHaveAttribute("aria-busy", "true");
    fireEvent.click(btn);
    expect(onClick).not.toHaveBeenCalled();
  });

  it("不 busy 时没有 aria-busy，disabled 照常生效", () => {
    render(<Button disabled>写入</Button>);
    const btn = screen.getByRole("button", { name: "写入" });
    expect(btn).toBeDisabled();
    expect(btn).not.toHaveAttribute("aria-busy");
  });

  it("按下换底色，主按钮用 cta-2", () => {
    render(
      <>
        <Button>次</Button>
        <Button variant="primary">主</Button>
      </>,
    );
    expect(screen.getByRole("button", { name: "次" }).className).toContain("active:bg-fill-2");
    expect(screen.getByRole("button", { name: "主" }).className).toContain("active:bg-cta-2");
  });
});
