import { render, screen } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { AgentIcon } from "../Icons";
import { AgentDropdown } from "./DropdownMenu";

describe("目标工具标识（7.10）", () => {
  it("所有工具同一个通用图标，颜色用 tx 类 token", () => {
    const { container } = render(<AgentIcon />);
    const svg = container.querySelector("svg") as SVGElement;
    expect(svg).toHaveAttribute("data-icon", "agent");
    expect(svg.getAttribute("class")).toContain("text-tx-2");
    expect(svg.getAttribute("class")).not.toMatch(/tool-/);
  });

  it("图标旁总写工具名称", () => {
    const options = ["claude-code", "codex", "antigravity"].map((id) => ({
      id,
      name: id,
      desc: "",
    }));
    const icons = options.map((o) => {
      const { unmount } = render(
        <AgentDropdown value={o.id} options={options} onChange={() => {}} />,
      );
      const button = screen.getByRole("button", { name: o.name });
      const html = button.querySelector("svg")?.innerHTML;
      unmount();
      return html;
    });
    expect(new Set(icons).size).toBe(1);
  });
});
