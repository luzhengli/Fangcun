---
name: "Fangcun Ink & Mineral 2.0"
version: "2.1.0"
spec: "google-design-md/1.0"
platform: "macOS Desktop (Tauri v2 + React + Tailwind CSS v4)"
language: "zh-CN"
theme_modes:
  - light
  - dark
  - system
invariants:
  zero_purple_strict_hue_deg: [235, 315]
  zero_purple_clean_hue_deg: [210, 345]
  zero_purple_max_saturation_pct: 15
  header_height_px: 52
  toolbar_control_height_px: 28
  sidebar_width_px: 224
  drawer_width_px: 440
  traffic_light_safe_zone_px: { x: [0, 78], y: [0, 52] }
  single_primary_cta_per_viewport: true
  wcag_text_min_contrast: 4.5
  wcag_ui_min_contrast: 3.0
colors:
  light:
    surfaces:
      win: "#FFFFFF"
      side: "#F7F7F6"
      insp: "#FAFAF9"
      raised: "#FFFFFF"
      sunken: "#F2F2F0"
    fills_and_borders:
      fill_1: "rgba(23, 23, 23, 0.04)"
      fill_2: "rgba(23, 23, 23, 0.075)"
      fill_3: "rgba(23, 23, 23, 0.13)"
      line: "rgba(23, 23, 23, 0.085)"
      line_2: "rgba(23, 23, 23, 0.15)"
    ink:
      tx_1: "#171717"
      tx_2: "#4A4A48"
      tx_3: "#6E6D6A"
      tx_4: "#9A9996"
    cta:
      cta: "#171717"
      cta_2: "#2E2E2D"
      on_cta: "#FFFFFF"
      on_cta_muted: "rgba(255, 255, 255, 0.16)"
      on_cta_border: "rgba(255, 255, 255, 0.24)"
    accent:
      accent: "#0F766E"
      accent_2: "#115E59"
      accent_weak: "#EBF5F4"
      accent_line: "rgba(15, 118, 110, 0.34)"
      on_accent: "#FFFFFF"
      k1: "#0F766E"
      k2: "#289A8D"
      k3: "#51A197"
    semantic:
      ok: { text: "#15693A", dot: "#1F9D55", weak: "#E9F6EE", border: "rgba(31, 157, 85, 0.28)" }
      warn: { text: "#944C00", dot: "#D97706", weak: "#FEF5E7", border: "rgba(217, 119, 6, 0.34)" }
      info: { text: "#0D6E7E", dot: "#0E93A8", weak: "#EAF6F8", border: "rgba(14, 147, 168, 0.28)" }
      danger: { text: "#B42318", dot: "#DC3D43", weak: "#FDECEC", border: "rgba(220, 61, 67, 0.35)" }
      unk: { text: "#6E5643", dot: "#8C705A", weak: "#F4F0EC" }
      muted_dot: "#9A9996"
    glass:
      glass_header: "rgba(255, 255, 255, 0.78)"
      glass_side: "rgba(247, 247, 246, 0.82)"
      glass_raised: "rgba(255, 255, 255, 0.84)"
      glass_panel: "rgba(255, 255, 255, 0.90)"
      glass_pop: "rgba(24, 24, 23, 0.88)"
      glass_highlight: "rgba(255, 255, 255, 0.72)"
    tools:
      claude_code: "#D97757"
      antigravity: "#0F766E"
  dark:
    surfaces:
      win: "#111111"
      side: "#161615"
      insp: "#191918"
      raised: "#20201E"
      sunken: "#0C0C0B"
    fills_and_borders:
      fill_1: "rgba(255, 255, 255, 0.045)"
      fill_2: "rgba(255, 255, 255, 0.08)"
      fill_3: "rgba(255, 255, 255, 0.14)"
      line: "rgba(255, 255, 255, 0.085)"
      line_2: "rgba(255, 255, 255, 0.15)"
    ink:
      tx_1: "#EDEDEC"
      tx_2: "#B8B8B4"
      tx_3: "#8E8E89"
      tx_4: "#63635E"
    cta:
      cta: "#F2F2F0"
      cta_2: "#DFDFDC"
      on_cta: "#111111"
      on_cta_muted: "rgba(17, 17, 17, 0.12)"
      on_cta_border: "rgba(17, 17, 17, 0.22)"
    accent:
      accent: "#2DD4BF"
      accent_2: "#5EEAD4"
      accent_weak: "#112A27"
      accent_line: "rgba(45, 212, 191, 0.38)"
      on_accent: "#071A18"
      k1: "#2DD4BF"
      k2: "#199E8E"
      k3: "#247067"
    semantic:
      ok: { text: "#4ADE80", dot: "#22C55E", weak: "#132C1D", border: "rgba(34, 197, 94, 0.32)" }
      warn: { text: "#FBBF24", dot: "#F59E0B", weak: "#2E210C", border: "rgba(245, 158, 11, 0.40)" }
      info: { text: "#5ED4E3", dot: "#22B8CF", weak: "#112A2F", border: "rgba(34, 184, 207, 0.34)" }
      danger: { text: "#FF7B77", dot: "#F05252", weak: "#35191A", border: "rgba(240, 82, 82, 0.42)" }
      unk: { text: "#C8B09A", dot: "#A98E75", weak: "#27211C" }
      muted_dot: "#6B6B66"
    glass:
      glass_header: "rgba(17, 17, 17, 0.76)"
      glass_side: "rgba(22, 22, 21, 0.82)"
      glass_raised: "rgba(32, 32, 30, 0.80)"
      glass_panel: "rgba(21, 21, 20, 0.88)"
      glass_pop: "rgba(38, 38, 36, 0.86)"
      glass_highlight: "rgba(255, 255, 255, 0.08)"
    tools:
      claude_code: "#D97757"
      antigravity: "#2DD4BF"
typography:
  sans: '-apple-system, BlinkMacSystemFont, "SF Pro Text", "PingFang SC", "Inter", "Noto Sans SC", sans-serif'
  mono: '"SF Mono", ui-monospace, "JetBrains Mono", Menlo, monospace'
  numeric_variant: "tabular-nums"
  scale_px:
    hero: 21
    dialog_title: 15.5
    page_h1: 15
    budget_num: 15
    brand: 13.5
    body: 13
    control: 12.5
    compact_control: 12
    caption: 12
    eyebrow: 11
    kbd: 10.5
spacing:
  page_padding_x_px: 24
  page_padding_x_mobile_px: 14
  header_height_px: 52
  header_padding_x_px: 20
  sidebar_width_px: 224
  drawer_width_px: 440
  modal_width_px: 720
  modal_compact_width_px: 460
rounded:
  sm: "6px"
  md: "10px"
  lg: "14px"
  pill: "9999px"
elevation:
  shadow_1_light: "0 0 0 0.5px rgba(23, 23, 23, 0.10), 0 1px 2px rgba(23, 23, 23, 0.05)"
  shadow_1_dark: "0 0 0 0.5px rgba(255, 255, 255, 0.10), 0 1px 2px rgba(0, 0, 0, 0.45)"
  shadow_glass_float_light: "0 12px 32px rgba(0, 0, 0, 0.11), 0 0 0 1px rgba(23, 23, 23, 0.09), inset 0 1px 0 var(--glass-highlight)"
  shadow_glass_float_dark: "0 16px 40px rgba(0, 0, 0, 0.56), 0 0 0 1px rgba(255, 255, 255, 0.12), inset 0 1px 0 var(--glass-highlight)"
  shadow_pop_light: "0 20px 56px rgba(0, 0, 0, 0.16), 0 0 0 0.5px rgba(23, 23, 23, 0.12)"
  shadow_pop_dark: "0 24px 64px rgba(0, 0, 0, 0.68), 0 0 0 0.5px rgba(255, 255, 255, 0.14)"
glass:
  fc_glass_bar: "blur(16px) saturate(165%)"
  fc_glass_float: "blur(20px) saturate(180%)"
  fc_glass_modal: "blur(24px) saturate(185%)"
  reduced_transparency_fallback: "opaque surface tokens + backdrop-filter: none"
motion:
  easings:
    ease_out_quart: "cubic-bezier(0.22, 1, 0.36, 1)"
    ease_out_expo: "cubic-bezier(0.16, 1, 0.3, 1)"
    ease_in_out: "cubic-bezier(0.4, 0, 0.2, 1)"
    ease_exit: "cubic-bezier(0.4, 0, 1, 1)"
  durations_ms:
    instant: 90
    fast: 150
    base: 210
    slow: 280
  approved_animations:
    - fc-fade-in
    - fc-fade-up
    - fc-scale-in
    - fc-slide-in-right
    - fc-slide-up
    - fc-spin
  instant_interaction_policy: "Prioritize zero-lag responsiveness over decorative motion; avoid animating transform/filter over backdrop-filter surfaces, avoid page-enter/stagger/exit-delay/JS-layout-glide"
  reduced_motion_policy: "0ms delay, 0.01ms animation/transition duration"
---

# 方寸 Fangcun 设计系统正本 — 墨格 2.0（Ink & Mineral）

> 本文件遵循 **Google `DESIGN.md`（Google Stitch `DESIGN.md` 1.0 双层规范）** 编写：顶部 YAML Front Matter 提供机器可读的确定性 Token 契约，正文 9 节提供人与 AI 编程代理共同遵守的唯一视觉与交互正本。
> 代码落点：[tokens.css](apps/desktop/src/styles/tokens.css)、[base.css](apps/desktop/src/styles/base.css)、[tokens.test.ts](apps/desktop/src/styles/tokens.test.ts) 与 [designGuard.test.ts](apps/desktop/src/styles/designGuard.test.ts)。

---

## 1. Overview · Visual Theme & Atmosphere（视觉主题与氛围）

### 1.1 品牌气质与设计意象

**墨格 2.0（Ink & Mineral）** 回归「方寸」品牌本意：**宣纸素底、徽墨定骨、石青点睛、毫厘对齐、磨砂透景**。

方寸是面向开发者的 macOS 原生 Agent 上下文管理器，视觉氛围追求**克制、精准、高密度、零噪音**：
- **告别旧版蓝紫色（Cobalt / Violet）**：彻底清除会于 macOS P3 广色域屏幕下泛紫的冷蓝灰与蓝紫强调色，改用无偏色的暖宣纸白 / 阶梯炭黑中性表面，搭配纯徽墨主行动按钮（`--cta`）与石青绿（`--accent`，Hue `173°–176°`）唯一焦点色。
- **信息优先于装饰**：每屏最多 1 个实心主 CTA；提示卡用柔透底面与 `1px` 细描边替代厚重彩条；数字一律等宽对齐；交互以即时零卡顿响应为先，不堆砌拖慢切页或与磨砂合成冲突的装饰动画；顶栏与浮层借由动态磨砂透出真实滚过的内容层次。

### 1.2 参考标杆与吸收原则

| 标杆体系 | 吸收的核心语言 | 在方寸中的落点 |
| --- | --- | --- |
| **Vercel Geist Design System** | 纯中性纸白/炭黑阶梯；黑墨实心主钮（Monochrome Ink CTA）；`0.5px` 描边阴影；全周细边轻透 Note 提示卡 | `--cta` 徽墨主按钮与 `[方]` 印章；`--shadow-1` 亚像素结构细线；`NoticeRow` 全周 `1px` 语义细描边 |
| **Linear** | 分层炭黑深色阶梯（`#111111 → #161615 → #191918 → #20201E`）；收紧标题负字距；即时无拖泥带水的桌面响应 | 4 级炭黑表面；`-0.015em` 页面标题；轻量颜色过渡、零切页/弹层卡顿 |
| **Raycast & Cursor** | 高密度工程工作台；全站等宽数字（`tabular-nums`）；统一细线单色 SVG 图标；键盘优先（`⌘K`、`⌘,`、`⌘\`、`⌘↩`、`Esc`） | 预算条/清单数字垂直对齐；`28px` 紧凑顶栏工具条；完整键盘闭环 |
| **Apple macOS Sequoia HIG** | `52pt` SplitView 统一顶栏；`28pt` 工具栏控件基准；原生红绿灯 `0..78px` 安全区；动态磨砂材质（Vibrancy Materials） | 侧栏与主区严锁 `52px` 等高接缝；三档 `fc-glass-*` 动态磨砂；滚入式吸顶顶栏 |
| **Radix Colors & Themes** | 感知均匀的语义色阶；Light/Dark 双主题严过 WCAG AA（正文 `>= 4.5:1`，图形/状态控件 `>= 3.0:1`）；轻透 Surface Callout | 石青绿 + 松绿 + 赭琥珀 + 石青碧 + 朱砂红 + 古铜褐（替代旧紫） |

---

## 2. Colors · Color Palette & Roles（色彩系统、零紫红线与 4 象限 Token 正本）

### 2.1 零紫不变式（Zero-Purple Invariant — 不可突破铁律）

1. **严格禁区**：`tokens.css`、Tailwind 语义类、内联 SVG 与运行时计算色值，**绝对禁止任何色相落在 `235°–315°`（紫 / 靛蓝 / 薰衣草 / 紫罗兰）且饱和度 `S > 15%` 的颜色**。
2. **收紧清净带**：墨格 2.0 进一步清空整个 **`210°–345°` 色相区间**（含偏紫钴蓝与品红），连中性灰与磨砂半透明表面也保持纯中性 / 微暖纸炭（`S <= 4%`），彻底杜绝 Mac P3 泛紫。
3. **双角色分工**：
   - **徽墨主行动色（`--cta`）**：每屏唯一实心主按钮（`Button variant="primary"`）与品牌印章 `[方]`。Light `#171717` / Dark `#F2F2F0`。
   - **石青绿强调色（`--accent`，Hue `173°–176°`）**：全站唯一彩色交互标点，用于活动页签滑条、侧栏选中项、下拉选中态、Switch 开启轨、键盘焦点环、链接、草稿徽标与待写入 Dock 边框。

### 2.2 完整 CSS Token 对照表（Light / Dark 4 象限对称）

> `tokens.css` 必须维持 4 象限对称：`:root, :root[data-theme="light"]`、`:root[data-theme="dark"]` 与 `@media (prefers-color-scheme: dark) { :root:not([data-theme="light"]) }` 三段中，深色两段键值逐项完全一致（由 `tokens.test.ts` 自动强检）。

#### A. 表面层与中性阶梯（Surfaces, Fills, Borders & Ink）

| CSS Token | Tailwind 名 | 浅色 Light | 深色 Dark | 角色与对比度 |
| --- | --- | --- | --- | --- |
| `--win` | `win` | `#FFFFFF` | `#111111` | 主工作区画布（宣纸白 / 深炭黑） |
| `--side` | `side` | `#F7F7F6` | `#161615` | 左侧导航栏（极淡暖纸灰 / 微阶炭灰） |
| `--insp` | `insp` | `#FAFAF9` | `#191918` | 预算条、卡片内嵌底面、弹层页脚底 |
| `--raised` | `raised` | `#FFFFFF` | `#20201E` | 卡片、按钮、输入框默认浮起面 |
| `--sunken` | `sunken` | `#F2F2F0` | `#0C0C0B` | 搜索输入框默认底、凹槽、禁用容器 |
| `--fill-1` | `fill-1` | `rgba(23, 23, 23, 0.04)` | `rgba(255, 255, 255, 0.045)` | 极轻悬停底 |
| `--fill-2` | `fill-2` | `rgba(23, 23, 23, 0.075)` | `rgba(255, 255, 255, 0.08)` | 按下 / 徽标底 / 分段滑块底 / 预算条轨道底 |
| `--fill-3` | `fill-3` | `rgba(23, 23, 23, 0.13)` | `rgba(255, 255, 255, 0.14)` | 开关关闭态轨道 / 强化填充 |
| `--line` | `line` | `rgba(23, 23, 23, 0.085)` | `rgba(255, 255, 255, 0.085)` | `1px` 结构分割线（顶栏底线、侧栏右边界、表头底线） |
| `--line-2` | `line-2` | `rgba(23, 23, 23, 0.15)` | `rgba(255, 255, 255, 0.15)` | 控件、输入框、浮层、卡片外描边 |
| `--tx-1` | `tx-1` | `#171717` | `#EDEDEC` | 一级主字（Light `17.93:1` / Dark `16.12:1`） |
| `--tx-2` | `tx-2` | `#4A4A48` | `#B8B8B4` | 二级正文与次级导航（Light `8.88:1` / Dark `9.49:1`） |
| `--tx-3` | `tx-3` | `#6E6D6A` | `#8E8E89` | 三级元信息、副标题、分组标头（Light `5.17:1` / Dark `5.74:1`） |
| `--tx-4` | `tx-4` | `#9A9996` | `#63635E` | 占位符与弱化提示图标 |

#### B. 徽墨主行动色（Obsidian Ink CTA & Brand Seal）

| CSS Token | Tailwind 名 | 浅色 Light | 深色 Dark | 角色与对比度 |
| --- | --- | --- | --- | --- |
| `--cta` | `cta` | `#171717` | `#F2F2F0` | 唯一主按钮实心底、品牌印章 `[方]` 底 |
| `--cta-2` | `cta-2` | `#2E2E2D` | `#DFDFDC` | 主按钮悬停态 |
| `--on-cta` | `on-cta` | `#FFFFFF` | `#111111` | 主按钮与印章反字（Light `17.93:1` / Dark `16.85:1`） |
| `--on-cta-muted` | `on-cta-muted` | `rgba(255, 255, 255, 0.16)` | `rgba(17, 17, 17, 0.12)` | 主按钮内 `<Kbd>` 底色 |
| `--on-cta-border` | `on-cta-border` | `rgba(255, 255, 255, 0.24)` | `rgba(17, 17, 17, 0.22)` | 主按钮内 `<Kbd>` 描边 |

#### C. 石青绿焦点强调色与上下文色阶（Deep Mineral Teal — Hue `173°–176°`）

| CSS Token | Tailwind 名 | 浅色 Light | 深色 Dark | 角色与对比度 |
| --- | --- | --- | --- | --- |
| `--accent` | `accent` | `#0F766E` | `#2DD4BF` | 页签滑条、侧栏选中态、Switch 开启轨、Focus Ring、链接（Light `5.47:1` / Dark `10.14:1`） |
| `--accent-2` | `accent-2` | `#115E59` | `#5EEAD4` | 强调色悬停态（Light `7.52:1` / Dark `13.4:1`） |
| `--accent-weak` | `accent-weak` | `#EBF5F4` | `#112A27` | 侧栏当前项、下拉选中项、草稿徽标轻底 |
| `--accent-line` | `accent-line` | `rgba(15, 118, 110, 0.34)` | `rgba(45, 212, 191, 0.38)` | 输入框 Focus Ring 柔光环、ApplyDock 边框、选中描边 |
| `--on-accent` | `on-accent` | `#FFFFFF` | `#071A18` | 强调色底反字 / Switch 开启态滑块 |
| `--on-accent-muted` | `on-accent-muted` | `rgba(255, 255, 255, 0.16)` | `rgba(7, 26, 24, 0.18)` | 强调底上快捷键胶囊底 |
| `--on-accent-border` | `on-accent-border` | `rgba(255, 255, 255, 0.24)` | `rgba(7, 26, 24, 0.26)` | 强调底上快捷键胶囊描边 |
| `--k1` / `--k2` / `--k3` | `k1` / `k2` / `k3` | `#0F766E` / `#289A8D` / `#51A197` | `#2DD4BF` / `#199E8E` / `#247067` | 预算条三阶同源石青色阶（指令 / Skills / 全局带入） |
| `--on-k` | `on-k` | `#FFFFFF` | `#0A1D1B` | 色阶反字 |

#### D. 六种语义状态色（含四态全周细描边 Token）

| 语义 | CSS Token | 浅色 Light | 深色 Dark | 色相与对比度 |
| --- | --- | --- | --- | --- |
| **松绿 `ok`**（已同步 / 安全 / 省空间） | `--ok` / `--ok-dot` / `--ok-weak` / `--ok-border` | `#15693A` / `#1F9D55` / `#E9F6EE` / `rgba(31, 157, 85, 0.28)` | `#4ADE80` / `#22C55E` / `#132C1D` / `rgba(34, 197, 94, 0.32)` | Hue `142°–150°` · 字 `6.06:1` / `8.57:1` |
| **赭琥珀 `warn`**（待决定 / 本地已改 / 冲突） | `--warn` / `--warn-dot` / `--warn-weak` / `--warn-border` | `#944C00` / `#D97706` / `#FEF5E7` / `rgba(217, 119, 6, 0.34)` | `#FBBF24` / `#F59E0B` / `#2E210C` / `rgba(245, 158, 11, 0.40)` | Hue `31°–38°` · 字 `5.90:1` / `9.39:1` |
| **石青碧 `info`**（可更新 / 全局 / 修改） | `--info` / `--info-dot` / `--info-weak` / `--info-border` | `#0D6E7E` / `#0E93A8` / `#EAF6F8` / `rgba(14, 147, 168, 0.28)` | `#5ED4E3` / `#22B8CF` / `#112A2F` / `rgba(34, 184, 207, 0.34)` | Hue `187°–190°` · 字 `5.36:1` / `8.60:1` |
| **朱砂红 `danger`**（明文密钥 / 脚本变更 / 不可逆） | `--danger` / `--danger-dot` / `--danger-weak` / `--danger-border` | `#B42318` / `#DC3D43` / `#FDECEC` / `rgba(220, 61, 67, 0.35)` | `#FF7B77` / `#F05252` / `#35191A` / `rgba(240, 82, 82, 0.42)` | Hue `2°–4°` · 字 `5.76:1` / `6.40:1` |
| **古铜褐 `unk`**（外部手动安装 / 个人覆盖） | `--unk` / `--unk-dot` / `--unk-weak` | `#6E5643` / `#8C705A` / `#F4F0EC` | `#C8B09A` / `#A98E75` / `#27211C` | Hue `26°–29°` 低饱和古铜（替代旧紫） |
| **石炭灰 `muted`**（已停用 / 工具内置只读） | `--muted-dot` | `#9A9996` | `#6B6B66` | 纯中性无饱和度 |

#### E. 动态磨砂表面、代码 Diff、浮现气泡与工具识别色

| 分组 | CSS Token | 浅色 Light | 深色 Dark |
| --- | --- | --- | --- |
| **动态磨砂玻璃** | `--glass-header` / `--glass-side` / `--glass-raised` | `rgba(255, 255, 255, 0.78)` / `rgba(247, 247, 246, 0.82)` / `rgba(255, 255, 255, 0.84)` | `rgba(17, 17, 17, 0.76)` / `rgba(22, 22, 21, 0.82)` / `rgba(32, 32, 30, 0.80)` |
| **磨砂弹层与高光** | `--glass-panel` / `--glass-pop` / `--glass-highlight` | `rgba(255, 255, 255, 0.90)` / `rgba(24, 24, 23, 0.88)` / `rgba(255, 255, 255, 0.72)` | `rgba(21, 21, 20, 0.88)` / `rgba(38, 38, 36, 0.86)` / `rgba(255, 255, 255, 0.08)` |
| **代码与 Diff** | `--code` / `--add` / `--add-tx` / `--del` / `--del-tx` | `#F5F5F3` / `#E9F6EE` / `#145C32` / `#FDECEC` / `#9E1F16` | `#1B1B1A` / `#142C1E` / `#6EE7A0` / `#35191A` / `#FF8E8A` |
| **浮现气泡 & Toast** | `--pop-bg` / `--pop-tx` / `--pop-sub` / `--pop-border` | `#181817` / `#F2F2F0` / `#A8A8A3` / `rgba(255, 255, 255, 0.13)` | `#262624` / `#F5F5F3` / `#B2B2AC` / `rgba(255, 255, 255, 0.16)` |
| **气泡内交互** | `--pop-key` / `--pop-code-bg` / `--pop-code-tx` | `#DFDFDC` / `rgba(255, 255, 255, 0.09)` / `#D2F1EC` | `#E6E6E2` / `rgba(255, 255, 255, 0.10)` / `#A7F3E8` |
| **气泡按钮** | `--pop-btn-bg` / `--pop-btn-hover` / `--pop-btn-border` | `rgba(255, 255, 255, 0.10)` / `rgba(255, 255, 255, 0.20)` / `rgba(255, 255, 255, 0.22)` | `rgba(255, 255, 255, 0.12)` / `rgba(255, 255, 255, 0.22)` / `rgba(255, 255, 255, 0.22)` |
| **原生 Agent 识别色**（界面已停用，见 7.10；token 因守卫测试保留） | `--tool-cc` / `--tool-agy` | `#D97757`（陶土橙） / `#0F766E`（石青绿） | `#D97757` / `#2DD4BF`（亮青玉） |

---

## 3. Typography · Typography Rules（排版标尺与等宽数字）

### 3.1 字体栈

```css
--font: -apple-system, BlinkMacSystemFont, "SF Pro Text", "PingFang SC", "Inter", "Noto Sans SC", sans-serif;
--mono: "SF Mono", ui-monospace, "JetBrains Mono", Menlo, monospace;
```

### 3.2 字号与字距标尺

| 角色 | 字号 / 行高 | 字重 | 字距（Tracking） | 使用位置 |
| --- | --- | --- | --- | --- |
| 欢迎页主标 | `21px` / `1.28` | `700` | `-0.022em` | `WelcomePage` Hero `h2` |
| 弹层 / 抽屉标题 | `15.5px` / `1.35` | `700` | `-0.015em` | `ModalDialog`、`Sheet` 顶栏标题 |
| 页面顶栏 H1 | `15px` / `1.3` | `600` | `-0.015em` | 所有页面 `52px` `<header>` 标题 |
| 预算主数字 | `15px` / `1.2` | `700` | `-0.02em` | `BudgetStrip` 常驻 Token 数值 |
| 品牌名 | `13.5px` / `1.0` | `600` | `0` | 侧栏左上角 `[方]寸` 印章组合（黑底白字 `[方]` 紧接 `寸`，无重复 `方` 字） |
| 标准正文 / 导航 / 页签 | `13px` / `1.45` | `400` / `500` | `0` | 侧栏主导航、下划线页签、列表主名称 |
| 标准按钮与提示卡正文 | `12.5px` / `1.45` | `500` / `400` | `0` | `Button`、`NoticeRow`、次级项目行 |
| 紧凑顶栏控件 & 搜索输入 | `12px` / `1.4` | `500` / `400` | `0` | `SearchInput`、`AgentDropdown`、`TimeMachinePage` `<select>`、路径与元信息 |
| 分组标题 / 徽标 / Pill | `11px` / `1.4` | `600` / `500` | `+0.01em` | `我的项目`、`最近发现`、`Pill`、计数徽标 |
| 快捷键 / 微标签 | `10.5px` / `1.3` | `600` / `500` | `0` | `<Kbd>`、`待写 N` 徽标 |

### 3.3 等宽数字铁律

- `body`、`code`、`pre`、`.mono`、`table`、`dd`、`.tabular` 全局启用 `font-variant-numeric: tabular-nums`，确保侧栏计数、预算条 Token、列表时间列垂直对齐且数值更新时不横向跳动。

---

## 4. Layout · Layout Principles & macOS Window Geometry（布局原则、52px 锁高、固定槽位与红绿灯安全区）

### 4.1 核心骨架尺寸

- 桌面侧栏展开宽：**`224px`**（折叠为 `0px`）；窄屏抽屉断点：**`< 960px`**
- 统一顶栏高度：**`52px`**（侧栏与主工作区双栏锁死，`Math.abs(sidebarHeader.bottom - mainHeader.bottom) <= 0.5px`）
- 顶栏统一控件高度：**`28px`**（`52px = 12px + 28px + 12px` 完美光学居中）
- 右侧详情抽屉：**`440px`**；居中决策弹层：**`720px`**；轻量设置/确认弹层：**`460px`**
- 底部 `ApplyDock` 左偏移：桌面展开 `left-[248px]`（`224px + 24px`），折叠 `left-6`，窄屏 `left-3.5`

### 4.2 52px 锁高与右侧固定槽位架构（零跳动铁律）

所有页面共用 `PageHeader`（`apps/desktop/src/shell/PageHeader.tsx`），严锁：
```
h-[52px] shrink-0 box-border flex-nowrap items-center border-b border-line bg-glass-header fc-glass-bar
```
**右侧固定槽位顺序（从左到右）**：
```
[左侧: 折叠按钮 + 页面 H1 / 副标题 / 页签]  <弹性拖拽留白>  [right 页面操作]  |  [agentSlot]  [searchSlot]
```
1. **`searchSlot`（最右锚定，`w-[184px] max-[1024px]:w-[156px]`）**：存在于 `ProjectPage`、`SharedPage`（全局 & 技能库共享）、`InboxPage`、`TimeMachinePage`。跨所有列表页与侧栏展开/折叠切换时，`(x, y)` 偏移 **<= 1px**。
2. **`agentSlot`（紧邻 `searchSlot` 左侧，`align="end"`）**：存在于 `ProjectPage` 与 `SharedPage`（全局页签）。`AgentDropdown` 固定 `h-[28px] w-[140px]`，确保在任意项目间、任意 Agent 名称间、`ProjectPage ↔ SharedPage` 间以及侧栏收放时，`(x, y, width, height)` **零像素漂移**。
3. **统一 `28px` 工具栏基准**：顶栏内 `SearchInput`、`AgentDropdown`、`TimeMachinePage` `<select>`、`Button default`、`Button icon` 全部锁定 **`28px`** 高度，构成一条齐整的 macOS 工具栏基线。
4. **防挤压退让**：`ProjectPage` 路径副标题限制 `max-w-[180px] max-[1160px]:hidden`，保证窄桌面下始终留出充足窗口拖拽留白且永不折行。

### 4.3 macOS 红绿灯安全区与全顶栏拖拽

- `tauri.conf.json` 固定：`"titleBarStyle": "Overlay"`、`"hiddenTitle": true`、`"trafficLightPosition": { "x": 20, "y": 24.25 }`。
- **独占禁区**：Tauri Overlay 模式下 **`x: 0..78px, y: 0..52px`** 严禁渲染任何标志、文字或交互控件。
  - 桌面侧栏展开：侧栏顶栏 `pl-[80px] pr-2.5`，主区顶栏 `px-5`。
  - 桌面侧栏折叠或 `< 960px`：主区顶栏 `pl-[82px] pr-5`（`transition-[padding-left] duration-base ease-out-quart`）。
- **全顶栏拖拽**：侧栏与主区 `52px` 顶栏容器、非交互标题与弹性留白全部标注 `data-tauri-drag-region=""` + `.fc-drag-region`；所有交互控件（按钮、页签、`AgentDropdown`、`SearchInput`）包裹 `.fc-no-drag`。

### 4.4 可收起桌面侧栏

- 触发入口：侧栏顶栏 `PanelLeftCloseIcon`、折叠后主区顶栏 `PanelLeftOpenIcon`、快捷键 `⌘\` / `⌃⌘S`、原生菜单 `"toggle-sidebar"`。
- 防挤压动画：外层 `<aside>` 在 `w-[224px] border-r border-line` 与 `w-0 border-r-0` 间过渡；内层固定 `w-[224px]` 同步 `opacity-0 -translate-x-3 pointer-events-none`。

---

## 5. Elevation & Materials · Depth & Dynamic Blur（层级深度、动态磨砂材质与滚入架构）

### 5.1 阴影阶梯（Sub-pixel Hairline Elevation）

| CSS Token | 浅色 Light | 深色 Dark | 适用层级 |
| --- | --- | --- | --- |
| `--shadow-1` | `0 0 0 0.5px rgba(23,23,23,0.10), 0 1px 2px rgba(23,23,23,0.05)` | `0 0 0 0.5px rgba(255,255,255,0.10), 0 1px 2px rgba(0,0,0,0.45)` | 按钮、输入框、静态微浮起控件 |
| `--shadow-glass-float` | `0 12px 32px rgba(0,0,0,0.11), 0 0 0 1px rgba(23,23,23,0.09), inset 0 1px 0 var(--glass-highlight)` | `0 16px 40px rgba(0,0,0,0.56), 0 0 0 1px rgba(255,255,255,0.12), inset 0 1px 0 var(--glass-highlight)` | `ApplyDock`、`DropdownMenu`、`InfoPopover`、`ToastHost` 磨砂浮层（带 `1px` 顶部内高光） |
| `--shadow-pop` | `0 20px 56px rgba(0,0,0,0.16), 0 0 0 0.5px rgba(23,23,23,0.12)` | `0 24px 64px rgba(0,0,0,0.68), 0 0 0 0.5px rgba(255,255,255,0.14)` | `ModalDialog`、`SettingsModal`、`CommandPalette`、`Sheet` |
| `--veil-bg` / `--veil-soft` | `rgba(0,0,0,0.38)` / `rgba(0,0,0,0.22)` | `rgba(0,0,0,0.56)` / `rgba(0,0,0,0.38)` | 弹层深遮罩（配 `backdrop-blur-[6px]`）与抽屉/移动端轻遮罩（配 `backdrop-blur-[4px]`） |

### 5.2 三档动态磨砂材质（`base.css` `@utility`）

纯中性纸白 / 暖炭半透明，零蓝紫染色，同时输出 `-webkit-backdrop-filter` 与标准 `backdrop-filter`（兼容 macOS 13.3+ WKWebView / Safari 16.4+）：

| 工具类 | 模糊与饱和度参数 | 搭配表面 Token | 适用组件 |
| --- | --- | --- | --- |
| **`fc-glass-bar`** | `blur(16px) saturate(165%)` | `bg-glass-header` / `bg-glass-side` / `bg-warn-weak/85` | 吸顶 `PageHeader`、`ReadOnlyBanner`、`Sidebar` 吸顶顶栏与吸底工具栏 |
| **`fc-glass-float`** | `blur(20px) saturate(180%)` | `bg-glass-raised` / `bg-glass-pop` + `shadow-glass-float` | `ApplyDock`、`DropdownMenu`、`InfoPopover`、`ToastHost` |
| **`fc-glass-modal`** | `blur(24px) saturate(185%)` | `bg-glass-panel` / `bg-glass-side` + `shadow-pop` | `ModalDialog`、`SettingsModal`、`CommandPalette`、`Sheet`、窄屏侧栏抽屉 |

### 5.3 滚入折射架构（Scroll-Under Architecture）

为了让吸顶 `PageHeader` 与 `Sidebar` 顶/底栏的动态模糊真正折射页面内容，**禁止将 `<PageHeader />` 放在滚动容器之外**：
1. **`PageHeader.tsx`**：外层统一 `<div className="sticky top-0 z-20 shrink-0">` 包裹 `52px` `<header className="... bg-glass-header fc-glass-bar">` 与 `<ReadOnlyBanner />`。
2. **全部 5 个页面容器**：采用 `relative min-h-0 flex-1 overflow-y-auto overflow-x-hidden fc-scroll-pane`（`.fc-scroll-pane` 固定 `scrollbar-gutter: stable` 防滚动条引起水平位移），包裹 `<PageHeader />` 与正文容器，切页与切换项目不卸载重挂正文、不叠加入场动画，保证即点即现。
3. **侧栏滚入**：`Sidebar` 内层 `224px` 列启用滚动，顶栏 `sticky top-0 z-10 bg-glass-side fc-glass-bar`、底栏 `sticky bottom-0 z-10 bg-glass-side fc-glass-bar`。
4. **减弱透明度无障碍降级（`base.css`）**：`@media (prefers-reduced-transparency: reduce)` 自动将 `--glass-*` 映射回实色 `--win` / `--side` / `--raised` / `--pop-bg` 并清除 `backdrop-filter`。

---

## 6. Shapes & Iconography（圆角嵌套与单色线性图标规范）

### 6.1 同心圆角标尺

- `--radius-sm: 6px`（`rounded-sm`）：按钮、输入框、`SearchInput`、侧栏行、下拉菜单项、紧凑嵌套提示卡（`NoticeRow density="compact"`）。
- `--radius-md: 10px`（`rounded-md`）：`CardBox`、`BudgetStrip`、`NoticeRow density="default"`、`ApplyDock`、下拉浮层、冲突卡。
- `--radius-lg: 14px`（`rounded-lg`）：`ModalDialog`、`SettingsModal`、`CommandPalette`、欢迎主卡。
- `9999px`（`rounded-full`）：状态点、`Pill`、`SegmentedFilter`、`Switch`、`ToastHost`。

### 6.2 单色线性图标规范（`Icons.tsx`）

- 风格：`fill="none"`、`stroke="currentColor"`、`strokeLinecap="round"`、`strokeLinejoin="round"`，**全站零系统 Emoji**。
- 统一视觉线宽：`viewBox="0 0 16 16"` 使用 `strokeWidth={1.45}`；`viewBox="0 0 24 24"`（Lucide 路径）使用 `strokeWidth={2.1}`。
- 尺寸档位：`sm = 13px`、`md = 15px`、`lg = 17px`。
- 关键语义图标：
  - `SettingsIcon`：标准 6 齿 Lucide 齿轮（`data-icon="settings-gear"`），绝不使用辐射太阳线。
  - `PanelLeftCloseIcon` / `PanelLeftOpenIcon`：桌面侧栏收放。
  - `FolderPlusIcon`：侧栏「最近发现」行尾极简接入按钮（`h-[22px] w-[22px]` 无边框图标，绝不堆叠文字胶囊 `接入`）。
  - `InfoIcon` / `AlertTriangleIcon` / `AlertCircleIcon` / `CheckCircleIcon`：四态提示卡专属单色图标。

---

## 7. Components · Component Stylings（核心组件规范）

### 7.1 `Button`（`components/ui/Button.tsx`）

- 变体：`primary`（`bg-cta text-on-cta border-cta`，每屏唯一）、`default`（`bg-raised border-line-2 shadow-1`）、`danger`（`bg-raised border-danger-border text-danger`）、`quiet`（透明悬停）、`activeIcon`（`bg-accent-weak border-accent-line text-accent`）。
- 高度标尺：`default` `h-[28px] px-[11px] text-[12.5px]`、`icon` `h-[28px] w-[28px]`、`sm` `h-[26px] px-[9px] text-[12px]`、`iconSm` `h-[26px] w-[26px]`。
- 交互反馈：仅做轻盈 `transition-colors duration-fast ease-out-quart`，按下时换底色（`active:bg-fill-2`，主按钮 `active:bg-cta-2`），不做按压缩放形变。
- 处理中：传 `busy`，按钮禁用、标 `aria-busy`、文字换成进行时（「写入中…」）。不能只变淡。

### 7.2 `NoticeRow` / `Callout` 提示卡（`components/ui/Badge.tsx` — 取代旧版 3px 左彩条）

彻底摒弃会导致圆角斜切锯齿与双色冗余的 `border-l-[3px]` + `StatusDot` 旧样式，统一为 **全周 `1px` 语义细描边 + 轻透语义底面 + 顶部对齐单色语义图标**：

| 语义 `tone` | 容器表面与描边 | 默认态图标徽章（`20×20px rounded-[5px]`） | 图标 |
| --- | --- | --- | --- |
| `info` | `border-info-border/75 bg-info-weak/55 dark:bg-info-weak/45` | `bg-info-weak text-info ring-1 ring-inset ring-info-border/60` | `InfoIcon` |
| `warn` | `border-warn-border/75 bg-warn-weak/55 dark:bg-warn-weak/45` | `bg-warn-weak text-warn ring-1 ring-inset ring-warn-border/60` | `AlertTriangleIcon` |
| `danger` | `border-danger-border/75 bg-danger-weak/55 dark:bg-danger-weak/45` | `bg-danger-weak text-danger ring-1 ring-inset ring-danger-border/60` | `AlertCircleIcon` |
| `ok` | `border-ok-border/75 bg-ok-weak/55 dark:bg-ok-weak/45` | `bg-ok-weak text-ok ring-1 ring-inset ring-ok-border/60` | `CheckCircleIcon` |

- `density="default"`（默认）：`rounded-md px-3 py-2.5 gap-2.5 text-[12.5px] leading-[1.5]` + `20×20px` 图标徽章；操作按钮 `shrink-0 self-center`。
- `density="compact"`（用于 `ApplyDock` 内嵌警告/冲突等紧凑场景）：`rounded-sm px-2.5 py-[7px] gap-2 text-[12px] leading-[1.45]` + 裸 `14px` 语义色图标。
- 同名冲突聚合卡（`ProjectPage`）：同步取消 `border-l-[2.5px]`，采用 `rounded-md border border-{ok,warn}-border/80 bg-{ok,warn}-weak/30 dark:bg-{ok,warn}-weak/25`。

### 7.3 紧凑 `SearchInput`（`components/ui/SearchInput.tsx`）

- 尺寸：锁定 **`h-[28px] w-[184px]`**（顶栏窄屏槽 `max-[1024px]:w-[156px]`；弹层内可传 `w-full`；独立工具栏可选 `expandOnFocus` 聚焦扩至 `w-[224px]`）。
- 视觉：`rounded-sm border border-line-2 bg-sunken/70`；悬停 `hover:border-tx-4`；聚焦 `focus-within:border-accent focus-within:bg-win focus-within:ring-2 focus-within:ring-accent-line`；`12.5px` 放大镜图标 `left-2`；`12px` 文本 `pl-[26px]`；`18×18px` 清空按钮 `right-1`。
- 键盘：聚焦按 `Esc` 非空时清空并阻止冒泡，空时失焦。
- 固定位置：挂载于 `PageHeader` 的 `searchSlot`（`ProjectPage`、`InboxPage`、`SharedPage`、`TimeMachinePage`）及 `AddAssetModal` 顶部。

### 7.4 `AgentDropdown`（`components/ui/DropdownMenu.tsx`）

- 触发器：`h-[28px] w-[140px] justify-between px-2.5 text-[12px]`（固定宽度确保切换 Claude Code / Codex / Antigravity 均 0px 偏移且不挤压邻接控件）。
- 浮层：`bg-glass-raised fc-glass-float shadow-glass-float`，即时显隐无退场阻塞。

### 7.5 `Tabs` & `SegmentedFilter`（`components/ui/Tabs.tsx`）

- `UnderlineTabsList` / `UnderlineTabTrigger`：纯 CSS 伪元素 `2px` 石青绿底线，零 JS 布局测量与 `ResizeObserver`/`MutationObserver` 开销；`TabsContent` 即时切换。
- `SegmentedFilter`：纯 CSS `bg-fill-2` 选中态胶囊，用于 `ProjectPage` 与 `TimeMachinePage` 分段筛选器。

### 7.6 `Switch`、`ApplyDock`、`Dialog`、`Sheet`、`InfoPopover`、`ToastHost`

- **`Switch`**：轨道与滑块仅保留轻量 `duration-fast ease-out-quart` 切换（无按压宽幅拉伸）；关闭态 `bg-raised dark:bg-tx-1` 保证深色高对比。
- **`ApplyDock`**：`bg-glass-raised fc-glass-float shadow-glass-float`，最高 `calc(100vh - 68px)`，警告和明细在内部滚动，操作按钮始终可见，页面底部留白等于它的实际高度；内部提示使用 `<NoticeRow density="compact">`，变更明细即时条件展开/收起，不在磨砂条上叠加入场位移。
- **`ModalDialog` & `Sheet`**：遮罩 `backdrop-blur-[6px]` / `backdrop-blur-[4px]`，面板 `bg-glass-panel fc-glass-modal`，即开即关，避免在 WKWebView `backdrop-filter` 上逐帧合成缩放/滑动/模糊动画造成卡顿。
- **`InfoPopover` & `ToastHost`**：高对比暗磨砂 `bg-glass-pop fc-glass-float shadow-glass-float`，即时显隐。成功提示 8 秒收起、换页即清；失败提示留到用户关掉（见 7.8）。

### 7.7 四种状态：读取中、失败、空、有内容

每个读内核数据的区域都用 `QueryState`，按固定顺序判断：**有数据就显示数据 → 读取中 → 失败 → 空**。没读完或读失败时，绝不显示「没有」「很干净」「全部处理完了」，也不写 `0`。

| 状态 | 显示 | 不许 |
| --- | --- | --- |
| 读取中 | 400ms 内留白并标 `aria-busy`，之后写正在做什么（「正在扫描本机…」） | 骨架屏、整页空白、先显示空态 |
| 失败 | 哪一步失败、内核给的原因、「重试」 | 只写「出错了」、落到空态或欢迎页 |
| 已有数据但刷新失败 | 照常显示旧数据，顶部一条 `NoticeRow tone="warn"` 写明是上次的结果，带「重试」 | 清空已有内容 |
| 空 | `EmptyState`：一句结论，最多一个动作 | 两个以上动作、安抚性的话 |
| 筛选后为空 | 写明筛的是什么，动作是「清除筛选」 | 给「新建」 |

计数未知时不显示数字；读取失败时显示「—」并在 `title` 写原因。

### 7.8 写入反馈

- **先列清单再写入**：任何写用户文件的主按钮，按之前必须已经列出内核计划里的全部路径。清单只来自内核，计算中写「正在计算会改哪些文件」，不许用界面自己拼的假清单占位。
- **汇总行**：清单上方一行 `新增 1 · 修改 3 · 删除 0`，按路径去重。
- **失败留在原处**：弹窗里的失败显示在弹窗底部（`ModalDialog` 的 `error`），弹窗不关；弹窗外的失败用 `showError`，不自动消失、换页不清、`role="alert"`，能重试就给「重试」。文案写失败的对象、磁盘现在的样子、下一步。
- **成功**：提示条写做了什么和快照号，带「撤销」。鼠标停在上面时不计时。

### 7.9 键盘与焦点

- `⌘↩` 触发当前弹窗的主按钮，和点击走同一个函数，禁用或处理中时不触发。没有弹窗时提交待写入条。不绑裸 `↩`。
- `⌘F` 聚焦当前页顶栏的搜索框。`⌘K` 面板用 `↑↓` 选择、`↩` 执行。
- 列表整行可点，`↑↓` 移动、`↩` 打开；行内按钮和开关不触发整行。选中用整行底色 `bg-fill-1`，键盘焦点另有焦点环。
- 弹窗打开时焦点落在弹窗容器，不落在关闭按钮；关闭后回到打开它的元素。处理完一项不自动跳到下一项。
- 光标一律箭头，输入框除外。路径、命令、报错可以选中复制。

### 7.10 目标工具标识

目标工具用自画的通用图标加名称，不用各家的标志，也不用近似的形状和品牌色。名称是主要识别，图标不单独出现。

---

## 8. Motion · Motion & Instant Responsiveness（即时响应优先、6 个基础 `fc-*` 白名单与减弱动效降级）

核心原则：**响应速度绝对优先于装饰动效**（2026-12-14 人定取消 Wave 3 新增动效）。在 macOS WKWebView 中，对带有 `backdrop-filter` 磨砂材质的浮层/顶栏叠加位移、缩放、`filter: blur()` 或错峰列表动画会触发高频离屏重绘导致明显卡顿；因此默认坚持**即时显隐 + 轻量色彩过渡**，仅保留侧栏折叠、开关拨动、预算条比例与加载旋转等必需状态反馈，并 100% 尊重 `prefers-reduced-motion: reduce`。

### 8.1 缓动与时长 Token（`tokens.css` & `base.css`）

```css
--ease-out-quart: cubic-bezier(0.22, 1, 0.36, 1);  /* 悬停变色、开关滑块、侧栏折叠 */
--ease-out-expo:  cubic-bezier(0.16, 1, 0.3, 1);   /* 预留减速曲线 */
--ease-in-out:    cubic-bezier(0.4, 0, 0.2, 1);    /* 原位进度条与状态切换 */
--ease-exit:      cubic-bezier(0.4, 0, 1, 1);      /* 预留退场曲线 */

--dur-instant: 90ms;   /* 别名 --dur-press  */
--dur-fast:    150ms;  /* 别名 --dur-micro  — 悬停、焦点环、开关、图标变色 */
--dur-base:    210ms;  /* 别名 --dur-ui     — 侧栏折叠、预算条比例 */
--dur-slow:    280ms;  /* 别名 --dur-layout — 窄屏抽屉 */
```

### 8.2 获批 6 个基础 `fc-*` Keyframe 白名单（`base.css` & `designGuard.test.ts`）

继续严禁 Tailwind 默认 `animate-spin`、`animate-bounce`、`animate-pulse`、`animate-ping`，仅放行 `animate-none` 与以下 6 个基础受控类名（当前生产界面仅 `RefreshIcon` 加载态主动使用 `animate-fc-spin`）：

| 动画类名 | 轨迹 | 时长与曲线 | 说明 |
| --- | --- | --- | --- |
| `animate-fc-fade-in` | `opacity: 0 → 1` | `160ms ease-out-quart both` | 预留基础淡入（不加在高频弹层/搜索按钮上） |
| `animate-fc-fade-up` | `opacity: 0, Y(6px) → 1, 0` | `200ms ease-out-quart both` | 预留基础微上浮 |
| `animate-fc-scale-in` | `opacity: 0, scale(0.965) Y(4px) → 1, 1, 0` | `210ms ease-out-expo both` | 预留基础缩放（严禁含 `filter: blur()`） |
| `animate-fc-slide-in-right` | `opacity: 0, X(28px) → 1, 0` | `250ms ease-out-expo both` | 预留基础右侧滑入 |
| `animate-fc-slide-up` | `opacity: 0, Y(16px) → 1, 0` | `220ms ease-out-expo both` | 预留基础底部上浮 |
| `animate-fc-spin` | `rotate(0deg → 360deg)` | `800ms linear infinite` | 仅限「重新扫描 / 检查更新」加载中的 `RefreshIcon` |

- **减弱动效降级**：`@media (prefers-reduced-motion: reduce)` 置于非 `@layer` 顶层（天然覆盖 `@layer components` 与 `@layer utilities`），将全部 `--dur-*` 置 `0ms`，并对 `*` 施加 `animation-delay: 0ms; animation-duration: 0.01ms; animation-iteration-count: 1; transition-duration: 0.01ms; scroll-behavior: auto;`。

---

## 9. Do's and Don'ts · Guardrails & Automated Verification（AI 写作正反约束与自动化守卫清单）

### 9.1 Do's & Don'ts（面向人与 AI 代理）

- **DO**：所有颜色与阴影仅定义在 `tokens.css` 的 3 段对称声明中，并通过 `base.css` `@theme inline` 暴露为语义类。
- **DO**：所有页面采用滚动容器（`fc-scroll-pane`）包住吸顶 `PageHeader`（`bg-glass-header fc-glass-bar`）结构，将 `AgentDropdown` 放 `agentSlot`、`SearchInput` 放 `searchSlot`。
- **DO**：提示信息一律使用 `<NoticeRow tone="..." density="default|compact">`（或别名 `<Callout>`），用全周 `1px` 细描边 + 轻底面 + 语义图标表达轻重。
- **DO**：页签与分段筛选复用零 JS 布局测量的 `UnderlineTabsList` / `SegmentedFilter`，保持即点即现。
- **DON'T**：严禁引入任何色相 `210°–345°`（尤其 `235°–315°` 紫/靛蓝/薰衣草，`S > 15%`）的颜色或冷蓝灰中性色。
- **DON'T**：严禁恢复 `border-l-[3px]` / `border-l-[2.5px]` 左侧厚彩条或彩条 + 彩色圆点双重编码。
- **DON'T**：严禁在切页正文、列表卡片或 `backdrop-filter` 磨砂浮层上叠加错峰入场、退场延时、`filter: blur()` 关键帧或基于 `ResizeObserver` 的指示条滑移动画导致交互卡顿。
- **DON'T**：严禁给 `PageHeader` 加位移动画或将 `AgentDropdown` 放回左侧标题流导致跨页跳动。
- **DON'T**：严禁单屏出现多个 `Button variant="primary"`、严禁在 Tauri Overlay 红绿灯禁区（`x: 0..78px, y: 0..52px`）放任何元素、严禁使用系统 Emoji 或工程黑话。

### 9.2 自动化守卫（`pnpm check` 强检阻断）

以下红线由 [tokens.test.ts](apps/desktop/src/styles/tokens.test.ts) 与 [designGuard.test.ts](apps/desktop/src/styles/designGuard.test.ts) 自动校验：
1. **零紫红线（Zero-Purple Guard）**：解析 `tokens.css` 全部 `#hex` 与 `rgb()/rgba()`，断言零 `210° <= H <= 345° && S > 15%` 色值。
2. **4 象限对称守卫**：断言浅色、显式深色、系统跟随深色完整覆盖全部已登记 Token 且深色两段逐项一致；断言 `DESIGN.md` 与 `--cta` / 浅深 `--accent` 保持同步。
3. **零 `.module.css` 与零硬编码色值**：除 `tokens.css` 外，全目录 `.css` / `.ts` / `.tsx` 禁止 `#hex`、`rgb()`、`rgba()`。
4. **正向白名单守卫**：`base.css` 清空 `--color-*: initial` 与 `--animate-*: initial`；拦截 Tailwind 默认调色板（`bg-blue-500` 等）、任意色绕过（`bg-[red]`、`bg-(--unknown)`）、越权时长（`duration-700`）与未前缀化动画（`animate-spin`、`animate-pulse`、`animate-bounce`）。
5. **零黑话与零系统 Emoji 守卫**：持续拦截「物化」「收编」「纳管」「已漂移」「L1/L2/L3」等内部黑话与系统 Emoji。
