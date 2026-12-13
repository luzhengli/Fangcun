import { readdirSync, readFileSync } from "node:fs";
import { dirname, join, relative } from "node:path";
import { fileURLToPath } from "node:url";
import { describe, expect, it } from "vitest";

const SRC_ROOT = dirname(dirname(fileURLToPath(import.meta.url)));

/** 允许的「墨格 2.0（Ink & Mineral）」Tailwind 语义色正向白名单。 */
const ALLOWED_COLOR_TOKENS = new Set([
  "transparent",
  "current",
  "inherit",
  "win",
  "side",
  "insp",
  "raised",
  "sunken",
  "fill-1",
  "fill-2",
  "fill-3",
  "line",
  "line-2",
  "tx-1",
  "tx-2",
  "tx-3",
  "tx-4",
  "cta",
  "cta-2",
  "on-cta",
  "on-cta-muted",
  "on-cta-border",
  "accent",
  "accent-2",
  "accent-weak",
  "accent-line",
  "on-accent",
  "on-accent-muted",
  "on-accent-border",
  "k1",
  "k2",
  "k3",
  "on-k",
  "ok",
  "ok-dot",
  "ok-weak",
  "ok-border",
  "warn",
  "warn-dot",
  "warn-weak",
  "warn-border",
  "info",
  "info-dot",
  "info-weak",
  "info-border",
  "danger",
  "danger-dot",
  "danger-weak",
  "danger-border",
  "unk",
  "unk-dot",
  "unk-weak",
  "muted-dot",
  "glass-header",
  "glass-side",
  "glass-raised",
  "glass-panel",
  "glass-pop",
  "glass-highlight",
  "code",
  "add",
  "add-tx",
  "del",
  "del-tx",
  "pop-bg",
  "pop-tx",
  "pop-sub",
  "pop-border",
  "pop-key",
  "pop-code-bg",
  "pop-code-tx",
  "pop-btn-bg",
  "pop-btn-hover",
  "pop-btn-border",
  "veil",
  "veil-soft",
  "tool-cc",
  "tool-agy",
]);

/** 允许的受控动效时长白名单（DESIGN.md §7.1，含兼容别名）。 */
const ALLOWED_DURATION_TOKENS = new Set([
  "instant",
  "fast",
  "base",
  "slow",
  "press",
  "micro",
  "ui",
  "layout",
]);

/** 允许的受控动画类白名单（DESIGN.md §8，仅允许 none 与 6 个基础 fc-* 前缀动画）。 */
const ALLOWED_ANIMATE_TOKENS = new Set([
  "none",
  "fc-fade-in",
  "fc-fade-up",
  "fc-scale-in",
  "fc-slide-in-right",
  "fc-slide-up",
  "fc-spin",
]);

/** 非颜色的 Tailwind 同前缀工具类，不按色名拦截。 */
const NON_COLOR_UTILITIES = new Set([
  // text-*
  "text-left",
  "text-center",
  "text-right",
  "text-justify",
  "text-start",
  "text-end",
  "text-wrap",
  "text-nowrap",
  "text-balance",
  "text-pretty",
  "text-ellipsis",
  "text-clip",
  "text-xs",
  "text-sm",
  "text-base",
  "text-lg",
  "text-xl",
  "text-2xl",
  "text-3xl",
  // bg-*
  "bg-none",
  "bg-auto",
  "bg-cover",
  "bg-contain",
  "bg-fixed",
  "bg-local",
  "bg-scroll",
  "bg-clip-border",
  "bg-clip-padding",
  "bg-clip-content",
  "bg-clip-text",
  "bg-no-repeat",
  "bg-repeat",
  "bg-center",
  "bg-top",
  "bg-bottom",
  "bg-left",
  "bg-right",
  // border-*
  "border",
  "border-0",
  "border-2",
  "border-4",
  "border-8",
  "border-x",
  "border-y",
  "border-t",
  "border-r",
  "border-b",
  "border-l",
  "border-t-0",
  "border-r-0",
  "border-b-0",
  "border-l-0",
  "border-t-2",
  "border-r-2",
  "border-b-2",
  "border-l-2",
  "border-solid",
  "border-dashed",
  "border-dotted",
  "border-double",
  "border-hidden",
  "border-none",
  "border-collapse",
  "border-separate",
  // ring-* / outline-*
  "ring",
  "ring-0",
  "ring-1",
  "ring-2",
  "ring-4",
  "ring-8",
  "ring-inset",
  "outline",
  "outline-0",
  "outline-1",
  "outline-2",
  "outline-4",
  "outline-none",
  "outline-solid",
  "outline-dashed",
  "outline-dotted",
  "outline-double",
  // fill / stroke / divide
  "fill-none",
  "stroke-none",
  "stroke-0",
  "stroke-1",
  "stroke-2",
  "divide-x",
  "divide-y",
  "divide-x-0",
  "divide-y-0",
  "divide-solid",
  "divide-dashed",
  "divide-none",
  "decoration-solid",
  "decoration-dashed",
  "decoration-dotted",
  "decoration-underline",
  "decoration-none",
]);

const COLOR_PREFIX_RE =
  /^(bg|text|border-[tblrxy]|border|ring|outline|fill|stroke|accent|divide|decoration|placeholder|from|via|to)-(.+)$/;

const ARBITRARY_LENGTH_RE =
  /^\[(?:0|(?:\d+(?:\.\d+)?|\.\d+)(?:px|rem|em|%|ch|vh|vw|lh|ex)|calc\(.+\))\]$/;

const ARBITRARY_COLOR_PROP_RE =
  /^\[(?:background|background-color|color|border-color|border-[a-z]+-color|outline-color|fill|stroke|accent-color):/i;

const ARBITRARY_CSS_VAR_RE = /^\(--([a-zA-Z0-9_-]+)\)$/;

const ARBITRARY_VAR_FUNC_RE = /^\[var\(--([a-zA-Z0-9_-]+)\)\]$/;

/** 禁止出现在用户可见界面与示例数据中的中文工程黑话。 */
const FORBIDDEN_ZH_TERMS = [
  "物化",
  "收编",
  "纳管",
  "已漂移",
  "处漂移",
  "回流到",
  "瘦身托盘",
  "加入托盘",
  "双工具对比",
  "规则 9",
  "规则9",
  "安全护栏",
  "单栏精简设置",
] as const;

/** 禁止出现在界面文案中的内部评审代号、工程标识符、裸命令行与系统 Emoji。 */
const FORBIDDEN_COPY_PATTERNS: ReadonlyArray<{ label: string; pattern: RegExp }> = [
  { label: "内部层级代号 L1/L2/L3", pattern: /\bL[123]\b/ },
  { label: "内部缺陷号 QA-/NU-", pattern: /\b(?:QA|NU)-\d+/ },
  { label: "评审词 Blocker", pattern: /\bBlocker\b/ },
  { label: "内部错误名 StalePlan", pattern: /\bStalePlan\b/ },
  { label: "内部术语 IPC", pattern: /\bIPC\b/ },
  { label: "内部类型 WriteScope", pattern: /\bWriteScope\b/ },
  { label: "内部配置段 [[ignored]]", pattern: /\[\[ignored\]\]/ },
  { label: "内部枚举 Promote", pattern: /\bPromote\b/ },
  { label: "内部字段 above_root", pattern: /\babove_root\b/ },
  { label: "裸命令行 $ fangcun secret set", pattern: /\$\s*fangcun\s+secret\s+set/ },
  {
    label: "系统 Emoji（应改用统一线宽单色内联 SVG）",
    pattern: /(?:[\u{1F300}-\u{1FAFF}\u{2600}-\u{26FF}\u{2700}-\u{2712}\u{2714}-\u{27BF}]|\uFE0F)/u,
  },
];

function walk(dir: string, acc: string[] = []): string[] {
  for (const entry of readdirSync(dir, { withFileTypes: true })) {
    const full = join(dir, entry.name);
    if (entry.isDirectory()) {
      walk(full, acc);
    } else {
      acc.push(full);
    }
  }
  return acc;
}

/** 剥离块注释与行注释，保留代码与字符串字面量。 */
function stripComments(source: string): string {
  return source.replace(/\/\*[\s\S]*?\*\/|(^|[^:])\/\/[^\n]*/gm, "$1");
}

/** RGB (0..255) 转 HSL（H: 0..360, S: 0..100, L: 0..100）。 */
function rgbToHsl(r255: number, g255: number, b255: number): { h: number; s: number; l: number } {
  const r = r255 / 255;
  const g = g255 / 255;
  const b = b255 / 255;
  const max = Math.max(r, g, b);
  const min = Math.min(r, g, b);
  const l = (max + min) / 2;
  const d = max - min;
  if (d === 0) return { h: 0, s: 0, l: l * 100 };
  const s = d / (1 - Math.abs(2 * l - 1));
  let h = 0;
  if (max === r) h = ((g - b) / d) % 6;
  else if (max === g) h = (b - r) / d + 2;
  else h = (r - g) / d + 4;
  h = Math.round(h * 60);
  if (h < 0) h += 360;
  return { h, s: s * 100, l: l * 100 };
}

function parseHexToRgb(hex: string): [number, number, number] | null {
  const raw = hex.replace(/^#/, "");
  if (raw.length === 3) {
    const r = Number.parseInt(raw.charAt(0) + raw.charAt(0), 16);
    const g = Number.parseInt(raw.charAt(1) + raw.charAt(1), 16);
    const b = Number.parseInt(raw.charAt(2) + raw.charAt(2), 16);
    return [r, g, b];
  }
  if (raw.length === 6 || raw.length === 8) {
    const r = Number.parseInt(raw.slice(0, 2), 16);
    const g = Number.parseInt(raw.slice(2, 4), 16);
    const b = Number.parseInt(raw.slice(4, 6), 16);
    return [r, g, b];
  }
  return null;
}

/** 提取 TSX/TS 源码 className / cn / cva 字符串字面量中的候选 Tailwind 类名。 */
function extractClassTokens(source: string): string[] {
  const clean = stripComments(source);
  const tokens: string[] = [];

  const classAttrRe =
    /className\s*=\s*(?:"([^"]*)"|'([^']*)'|\{`([^`]*)`\}|\{"([^"]*)"\}|\{'([^']*)'\})/g;
  for (const m of clean.matchAll(classAttrRe)) {
    const raw = m[1] ?? m[2] ?? m[3] ?? m[4] ?? m[5] ?? "";
    const withoutExpr = raw.replace(/\$\{[^}]*\}/g, " ");
    for (const tok of withoutExpr.split(/\s+/)) {
      if (tok) tokens.push(tok);
    }
  }

  const helperCallRe = /\b(?:cn|cva|clsx|twMerge)\s*\(([\s\S]*?)\)/g;
  for (const m of clean.matchAll(helperCallRe)) {
    const body = m[1] ?? "";
    const strRe = /"([^"\n]*)"|'([^'\n]*)'|`([^`\n]*)`/g;
    for (const s of body.matchAll(strRe)) {
      const raw = (s[1] ?? s[2] ?? s[3] ?? "").replace(/\$\{[^}]*\}/g, " ");
      for (const tok of raw.split(/\s+/)) {
        if (tok) tokens.push(tok);
      }
    }
  }

  return tokens;
}

/** 校验单个 Tailwind 类名是否遵守「墨格 2.0」颜色与丝滑动效正向白名单。 */
function checkClassToken(rawToken: string): string | null {
  let base = rawToken.trim();
  while (base.includes(":")) {
    if (base.startsWith("[")) break;
    let splitIdx = -1;
    let depth = 0;
    for (let i = 0; i < base.length; i++) {
      const ch = base[i];
      if (ch === "[" || ch === "(") depth++;
      else if (ch === "]" || ch === ")") depth = Math.max(0, depth - 1);
      else if (ch === ":" && depth === 0) {
        splitIdx = i;
        break;
      }
    }
    if (splitIdx === -1) break;
    base = base.slice(splitIdx + 1);
  }
  if (!base) return null;

  if (base.startsWith("!")) base = base.slice(1);
  if (base.endsWith("!")) base = base.slice(0, -1);

  if (ARBITRARY_COLOR_PROP_RE.test(base)) {
    return `禁止通过任意 CSS 属性绕过墨格色板：${rawToken}`;
  }

  if (base.startsWith("duration-")) {
    const dur = base.slice("duration-".length);
    if (!ALLOWED_DURATION_TOKENS.has(dur)) {
      return `禁止未授权的过渡时长（仅允许 DESIGN.md 登记档位）：${rawToken}`;
    }
    return null;
  }

  if (base.startsWith("animate-")) {
    const anim = base.slice("animate-".length);
    if (!ALLOWED_ANIMATE_TOKENS.has(anim)) {
      return `禁止未授权的动画类（仅允许 none 与 fc-* 受控动效）：${rawToken}`;
    }
    return null;
  }

  if (NON_COLOR_UTILITIES.has(base)) return null;
  const cm = COLOR_PREFIX_RE.exec(base);
  if (!cm) return null;
  const prefix = cm[1] ?? "";
  const valWithAlpha = cm[2] ?? "";

  if (
    (prefix === "text" ||
      prefix.startsWith("border") ||
      prefix === "stroke" ||
      prefix === "ring" ||
      prefix === "outline") &&
    (ARBITRARY_LENGTH_RE.test(valWithAlpha) ||
      /^\[(?:\d+(?:\.\d+)?|\.\d+)\]$/.test(valWithAlpha) ||
      valWithAlpha.startsWith("offset-"))
  ) {
    return null;
  }

  const varMatch =
    ARBITRARY_CSS_VAR_RE.exec(valWithAlpha) ?? ARBITRARY_VAR_FUNC_RE.exec(valWithAlpha);
  if (varMatch) {
    const varName = varMatch[1] ?? "";
    if (!ALLOWED_COLOR_TOKENS.has(varName)) {
      return `禁止引用未在墨格清单登记的 CSS 颜色变量：${rawToken}`;
    }
    return null;
  }

  if (valWithAlpha.startsWith("[")) {
    return `禁止任意颜色值绕过墨格色板：${rawToken}`;
  }

  const colorName = valWithAlpha.replace(/\/(?:\d+|\[[^\]]+\])$/, "");
  if (!ALLOWED_COLOR_TOKENS.has(colorName)) {
    return `禁止非墨格色板类名（含 Tailwind 默认调色板）：${rawToken}`;
  }
  return null;
}

function scanClassViolations(source: string): string[] {
  const violations: string[] = [];
  for (const tok of extractClassTokens(source)) {
    const err = checkClassToken(tok);
    if (err) violations.push(err);
  }
  return violations;
}

function extractVisibleTextLiterals(source: string): string[] {
  const clean = stripComments(source);
  const out: string[] = [];

  const withoutImports = clean.replace(/^\s*import\s+[\s\S]*?from\s+["'][^"']+["'];?/gm, "");
  const litRe =
    /"([^"\n\\]*(?:\\.[^"\n\\]*)*)"|'([^'\n\\]*(?:\\.[^'\n\\]*)*)'|`([^`\\]*(?:\\.[^`\\]*)*)`/g;
  for (const m of withoutImports.matchAll(litRe)) {
    const val = m[1] ?? m[2] ?? m[3] ?? "";
    if (val) out.push(val);
  }

  const jsxTextRe = />([^<>{}]+)</g;
  for (const m of withoutImports.matchAll(jsxTextRe)) {
    const text = (m[1] ?? "").trim();
    if (text) out.push(text);
  }
  return out;
}

describe("设计系统、墨格 2.0 零紫守卫、正向白名单与零黑话自动化守卫", () => {
  it("零紫红线（Zero-Purple Guard）：tokens.css 全量色值严禁出现紫/靛蓝/蓝紫色相（210°–345°, S > 15%）", () => {
    const tokensCss = stripComments(readFileSync(join(SRC_ROOT, "styles/tokens.css"), "utf8"));
    const violations: string[] = [];

    for (const m of tokensCss.matchAll(/#([0-9a-fA-F]{3,8})\b/g)) {
      const hex = `#${m[1]}`;
      const rgb = parseHexToRgb(hex);
      if (!rgb) continue;
      const { h, s } = rgbToHsl(rgb[0], rgb[1], rgb[2]);
      if (s > 15 && h >= 210 && h <= 345) {
        violations.push(`hex ${hex} 落入禁用蓝紫/紫罗兰色相带（H=${h}°, S=${s.toFixed(1)}%）`);
      }
    }

    for (const m of tokensCss.matchAll(/rgba?\(\s*(\d+)\s*,\s*(\d+)\s*,\s*(\d+)/gi)) {
      const r = Number(m[1]);
      const g = Number(m[2]);
      const b = Number(m[3]);
      const { h, s } = rgbToHsl(r, g, b);
      if (s > 15 && h >= 210 && h <= 345) {
        violations.push(
          `rgb(${r},${g},${b}) 落入禁用蓝紫/紫罗兰色相带（H=${h}°, S=${s.toFixed(1)}%）`,
        );
      }
    }

    expect(violations).toEqual([]);
  });

  it("正向白名单单测：精准拦截全部 5 类 Tailwind v4 绕过反例及默认调色板", () => {
    const bypassSamples = [
      'className="bg-[red]"',
      'className="[background-color:rebeccapurple]"',
      'className="bg-(--unknown)"',
      'className="duration-700"',
      'className="animate-spin"',
      'className="bg-blue-500 text-amber-600"',
      'className="hover:bg-[rgb(255,0,0)]"',
      'className="dark:border-gray-700"',
    ];
    for (const sample of bypassSamples) {
      expect(scanClassViolations(sample).length, `应当拦截：${sample}`).toBeGreaterThan(0);
    }

    const validSample =
      'className="bg-win bg-glass-header text-tx-1 border-line border-info-border/75 bg-ok-weak/55 bg-cta text-on-cta hover:bg-fill-1 bg-ok/25 text-[11px] duration-base transition-colors animate-fc-fade-up animate-none"';
    expect(scanClassViolations(validSample)).toEqual([]);
  });

  it("全目录零 .module.css 残留（Tailwind CSS v4 全量收口）", () => {
    const cssModules = walk(SRC_ROOT)
      .filter((f) => f.endsWith(".module.css"))
      .map((f) => relative(SRC_ROOT, f));
    expect(cssModules).toEqual([]);
  });

  it("全目录样式与组件（含 styles/base.css）不得硬编码 #hex 或 rgb()/rgba() 色值", () => {
    const violations: string[] = [];
    const colorPattern = /#[0-9a-fA-F]{3,8}\b|rgba?\(/gi;
    const files = walk(SRC_ROOT).filter(
      (f) =>
        /\.(css|ts|tsx)$/.test(f) &&
        !/\.test\.(ts|tsx)$/.test(f) &&
        !f.endsWith("styles/tokens.css") &&
        !f.includes("/ipc/bindings/"),
    );

    for (const file of files) {
      const clean = stripComments(readFileSync(file, "utf8"));
      const rel = relative(SRC_ROOT, file);
      const matches = clean.match(colorPattern);
      if (matches && matches.length > 0) {
        violations.push(`${rel}: 存在硬编码色值 ${matches.join(", ")}`);
      }
    }
    expect(violations).toEqual([]);
  });

  it("全目录 TSX/TS 仅允许使用墨格 2.0 正向白名单颜色与受控动效类", () => {
    const violations: string[] = [];
    const files = walk(SRC_ROOT).filter(
      (f) => /\.(ts|tsx)$/.test(f) && !/\.test\.(ts|tsx)$/.test(f) && !f.includes("/ipc/bindings/"),
    );
    for (const file of files) {
      const rel = relative(SRC_ROOT, file);
      const errs = scanClassViolations(readFileSync(file, "utf8"));
      for (const err of errs) {
        violations.push(`${rel}: ${err}`);
      }
    }
    expect(violations).toEqual([]);
  });

  it("零工程黑话、零系统 Emoji、零裸命令行守卫", () => {
    const violations: string[] = [];
    const scanDirs = ["app", "components", "pages", "shell", "state", "ipc/fixtures"] as const;

    for (const dir of scanDirs) {
      const dirPath = join(SRC_ROOT, dir);
      const files = walk(dirPath).filter(
        (f) => /\.(ts|tsx)$/.test(f) && !/\.test\.(ts|tsx)$/.test(f),
      );
      for (const file of files) {
        const rel = relative(SRC_ROOT, file);
        const source = readFileSync(file, "utf8");
        const clean = stripComments(source);
        for (const term of FORBIDDEN_ZH_TERMS) {
          if (clean.includes(term)) {
            violations.push(`${rel}: 包含禁用黑话「${term}」`);
          }
        }
        const visibleStrings = extractVisibleTextLiterals(source);
        for (const text of visibleStrings) {
          for (const rule of FORBIDDEN_COPY_PATTERNS) {
            if (rule.pattern.test(text)) {
              violations.push(`${rel}: 命中禁词「${rule.label}」 -> ${text.slice(0, 60)}`);
            }
          }
        }
      }
    }
    expect(violations).toEqual([]);
  });
});
