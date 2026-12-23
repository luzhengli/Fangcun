import { render, screen } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { ChoiceCard } from "./Card";

describe("ChoiceCard 禁用态（V-16）", () => {
  it("不整卡淡化，只淡化名称，说明保持不透明", () => {
    render(
      <ChoiceCard disabled>
        <div className="font-semibold text-tx-1">名称</div>
        <div className="text-tx-2">请先绑定来源</div>
      </ChoiceCard>,
    );
    const card = screen.getByText("请先绑定来源").closest("label") as HTMLElement;
    expect(card.className).not.toContain("opacity-");
    expect(card.className).toContain("[&_.font-semibold]:text-tx-3");
  });
});
