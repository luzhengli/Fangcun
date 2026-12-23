import { fireEvent, render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import type { Change } from "@/ipc/types";
import { ChangeSummary, mergeChanges } from "./ChangeSummary";

const changes: Change[] = [
  { op: "modify", path: "fangcun.toml", detail: "更新项目清单" },
  { op: "modify", path: "fangcun.toml", detail: "改预算" },
  { op: "add", path: ".agents/skills.json", detail: "新增文件" },
  { op: "modify", path: ".agents/skills.json", detail: "加入 exclude" },
  { op: "remove", path: "old.md", detail: "删除文件" },
];

describe("ChangeSummary（7.8）", () => {
  it("按路径去重，汇总行与逐条清单一致", () => {
    render(<ChangeSummary changes={changes} />);
    expect(screen.getByText("新增 1 · 修改 1 · 删除 1")).toBeInTheDocument();
    expect(screen.getAllByRole("listitem")).toHaveLength(3);
    expect(screen.getByText("更新项目清单；改预算")).toBeInTheDocument();
  });

  it("同一路径先删后建算修改", () => {
    const merged = mergeChanges([
      { op: "remove", path: "a", detail: "" },
      { op: "add", path: "a", detail: "换成目录" },
    ]);
    expect(merged).toEqual([{ path: "a", op: "modify", detail: "换成目录" }]);
  });

  it("showList=false 只给汇总行", () => {
    render(<ChangeSummary changes={changes} showList={false} />);
    expect(screen.getByText("新增 1 · 修改 1 · 删除 1")).toBeInTheDocument();
    expect(screen.queryByRole("listitem")).not.toBeInTheDocument();
  });

  it("读取中不显示旧清单", () => {
    render(<ChangeSummary changes={changes} loading />);
    expect(screen.getByText("正在计算会改哪些文件")).toBeInTheDocument();
    expect(screen.queryByText("fangcun.toml")).not.toBeInTheDocument();
  });

  it("失败写原因和「重试」", () => {
    const onRetry = vi.fn();
    render(<ChangeSummary changes={undefined} error={new Error("清单坏了")} onRetry={onRetry} />);
    expect(screen.getByRole("alert")).toHaveTextContent("计算会改哪些文件失败：清单坏了");
    fireEvent.click(screen.getByRole("button", { name: "重试" }));
    expect(onRetry).toHaveBeenCalled();
  });
});
