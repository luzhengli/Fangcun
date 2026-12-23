import { readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { describe, expect, it } from "vitest";

const css = readFileSync(join(dirname(fileURLToPath(import.meta.url)), "base.css"), "utf8");

describe("base.css 交互规则（7.9、V-01、V-14）", () => {
  it("列表网格按容器宽度收窄，不按窗口宽度", () => {
    expect(css).toMatch(/\.fc-ctx-container\s*\{\s*container:\s*fc-ctx\s*\/\s*inline-size/);
    expect(css).toContain("@container fc-ctx (max-width: 779px)");
    expect(css).not.toMatch(/@media \(max-width: 960px\) \{\s*\.fc-ctx-grid/);
  });

  it("光标一律箭头", () => {
    expect(css).not.toContain("cursor: pointer");
    expect(css).not.toContain("cursor: not-allowed");
    expect(css).toMatch(/\.cursor-pointer,\s*\.cursor-not-allowed\s*\{\s*cursor: default/);
  });

  it("焦点环不改元素圆角", () => {
    const rule = /:focus-visible\s*\{([^}]*)\}/.exec(css)?.[1] ?? "";
    expect(rule).toContain("outline");
    expect(rule).not.toContain("border-radius");
  });

  it("路径、命令、报错可选中", () => {
    const rule = /([^{}]*)\{\s*user-select: text/.exec(css)?.[1] ?? "";
    for (const sel of ["code", "pre", ".mono", ".font-mono", '[role="alert"]']) {
      expect(rule).toContain(sel);
    }
  });

  it("窄于 820px 时带页签的顶栏让出标题", () => {
    expect(css).toMatch(/@media \(max-width: 819px\)[\s\S]*:has\(\[role="tablist"\]\) h1/);
  });
});
