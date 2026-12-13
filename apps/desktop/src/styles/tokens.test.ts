import { existsSync, readFileSync } from "node:fs";
import { dirname, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { describe, expect, it } from "vitest";

/** 把一段 CSS 声明读成 token → 取值（过滤注释与非自定义属性）。 */
function parseCustomProperties(block: string): Record<string, string> {
  const clean = block.replace(/\/\*[\s\S]*?\*\//g, "");
  const tokens: Record<string, string> = {};
  for (const declaration of clean.split(";")) {
    const colon = declaration.indexOf(":");
    if (colon === -1) continue;
    const key = declaration.slice(0, colon).trim();
    if (!key.startsWith("--")) continue;
    tokens[key] = declaration.slice(colon + 1).trim();
  }
  return tokens;
}

function read(relative: string): string {
  return readFileSync(fileURLToPath(new URL(relative, import.meta.url)), "utf8");
}

function capture(source: string, pattern: RegExp): string {
  const block = pattern.exec(source)?.[1];
  if (block === undefined) throw new Error(`没有找到 ${pattern}`);
  return block;
}

/** 获批的「墨格 2.0」基础与静态 token 清单。 */
const STATIC_LIGHT_ONLY_TOKENS = [
  "--font",
  "--mono",
  "--radius-sm",
  "--radius-md",
  "--radius-lg",
  "--ease-out-quart",
  "--ease-out-expo",
  "--ease-in-out",
  "--ease-exit",
  "--ease",
  "--dur-instant",
  "--dur-fast",
  "--dur-base",
  "--dur-slow",
  "--dur-press",
  "--dur-micro",
  "--dur-ui",
  "--dur-layout",
] as const;

/** 浅色与深色必须双份对称定义的「墨格 2.0（Ink & Mineral）」语义 token 清单。 */
const THEMED_TOKENS = [
  "--win",
  "--side",
  "--insp",
  "--raised",
  "--sunken",
  "--fill-1",
  "--fill-2",
  "--fill-3",
  "--line",
  "--line-2",
  "--tx-1",
  "--tx-2",
  "--tx-3",
  "--tx-4",
  "--cta",
  "--cta-2",
  "--on-cta",
  "--on-cta-muted",
  "--on-cta-border",
  "--accent",
  "--accent-2",
  "--accent-weak",
  "--accent-line",
  "--on-accent",
  "--on-accent-muted",
  "--on-accent-border",
  "--k1",
  "--k2",
  "--k3",
  "--on-k",
  "--ok",
  "--ok-dot",
  "--ok-weak",
  "--ok-border",
  "--warn",
  "--warn-dot",
  "--warn-weak",
  "--warn-border",
  "--info",
  "--info-dot",
  "--info-weak",
  "--info-border",
  "--danger",
  "--danger-dot",
  "--danger-weak",
  "--danger-border",
  "--unk",
  "--unk-dot",
  "--unk-weak",
  "--muted-dot",
  "--glass-header",
  "--glass-side",
  "--glass-raised",
  "--glass-panel",
  "--glass-pop",
  "--glass-highlight",
  "--code",
  "--add",
  "--add-tx",
  "--del",
  "--del-tx",
  "--pop-bg",
  "--pop-tx",
  "--pop-sub",
  "--pop-border",
  "--pop-key",
  "--pop-code-bg",
  "--pop-code-tx",
  "--pop-btn-bg",
  "--pop-btn-hover",
  "--pop-btn-border",
  "--tool-cc",
  "--tool-agy",
  "--shadow-1",
  "--shadow-dock",
  "--shadow-glass-float",
  "--shadow-pop",
  "--shadow-tip",
  "--switch-shadow",
  "--card-shadow",
  "--sticky-shadow",
  "--veil-bg",
  "--veil-soft",
  "--hatch",
] as const;

describe("墨格 2.0（Ink & Mineral）token 清单与 4 象限主题对称性", () => {
  const tokensCss = read("./tokens.css");
  const baseCss = read("./base.css");

  const lightTokens = parseCustomProperties(
    capture(tokensCss, /:root,\s*:root\[data-theme="light"\]\s*\{([^}]*)\}/),
  );
  const explicitDarkTokens = parseCustomProperties(
    capture(tokensCss, /:root\[data-theme="dark"\]\s*\{([^}]*)\}/),
  );
  const mediaDarkTokens = parseCustomProperties(
    capture(
      tokensCss,
      /@media\s*\(prefers-color-scheme:\s*dark\)\s*\{\s*:root:not\(\[data-theme="light"\]\)\s*\{([^}]*)\}/,
    ),
  );

  it("仓库根目录存在符合 Google DESIGN.md 规范的正本，并与关键徽墨/石青/磨砂 token 保持同步", () => {
    const designMdPath = resolve(dirname(fileURLToPath(import.meta.url)), "../../../../DESIGN.md");
    expect(existsSync(designMdPath)).toBe(true);
    const designMd = readFileSync(designMdPath, "utf8");
    expect(designMd).toContain('spec: "google-design-md/1.0"');
    expect(designMd).toContain("--cta");
    expect(designMd).toContain("--glass-header");
    expect(designMd).toContain("--ok-border");
    expect(designMd).toContain("--info-border");
    expect(designMd).toContain(lightTokens["--accent"]);
    expect(designMd).toContain(explicitDarkTokens["--accent"]);
  });

  it("浅色 :root 包含全部获批的墨格 2.0 token，且无未登记游离变量", () => {
    const expected = [...STATIC_LIGHT_ONLY_TOKENS, ...THEMED_TOKENS].sort();
    expect(Object.keys(lightTokens).sort()).toEqual(expected);
  });

  it("显式深色 [data-theme='dark'] 完整覆盖全部主题色与阴影变量", () => {
    expect(Object.keys(explicitDarkTokens).sort()).toEqual([...THEMED_TOKENS].sort());
  });

  it("系统跟随深色与显式深色声明逐项完全一致（4 象限对称）", () => {
    expect(mediaDarkTokens).toEqual(explicitDarkTokens);
  });

  it("Tailwind v4 base.css 清空默认色板与动画并映射墨格 2.0 语义色、磨砂玻璃与 fc-* 动效", () => {
    expect(baseCss).toContain("--color-*: initial;");
    expect(baseCss).toContain("--animate-*: initial;");
    expect(baseCss).toContain("@custom-variant dark");
    expect(baseCss).toContain(':root:not([data-theme="light"])');
    expect(baseCss).toContain("--color-cta: var(--cta);");
    expect(baseCss).toContain("--color-glass-header: var(--glass-header);");
    expect(baseCss).toContain("--shadow-glass-float: var(--shadow-glass-float);");
    expect(baseCss).toContain("--animate-fc-scale-in:");
    expect(baseCss).toContain("--animate-fc-spin:");
    expect(baseCss).toContain("@utility fc-glass-bar");
    expect(baseCss).toContain("@utility fc-glass-float");
    expect(baseCss).toContain("@utility fc-glass-modal");
    expect(baseCss).toContain('@import "tailwindcss";');
    expect(baseCss).toContain("@layer base");
  });
});
