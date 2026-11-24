# 展卷（`zhanjuan`）本地画布插件与 Tailwind CSS v4 迁移方案

- **状态**：已定稿，待新开会话按批实施（对应 `docs/BACKLOG.md` `W-38`～`W-41`）
- **定稿日期**：2026-11-24
- **审查记录**：方案 v1 经本机 Codex（`gpt-6.2-astra`，`max` 思考 + `fast` 模式，只读）红队审查，在方寸与 Habitat 上实测发现 8 项 P0/P1/P2 反例后重评估收敛为本 v2.1 方案。

---

## 1. 背景与目标

### 1.1 本质问题诊断

把方寸演进记录与本仓库代码拉通对照后，旧「Claude Artifact + `prototype/*.dc.html`」流程存在三个结构性死结，单纯替换成外部画布工具无法根治：

1. **双真相源必然漂移**：`prototype/*.dc.html` 与 `apps/desktop/src/` 各自维护一套前端实现。2026-11-23～24 桌面端连续完成术语精修（「收录」）、设计系统升级、零回弹分级动效与项目页双层上下文地图重构后，瞬间积压了 `P-14`～`P-21` 八条纯补账任务；同时 `apps/desktop/src/styles/tokens.test.ts` 将 `tokens.css` 逐项锁死在陈旧的 `DesignSystem.dc.html`，迫使语义派生变量与动效时长标尺绕道塞进 `apps/desktop/src/styles/base.css`。
2. **平台锁死与私有运行时残缺**：Claude Artifact 强依赖 Claude 专属工具与发布校验，Gemini 与 Codex 无法编辑或同步；且 `.dc.html` 模板运行时在悬停 `setState` 重建 DOM、弹层 `overflow` 裁切、全局键盘监听等方面存在固有缺陷，无法承载真实分级动效与键盘漫游。
3. **视觉判官错位**：`apps/desktop/scripts/screens.mjs` 的 `--compare` 拿真实应用去比陈旧原型，画布一滞后判官即失效；而 `.harness/oracles.json` 中真正需要的「人验收过的界面不退化」回归基线长期空缺（`grade: "无"`）。

### 1.2 核心目标

1. 在独立仓库 `/Users/luyao/Project/Zhanjuan` 独立开发一个独立于 Agent 平台（Gemini / Claude Code / Codex 通用）、可作为插件接入 `self-harness` 的本地审片与原型画布工具——**展卷（`zhanjuan`）**，保留「人看画布提意见、Agent 改代码」的丝滑闭环，并保持方寸仓库对其**零硬路径、零构建阻塞**的按需引用。
2. **先换判官、再删旧目录**：建立真断言 Playwright 交互冒烟与由人批准的 6 页视觉金基线后，退役方寸 `prototype/` 与旧预览器链路，关闭 `P-14`～`P-21` 补账。
3. 在金基线与 5 道前置门禁护航下，将 `apps/desktop/src/` 现存全部 17 个 `.module.css`（共 6,434 行）集中一轮全量迁移至 **Tailwind CSS v4**，最终以零 `.module.css` 收尾。

---

## 2. 已拍板的 6 项最终决策（2026-11-24，2026-11-25 确认双仓拆分）

| 决策项 | 最终拍板 | 关键边界与说明 |
| --- | --- | --- |
| **1. 命名与定位** | **展卷（`zhanjuan`），独立仓库 `/Users/luyao/Project/Zhanjuan`** | 独立项目与 GitHub/npm 包 `zhanjuan`，天然第 1 档物理隔离，不污染方寸依赖树与 Git 历史；满足 Agent Skills 规范（`^[a-z0-9-]+$`，1–64 字符，名称与父目录一致），供各项目将 skill 目录软链/安装至 `.claude/skills/zhanjuan` 与 `.agents/skills/zhanjuan`。方寸严禁硬编码本机路径（联调用 `pnpm link --global` 或 `ZHANJUAN_BIN`，正式锁 Tag/npm 版本），未安装展卷时方寸 `pnpm check` 与 CI 仍全绿。 |
| **2. 默认运行载体** | **日常默认浏览器（Chrome 系）直开** | 不强迫弹出 Playwright 独立窗口。默认通过本地同源反向代理 + 开发期编译注入 `data-source` 语义拾取（零弹窗）；需要冻结瞬态气泡/菜单或抓取真实像素裁图时，利用 Chrome 原生 `getDisplayMedia({ preferCurrentTab: true })`（单会话一次授权，之后 16ms 静默截帧），未授权或换用 Safari 时平滑退回纯语义批注 + `⌘V` 贴图。Playwright 退居幕后专职跑 CI 真断言冒烟与本机基线截图回归。 |
| **3. 批注拾取层** | **自研极轻实现（参考 React Grab 设计）** | 借鉴 MIT 开源 React Grab 的极简元素高亮与拾取手感，结合编译期 `data-source` 标记、单一 HTTP/SSE 本地写服务与 7 工具 stdio MCP，零非标准开源许可风险（不引入 PolyForm Shield 依赖）。 |
| **4. 套装页（`Bundles`）处置** | **批准图留档 + 6 页基线** | `apps/desktop/src/pages/bundles/BundlesPage.tsx` 目前仅渲染占位提示「这一页还没有实现」。退役 `prototype/` 前先将 `prototype/project/Bundles.dc.html` 最后批准的静态渲染图与核心设计摘要留档到 `docs/references/bundles-approved.png`；v0.1 视觉基线只覆盖已实现的 6 个页面。 |
| **5. Tailwind v4 与 macOS 下限** | **完整引入（含 Preflight）+ macOS 13.3+** | 完整导入 Tailwind v4（含 Preflight），将 `base.css` 规则迁入 `@layer base`；Tauri `bundle.macOS.minimumSystemVersion` 锁为 `"13.3"`（对应 WKWebView 16.4+）；`apps/desktop/vite.config.ts` 对齐 Safari 16.4+；Homebrew cask 模板设 `depends_on macos: ">= :ventura"` 并在 `caveats` 显式写明要求 macOS 13.3+。 |
| **6. 批注与裁图的 Git 边界** | **工作树隔离、Git 忽略** | 日常批注线程与局部裁图全落在 `.gitignore` 的 `.harness/.local/zhanjuan/`，绝不弄脏 `git status` 与 PR；仅获人显式批准的设计/提案证据才收入仓库。 |

---

## 3. Codex 红队审查 8 项发现与 v2.1 纠偏对照表

以下反例均由 Codex（`gpt-6.2-astra`）读取方寸与 Habitat 真实代码并做四组只读实验后发现，后续实现**禁止退回 v1 写法**：

| 级别 | v1 假设在哪里翻车 | 仓库源码 / 实测反证 | v2.1 修正方案 |
| --- | --- | --- | --- |
| **P0** | 「全量拍金基线 + 删 `prototype/`」会把占位页当基线、丢失套装页设计 | `BundlesPage.tsx` 仅渲染 `PagePlaceholder`，而 `Bundles.dc.html` 存着 3 个套装、组成与变更计划设计；`tokens.test.ts` 加载期直接读 `DesignSystem.dc.html`。 | 先将 `Bundles.dc.html` 批准图留档 `docs/references/bundles-approved.png`；重写 `tokens.test.ts` 读获批墨格清单；v0.1 金基线只拍已实现 6 页。 |
| **P0** | 现有 `scenes.mjs` 可直接替换 CI 视觉检查 | 对禁用按钮调用 `runStep` 时 `el.click()` 0 次触发仍返回代表成功的 `null`；`screens.mjs` 找不到目标仅打日志且退出码仍为 0；`scenes.mjs` 本身不启浏览器。 | CI 真断言冒烟改用 Playwright 真实 `locator.click()`（遵循可点击性检查）+ 键盘交互 + 终态 DOM/ARIA 断言；缺场景、点错元素、断言失败一律非 0 退出。 |
| **P0** | 靠覆盖透明罩 / 暂停 CSS 动画按 `F` 冻结瞬态气泡 | `InfoTip.tsx` 在 `onMouseLeave`/`onBlur` 清除悬浮态，`usePresence.ts` 用 JS 定时器卸载 DOM；盖罩、抢焦点、停 CSS 动画均保不住那一瞬间，普通网页亦无静默读 iframe 像素 PNG 的 API。 | 默认浏览器模式下，Chrome 系通过同会话一次授权的 `preferCurrentTab` 截取当前真实会话视频帧定格并落钉裁图；未授权时明确退回纯语义批注（+ `⌘V` 贴图），不做虚假冻结。 |
| **P1** | React 19 运行时 Fiber 可直接取源码文件与行号 | 实测仓库安装的 React `19.3.1`：`jsxDEV` 不再生成 `_debugSource`/`_source`，生产态无 debug stack；且 `PageToolbar.tsx` 使用 Portal 将页面按钮挂进外壳工具栏，顺 DOM 爬父级会归错组件。 | 放弃依赖私有 Fiber 源码字段，改用仅在 dev/fixtures 模式启用的极轻 Vite 编译期 JSX 转换，给节点注入 `data-source="File.tsx:line"`（天然穿透 Portal、生产构建 0 字节），与画板/路由/业务项 ID 组成双主键。 |
| **P1** | 「给个 URL 就能 iframe 嵌入」跨项目通用 | 实测 `Habitat` 正式服务同时返回 `X-Frame-Options: DENY` 与 `frame-ancestors 'none'`，同源父页也嵌不进；开发 UI 在 `5173`、API 在 `4173` 且带 Origin/CSRF 校验；方寸误复用 `1420` 普通服务会在浏览器得 `no-shell`。 | 展卷适配器在随机回环端口拉起专用开发服务（方寸强制 `--mode fixtures`，复用前校验健康探针的工作树路径+模式+身份），展卷 Node 服务在 `/` 透明反向代理目标服务、UI 挂 `/__zhanjuan/`，并在本地开发代理层剥离限框头。 |
| **P1** | `C-01` 全局可读且批注直接写 `.harness/canvas-notes.json` | 多工作树并行时各有一条 `C-01`；浏览器/CLI/MCP 并发改同一 JSON 易互相覆盖；未忽略的批注/截图会污染 `git status`，`git add -A` 误带进 PR。 | 显示用短号 `C-01`，底层绑定全局唯一 ID（repo + worktree + git 指纹 + 短 UUID）；全部端走唯一本地 HTTP 写入口带修订号 `rev` 乐观锁；存储落在 `.gitignore` 的 `.harness/.local/zhanjuan/`。 |
| **P1** | `@theme { --color-*: initial }` 加 4 条正则就能锁死墨格与动效 | 实测 Tailwind `4.3.3` 编译：`bg-red-500` 确实消失，但 `bg-[red]`、`[background-color:rebeccapurple]`、`bg-(--unknown)`、`duration-700`、`animate-spin` **全部放行**；现有 `designGuard.test.ts` 也未覆盖 `styles/base.css`。 | 升级 `designGuard.test.ts` 覆盖 `src/` 全目录（含 `styles/base.css`），建立**颜色与动效正向白名单校验**，并将上述 5 个绕过反例直接写入单测红灯用例。 |
| **P2** | 35% 缩放 LOD 卸载 iframe + 仅覆盖 1440/960/860 三档视口 | `ProjectPage` 状态全在内存，卸载重挂必丢选中/页签/折叠/滚动位置；同源多 iframe 共用 `localStorage` 引导条偏好；现有断点漏掉了 `760px` 工具名隐藏、`959/960px` 侧栏边界、`900px` 与活动页容器 `600px`。 | 首版采用「静态总览卡片 + 最多 1 个活体交互页（并排对照最多 2 个），交互中或带未完批注的页固定保活」；真实断点断言覆盖 `760 / 900 / 959 / 960` 与活动页容器 `600px`。 |

---

## 4. 「展卷（`zhanjuan`）」独立架构与 Harness 插件协议

### 4.1 独立仓库结构与双仓解耦边界

展卷作为独立开源项目在 `/Users/luyao/Project/Zhanjuan` 开发（未来发布为独立 GitHub 仓库 / npm 包 `zhanjuan`），自带最小演示宿主 `demo/` 用于独立自测与回归，从第 1 天实现第 1 档物理隔离：

```text
/Users/luyao/Project/Zhanjuan/
├── package.json                  # 导出 CLI bin (zhanjuan) 与子路径 zhanjuan/vite
├── SKILL.md                      # Agent 规范与口令入口（name: zhanjuan）
├── CHANGELOG.md
├── FRICTION.md
├── providers/
│   ├── local-canvas.md           # 默认本地无限画布规程（全 Agent 通用）
│   └── claude-artifact.md        # 可选 Claude Artifact 交接规程（标明 requires: claude-code）
├── bin/
│   └── zhanjuan.mjs              # CLI：open / status / notes / ack / address / resolve / reopen / check
├── server/                       # 零重依赖 Node HTTP + SSE + 同源反代 + 单一写入口（rev 乐观锁）
├── ui/                           # 展卷画布前端（静态总览 / 聚焦活页 / 并排对比 / Proposals / 批注线程）
├── bridge/
│   ├── vite-source-tag.mjs       # 极轻 Vite 开发期插件（导出为 zhanjuan/vite）：注入 data-source="File.tsx:line"
│   └── inspector-bridge.js       # 仅开发期挂载：elementsFromPoint + 语义锚点 + 主题覆盖 + 滚位保活
├── mcp/
│   └── server.mjs                # 零重依赖 stdio MCP Server（7 个完整状态机工具）
└── demo/                         # 展卷自身最小 React/HTML 演示与自测套件（不依赖方寸或 Habitat）
```

**方寸引用与双仓解耦硬边界**：
- **零本机绝对路径入库**：方寸 `package.json`、`.harness/canvas.json`、`vite.config.ts` 等已提交文件严禁出现 `/Users/luyao/Project/Zhanjuan` 或 `file:../../Zhanjuan`。
- **两层引用方式**：本机高频联调期，在 `/Users/luyao/Project/Zhanjuan` 执行 `pnpm link --global`（或设置环境变量 `ZHANJUAN_BIN`），使改动实时反映到方寸；正式接入时通过 GitHub Tag / npm 版本锁版与标准 Skill 接入。
- **不阻塞构建与 CI**：方寸 `apps/desktop/vite.config.ts` 仅在 `mode === "fixtures"` 时动态按需导入 `zhanjuan/vite`（未安装时静默跳过）；方寸 `.harness/config.json` 的 `extra` 挂载状态查询时检测命令不存在即静默跳过；`pnpm zhanjuan` 调用全局或本地安装的 `zhanjuan`（或 `$ZHANJUAN_BIN`）。确保任何开发者或 GitHub Actions CI 在完全未安装展卷时，方寸 `pnpm install --frozen-lockfile`、`pnpm check` 与 `pnpm build` 均 100% 绿灯。
- **Skill 接入**：在宿主机通过 `fangcun` 或常规方式安装后，确保 `.claude/skills/zhanjuan` 与 `.agents/skills/zhanjuan` 指向完整的 `zhanjuan` skill 目录，使脚本与 `providers/` 规程可按相对路径访问。

### 4.2 Provider 能力矩阵（杜绝假多态）

在 `.harness/canvas.json` 中显式声明项目采用的后端与降级策略，不强迫所有后端实现相同的运行时接口：

| Provider ID | 运行条件 | 实际具备的能力（Capabilities） | 定位 |
| --- | --- | --- | --- |
| `local-canvas` | 任意本地环境 + Chrome/现代浏览器（**全 Agent 通用**） | `overview`, `live-interact`, `proposals`, `freeze-frame`, `pin-notes`, `mcp-focus`, `sse-live-sync` | **默认主力后端**：日常活体审图、提案对比、批注引用闭环 |
| `claude-artifact` | `requires: "claude-code"`（仅限带 Artifact 工具的终端/桌面/网页 Claude 会话） | `overview`, `proposals`, `handoff-protocol` | **可选云端后端**：保留为项目 Harness 可选插件；明确标明不履行本地实时批注线程与 `focus_board` 契约 |

### 4.3 宿主机接入清单 `.harness/canvas.json`（协议设计）

任何项目（方寸、Habitat 或其他 Web/桌面前端项目）只需一份 `.harness/canvas.json` 即可挂载展卷：

```json
{
  "version": 1,
  "provider": "local-canvas",
  "fallbackProviders": ["claude-artifact"],
  "devServer": {
    "command": "pnpm --filter @fangcun/desktop exec vite --mode fixtures --host 127.0.0.1 --port {port} --strictPort",
    "reuseProbe": "/__zhanjuan-health",
    "stripFrameHeaders": true,
    "expectedProject": "fangcun",
    "expectedMode": "fixtures"
  },
  "designSystemBoard": {
    "id": "DesignSystem",
    "title": "方寸设计系统",
    "route": "/#/__studio/design-system",
    "readySelector": "[data-studio-ready='design-system']"
  },
  "boards": [
    { "id": "Main", "title": "项目 · 生效上下文", "route": "/#/projects", "readySelector": "[data-page='projects']", "viewports": [1440, 960, 760] },
    { "id": "Checkup", "title": "首次启动 · 体检报告", "route": "/#/checkup", "readySelector": "[data-page='checkup']", "viewports": [1440, 860] },
    { "id": "Library", "title": "资产库 · 资产详情", "route": "/#/library", "readySelector": "[data-page='library']", "viewports": [1440, 860] },
    { "id": "Global", "title": "全局 · 瘦身", "route": "/#/global", "readySelector": "[data-page='global']", "viewports": [1440, 860] },
    { "id": "Activity", "title": "活动 · 时间线与回滚", "route": "/#/activity", "readySelector": "[data-page='activity']", "viewports": [1440, 860] },
    { "id": "Settings", "title": "设置 · 通用", "route": "/#/settings", "readySelector": "[data-page='settings']", "viewports": [1440, 860] }
  ],
  "proposals": {
    "dir": "apps/desktop/src/proposals",
    "routePrefix": "/#/__studio/proposals/"
  },
  "baselines": {
    "dir": "apps/desktop/screens/baselines",
    "approvedReferences": ["docs/references/bundles-approved.png"]
  },
  "notesDir": ".harness/.local/zhanjuan"
}
```

> **安全复用原则**：服务端启动时优先按随机回环端口拉起专用实例；仅当 `reuseProbe` 返回的 `repoRoot`、`worktreePath`、`expectedProject` 与 `expectedMode` 全部精确匹配时才复用，绝不误连正在跑真实内核的 `1420` 窗口。

### 4.4 批注本地存储 Schema（`.harness/.local/zhanjuan/notes.json`）

该目录整体写入 `.gitignore`（工作树隔离，不进 Git），由本地 HTTP 服务端提供**唯一写入口**并使用文档级 `rev` 乐观锁（CLI 与 MCP 全部通过本地 API 写入，拒绝多端并发写冲突）：

```json
{
  "rev": 4,
  "notes": [
    {
      "shortId": "C-01",
      "globalId": "fangcun:main:a1b2c3d:9f41",
      "worktree": "/Users/luyao/Project/Fangcun",
      "gitFingerprint": "89b2467+dirty:ProjectPage.tsx",
      "board": "Main",
      "route": "/#/projects",
      "scene": "Main@drift",
      "viewport": { "width": 1440, "height": 900 },
      "theme": "light",
      "anchor": {
        "dataSource": "apps/desktop/src/pages/project/ContextMap.tsx:137",
        "semanticId": "context-map-unestimated-mcp",
        "ariaLabel": "MCP 2 项未估",
        "cssSelector": "[data-testid='context-map'] button[data-group='mcp-unestimated']",
        "textSnippet": "MCP 2 项未估",
        "bbox": { "x": 412, "y": 148, "w": 116, "h": 32 }
      },
      "intent": "layout",
      "status": "open",
      "cropPath": ".harness/.local/zhanjuan/crops/C-01.png",
      "beforeSnapshotPath": ".harness/.local/zhanjuan/crops/C-01-before.png",
      "thread": [
        {
          "author": "human",
          "at": "2026-11-24T23:40:00+08:00",
          "body": "这里虚点块右侧和水位轨末端没有对齐，往右贴齐卡片边缘。",
          "attachments": []
        }
      ]
    }
  ]
}
```

---

## 5. 人 ↔ 画布 ↔ Agent 丝滑交互规范

### 5.1 渲染架构与状态保活

- **静态总览 + 1～2 活体聚焦**：
  - `Live` 总览分页默认以高清静态快照卡片铺开「方寸设计系统 + 6 个现行页面 + 套装页批准参考图（只读参考卡）」，拖拽缩放稳定 60fps、内存占用极低；
  - 点击或双击任意画板激活**真交互活页**（默认最多同时保活 **1 个活页**；开启双页/浅深色/宽窄屏对照时保活 **2 个活页**），正在交互或挂有未处理批注的画板优先固定保活；
  - 展卷服务通过本地同源反向代理挂载被测服务，确保内部 `iframe` 与外层画布同源且剥离 `X-Frame-Options` / `frame-ancestors`；不同对照画板（如浅/深色同时打开）通过独立查询参数隔离引导条等 `localStorage` 偏好键前缀，防止互相污染。

### 5.2 键盘归属与中文输入法兼容

1. **焦点与 `Esc` 归属**：聚焦进活体画板交互时，第一次按 `Esc` 永远先交给产品内部处理（关闭 `CommandPalette`、弹窗、气泡并正确触发 `useDialogFocus` 焦点归还）。
2. **明确返回画布**：设专用快捷键 `⌘.`（及画板顶栏常驻「返回总览」按钮）随时退回无限画布总览，不与产品内 `Esc` 抢事件。
3. **输入与组词静音**：当焦点在任意输入框、批注文本框，或处于中文输入法组词态（`event.isComposing === true` 或 `keyCode === 229`）时，所有单字母画布快捷键（`V / C / R / F / B`）强制静音。

### 5.3 拾取手感、瞬态冻结与真像素裁图

- **参考 React Grab 的轻快拾取**：按 `C` 切到批注态，或交互中按住 **`⌥ + 点击`** 瞬发拾取。外层将指针坐标换算到子页面视口，由子页内 `inspector-bridge.js` 执行 `document.elementsFromPoint` 并读取编译期 `data-source` 与语义标识（`aria-label`、`data-testid`、文本摘要），在画布顶层精准绘制黛蓝高亮框与 `<组件/File.tsx:line>` 悬浮角标。支持单击落钉、拖拽框选（`R`）、`⌘V` 直接贴入剪贴板截图。
- **`F` 键真帧冻结（Chrome 系原生能力）**：
  - 点击顶部「启用真截帧」或首次按 `F` 时，调用 Chrome 原生 `navigator.mediaDevices.getDisplayMedia({ preferCurrentTab: true })` 请求当前标签页共享（单会话仅弹一次系统小条，之后静默）；
  - 每次按 `F` 直接从活跃视频轨取回**当前真实浏览器像素帧**（16ms 内完成），瞬间将画板定格为该帧图片——无论是悬停才出现的 `InfoTip` 气泡、下拉菜单，还是动效过渡中途，都不会因鼠标离开或 `onBlur` 消失；随后直接在定格帧上落钉或拖拽框选，自动按 DPR 裁剪真实 PNG 存入 `.harness/.local/zhanjuan/crops/`；
  - 若会话未授权帧捕获或使用 Safari，画布明确提示为「语义批注模式（无自动裁图，支持 `⌘V` 贴图）」，绝不伪造截图。

### 5.4 「复制给 Agent」、MCP 与双向闭环

1. **单一主动作按钮「复制给 Agent」**：点一次即复制结构化便携上下文包（对任何对话框里的 Gemini / Claude Code / Codex 均即粘即用）：
   ```text
   @zhanjuan:C-01 [fangcun / main @ 89b2467+dirty]
   画板: Main (/#/projects · 1440×900 · light)
   目标: apps/desktop/src/pages/project/ContextMap.tsx:137 | "MCP 2 项未估" (`[data-testid='context-map'] ...`)
   意见: 这里虚点块右侧和水位轨末端没有对齐，往右贴齐卡片边缘。
   截图: .harness/.local/zhanjuan/crops/C-01.png
   ```
2. **三层渐进接入 Agent**：
   - **L0（零配置通用）**：粘入上面引用芯片，或口语说「处理画布批注 C-01」；Agent 依据 `zhanjuan/SKILL.md` 查询队列与语义锚点定位修改。
   - **L1（CLI）**：`pnpm zhanjuan notes list|show|ack|address|resolve|reopen`。
   - **L2（stdio MCP Server，`zhanjuan/mcp/server.mjs`）**：提供 7 个完整状态机工具：`list_notes`、`get_note`、`ack_note`、`address_note`、`resolve_note`、`reopen_note`、`focus_board`（含可选按语义步骤重放场景）。
3. **状态流转与 `B` 键对照**：
   - 状态机：`open`（橙）→ `working`（蓝脉冲，`ack`）→ `addressed`（绿，`address`，附改动文件摘要、git 指纹与复验结果）→ `resolved`（归档）或人在同气泡追评打回 `open`（`reopen`）。
   - Agent 通过 API/MCP 写回 `address_note` 后，服务端经 SSE 实时点亮图钉气泡，Vite HMR 热刷活页画面；**按住 `B` 键**在场景、视口、主题与裁切坐标完全一致时叠回改前局部快照做闪烁对比，若元素已移位或被移除则自动改为**左右并排对比**。

### 5.5 `Proposals`（方案提案）沙箱与对照冻结规程

- 临时探索草稿放进 `apps/desktop/src/proposals/<topic>/`，在展卷「方案提案（`Proposals`）」分页自动与现行页面并排展现（如 A/B/C 多套布局对比）。
- **对照冻结规程**：进入提案评审时，展卷将现行对照侧锁定为静态快照，防止修改共享底层组件时一次 Vite HMR 同时改掉对照两边导致失去基准；
- 拍板合并进正式页面后删除草稿源码目录，仅将人批准的画面、决策摘要与对应 commit 记入 `docs/DECISIONS.md` 与基线目录。

---

## 6. 方寸宿主集成与旧原型退役规范

### 6.1 方寸开发期 Studio 挂载（零生产泄漏）

1. **条件动态路由**：在 `apps/desktop/src/app/router.tsx` 中仅当 `import.meta.env.MODE === "fixtures"` 时动态注册 Studio 路由，生产 `pnpm build:web` 与 Tauri `dmg` 包内不包含 Studio 页面、`proposals/` 与 `inspector-bridge.js`：
   - `/__studio/design-system`：活体「墨格 / 方寸 2」设计系统长画板（导入真实 `tokens.css`、四级文字、状态圆点、四格阶梯 `ScopeTicks`、统一控件、`DecisionCard`、`ContextMap`、分级零回弹动效交互样张）。
   - `/__studio/proposals/*`：通过 `import.meta.glob("../proposals/**/index.tsx")` 自动发现探索草稿。
2. **开发期 `data-source` 按需注入与安全守卫**：`apps/desktop/vite.config.ts` 仅在 `command === "serve"` 且 `mode === "fixtures"` 时动态按需导入 `zhanjuan/vite`（未安装时静默跳过，零报错）；严格保持 `apps/desktop/src-tauri/tauri.conf.json` 的 `csp: "default-src 'self'; ..."` 不放宽；`pnpm check` 增加静态检查确认生产构建产物 `apps/desktop/dist/` 中零 `__studio` / `zhanjuan` / `data-source` 残留。
3. **4 象限主题切换**：`tokens.css` 与 `base.css` 同时支持 `:root[data-theme="dark"]`、`:root[data-theme="light"]` 显式属性覆盖以及无属性时的 `@media (prefers-color-scheme: dark)` 自动跟随，覆盖「系统浅/深 × 画板强制浅/深」全部 4 种组合。

### 6.2 严格退役顺序（方寸批 A 执行，先换判官、后删旧目录）

> **前置条件**：在 `/Users/luyao/Project/Zhanjuan` 完成展卷 v0.1 并通过 `demo/` 自测，本机通过 `pnpm link --global` 或 `ZHANJUAN_BIN` 完成联调挂载后，再在方寸仓按以下顺序推进：

1. **留档未实现页面**：保存 `prototype/project/Bundles.dc.html` 最后批准的静态截图至 `docs/references/bundles-approved.png`（配合 `docs/product-design.md` 6.5 节），并在 `docs/references/` 记录核心设计约束。
2. **升级 `apps/desktop/scripts/scenes.mjs` 为真断言冒烟**：
   - 将原 `el.click()` 替换为 Playwright 真实 `locator.click()`（自动校验可见、可点击、未被遮挡），禁用状态直接抛出异常；
   - 找不到目标、匹配多个未写 `nth` 且未限定 `within` 时直接失败退出（不再仅打日志返回 0）；
   - 为每个场景补充可验证的终态断言（例如 `Main@codex` 校验工具图标切换、`Main@sync-plan` 校验弹窗列表项；并把 `P-14`～`P-21` 有效设计要求写成独立场景断言——如 `P-21` 的 4px 水位轨、32px 构成地图、未估算 MCP 可点击切回与定位）；
   - 扩展视口断点场景，真实覆盖 `760px` 工具名隐藏、`959px/960px` 侧栏折叠阈值、`900px` 堆叠与活动页 `600px` 容器查询边界。
3. **升级 `apps/desktop/scripts/screens.mjs` 为「人批准基线」回归**：
   - 默认模式：`--compare` 对照 `apps/desktop/screens/baselines/` 下的已批准基线截图（已实现的 6 页 + 核心场景，固定浏览器/字体/DPR 2x/关闭非确定性过渡），输出差异像素与三栏拼图；
   - `--update-baseline` 先生成 `pending/` 差异对比图给人审阅，通过 `--approve` 才写入 `baselines/`，防止未经人眼确认的退化覆盖基线。在批 A 结束前（完全未改动现有 CSS 前）拍下并批准第一套 6 页迁移前金基线。
4. **解除 `tokens.test.ts` 对旧原型的依赖**：重写 `apps/desktop/src/styles/tokens.test.ts`，校验 `tokens.css` 与获批墨格清单的完整键集、浅/深色对称性以及与 `DesignSystem` 声明的一致性。
5. **替换 CI 与工作流脚本**：
   - `.github/workflows/ci.yml` 的 `prototype` 作业替换为运行 `zhanjuan` 清单校验（`pnpm zhanjuan check`）、前端生产包零 Studio 泄漏检查，以及真断言 Playwright 交互冒烟（CI 跑结构与交互真断言，不跨 OS 硬卡像素）；
   - 清理 `tools/workflow/status.mjs` 中的 `prototype-sync.json` / `drift` / `accept` 逻辑；更新 `package.json` 脚本（加 `zhanjuan` / `canvas`，去 `prototype:preview` / `prototype:check`）与 `.harness/config.json`、`oracles.json`、`rules.json`。
6. **删除旧文件与关闭旧队列**：删除 `prototype/`、`tools/prototype-preview/` 与 `apps/desktop/src/ipc/fixtures/prototype-sync.json`；在 `docs/BACKLOG.md` 将 `P-14`～`P-21` 标为完成并写明「旧同步链路退役，有效要求已转入 `scenes.mjs` 活体真断言与 `docs/references/bundles-approved.png`」。

---

## 7. Tailwind CSS v4 全量迁移规范（批 B + 批 C）

仓库实测核对：`apps/desktop/src/` 当前共有 **17 个 `.module.css`（共 6,434 行）**，外加 `styles/tokens.css`（111 行）与 `styles/base.css`（106 行）。

### 7.1 批 B：进入批 C 前必须全部通过的 5 道前置门禁

1. **Vite 8 + `@tailwindcss/vite` + Tauri 双 HMR 实测**：
   - 安装 `tailwindcss` 与 `@tailwindcss/vite`（实测 4.3.3 原生支持 `vite ^8`），验证 `vite.config.ts` 中 `watch.ignored: ["**/src-tauri/**"]` 生效；在真实 `pnpm dev` 窗口下分别修改 TSX 类名与 CSS 变量，确认 HMR 无死循环或整页刷新卡顿。
   - 在主 Tailwind CSS 入口显式声明 `@source` 扫描范围（排除 `src/proposals/**`），防止提案草稿里写过的类名把正式代码里的动态拼类“意外激活”。
2. **Biome 2.6.7 配置打通**：
   - 在 `biome.json` 开启 `css.parser.tailwindDirectives: true`，并把新 Tailwind CSS 入口纳回 Biome 检查（解除仅对旧 `tokens.css` 的大范围忽略或精准保留纯 Token 文件约束）。
3. **主题、Preflight 与层叠顺序一次理清**：
   - 保留 `tokens.css` 作为纯墨格变量正本（`:root`、`[data-theme="dark"]`、`[data-theme="light"]`、`@media (prefers-color-scheme: dark)`），在 Tailwind 入口文件通过 `@import "tailwindcss";` 引入完整样式（含 Preflight）并配置 `@custom-variant dark (&:where([data-theme="dark"], [data-theme="dark"] *));` 与 `@theme inline { --color-*: initial; ... }`，将墨格语义色板与动效标尺映射为 Tailwind 工具类；
   - 将原 `base.css` 的全局元素样式（`body`、`button`、`a`、`:focus-visible`、`tabular-nums`、`prefers-reduced-motion` 兜底等）全部规整进 `@layer base { ... }`，彻底杜绝未分层规则压过 `@layer utilities`；
   - **必须跑通 4 象限主题实测**：系统浅+画板浅、系统浅+画板深、系统深+画板浅、系统深+画板深，保证所有遮罩（`--veil-bg`）、吸顶阴影（`--sticky-shadow`）、`--dur-*` 变量均同步生效。
4. **清理 Vitest 对 `non-scoped` CSS 类名的脆弱断言**：
   - 将 `apps/desktop/src/pages/project/ProjectPage.test.tsx` 等现有测试中依赖 `section.list`、`.split`、`.total` 等 CSS Module 类名的选择器全部改写为验证相同结构语义的 ARIA role、`data-*` 标记或文本断言，保证不因迁移样式方案而误伤业务测试。
5. **正向白名单 `designGuard.test.ts`（含 5 大反例红灯测试）**：
   - 将 `designGuard.test.ts` 的扫描范围扩至 `apps/desktop/src/` 全 UI 与样式目录（包含 `styles/base.css`、`styles/` 非 Token 文件）；
   - 除保留禁词检查外，升级样式守卫为**颜色与动效正向白名单校验**（配合实际 Tailwind 编译产物或严格 AST/类扫描），并明确把 Codex 实测过的 5 个绕过反例写进单元测试用例，确保全部被拦截：
     - `bg-[red]`
     - `[background-color:rebeccapurple]`
     - `bg-(--unknown)`
     - `duration-700`（未授权时长）
     - `animate-spin`（未授权动画）

### 7.2 macOS 13.3+ 最低版本下限同步（随批 B 落盘）

- `apps/desktop/src-tauri/tauri.conf.json`：设 `bundle.macOS.minimumSystemVersion: "13.3"`；
- `apps/desktop/vite.config.ts`：设 `build.target: "safari16.4"`（如工具链兼容写成具体受支持标识，确保输出符合 Safari 16.4 / WKWebView 16.4+ 规范，不依赖已废弃的低目标降级）；
- `packaging/homebrew/fangcun-cask.rb.tmpl`：设 `depends_on macos: ">= :ventura"`，并在 `caveats` 中注明「本桌面应用需 macOS 13.3（Ventura）及以上系统（WKWebView 16.4+）」（Homebrew `:ventura` 仅能约束主版本 13，13.0–13.2 由应用包内 `LSMinimumSystemVersion = 13.3` 由系统弹窗拦住）；
- 发版验证要求：在打包检查时核验最终 universal `.app` 的 `Info.plist` 与 `x86_64` / `arm64` 双架构切片的 Mach-O `minos` 均符合预期（CLI 二进制在独立构建任务中可继续维持其自身低系统下限）。
- 同步更新 `docs/product-design.md` 7.1 节。

### 7.3 批 C：4 个可回退提交集中全量迁移（零 `.module.css` 收尾）

在批 A 金基线与批 B 5 道门禁全绿的前提下，分 **4 个独立可回退提交**一轮迁完，每波保留改前对照证据，全部验证同组真实断点交互与金基线差异后再删除对应 `.module.css`：

1. **提交 1 · 基础控件与通用组件（7 个文件）**：
   `controls.module.css`、`components.module.css`、`CommandPalette.module.css`、`DecisionCard.module.css`、`OnboardingStrip.module.css`、`PlanHost.module.css`、`WhoBar.module.css`。
   - 重点校验：`disabled` 与 `aria-disabled` 视觉/焦点差异、`CommandPalette` 0ms 瞬开、分段控件滑块定位、`usePresence` 退场期禁用指针事件防误点。
2. **提交 2 · 项目页与上下文地图（2 个文件）**：
   `ContextMap.module.css`、`ProjectPage.module.css`（体量最大，共 1,557 行）。
   - 复杂度边界：`ContextMap` 运行时计算的宽度、刻度位置与 `flexGrow` 保留内联数值或 CSS 变量；`ProjectPage` 的 CSS Grid 折叠结构（依赖子元素 `min-height: 0`、溢出裁剪与 `visibility` 延迟隐藏）以及斜纹背景等复杂规律，收口为语义化的 `@layer components` 或 `@utility`，不强拼超长类名。
3. **提交 3 · 其余业务页与通用页框（7 个文件）**：
   `SettingsPage.module.css`、`CheckupPage.module.css`、`ActivityPage.module.css`、`LibraryPage.module.css`、`GlobalPage.module.css`、`page.module.css`、`PagePlaceholder.module.css`。
   - 重点校验：`ActivityPage` 的 `600px` 容器查询断点、各页吸顶筛选条阴影与表格 `tabular-nums`。
4. **提交 4 · 窗口外壳、弹层与收尾（1 个文件 + 清理）**：
   `AppShell.module.css`。
   - 重点校验：959/960px 侧栏折叠/抽屉滑出、真实浏览器中退场期遮挡与焦点归还；
   - 收尾：清理 `apps/desktop/vite.config.ts` 中 `test.css.modules` 旧配置、确认仓库内 `.module.css` 数量为 **0**，全量跑通 `pnpm check` 与 6 页 + 全场景金基线比对，并在 `zhanjuan` 中做一次整站肉眼巡检与批注闭环实操验证。

---

## 8. 跨仓实施清单与验收标准

| 阶段 | 所属仓库 / 待办 | 核心交付物 | 硬性验收关 |
| --- | --- | --- | --- |
| **前置 · 展卷独立仓 v0.1** | `/Users/luyao/Project/Zhanjuan` | 独立 CLI（`zhanjuan`）、同源反代 HTTP/SSE 服务、无限画布 UI（总览/聚焦/并排/`Proposals`）、React Grab 式拾取与 `zhanjuan/vite`、Chrome `preferCurrentTab` 真帧冻结、单一写入口 + `rev` 乐观锁、7 工具 stdio MCP、`providers/`（含 `claude-artifact.md`）、`SKILL.md` 及独立 `demo/` | 脱离方寸独立运行 `demo/` 全绿：完成「默认 Chrome 打开 → 选元素/`F` 冻帧 → 复制给 Agent → `address` 回写 SSE 刷新 → `B` 键对照」完整闭环；支持 `pnpm link --global` |
| **方寸批 A（安全网 + 宿主接入）** | 方寸 `W-38` | 方寸 `.harness/canvas.json` 与零硬路径条件接入；Studio 路由（`/__studio/design-system` 与 `proposals/`）；`docs/references/bundles-approved.png`；升级真断言 `scenes.mjs` 与基线化 `screens.mjs`；退役 `prototype/` 与旧预览器，关闭 `P-14`～`P-21` | `pnpm check`、`pnpm harness audit` 在**未装与已装展卷两种环境下均全绿**；`pnpm zhanjuan` 在方寸活体画布走通闭环；6 页金基线已批准且生产构建零 Studio 泄漏 |
| **方寸批 B（Tailwind v4 底座）** | 方寸 `W-39` | Tailwind v4 安装与 `@theme inline` 主题；`base.css` 入 `@layer base`；Biome 启用 `tailwindDirectives`；改写脆弱类名单测；升级正向白名单 `designGuard.test.ts`；macOS 13.3+ 下限同步 | 5 道前置门禁全部实测通过；5 个绕过反例单测全拦截；4 象限主题切换正常；与批 A 金基线零像素退化；`pnpm check` 全绿 |
| **方寸批 C（全量迁移）** | 方寸 `W-40` | 4 个可回退提交集中迁完 17 个 `.module.css` 并全部删除；更新 `docs/ARCHITECTURE.md` 样式约定 | 仓库零 `.module.css`；真实断点与退场交互在 Playwright 真浏览器实测通过；与批 A 金基线比对确认无视觉退化；`pnpm check` 全绿 |
| **跨项目验证** | Habitat / `W-41` | 在第二个异构 Web 项目 `Habitat` 仅新增 `.harness/canvas.json` 并接入独立 `zhanjuan` 工具 | 顺利穿透 `X-Frame-Options: DENY` 与双端口开发代理，走完一次完整批注修改闭环，无方寸专有词耦合 |

---

## 9. 风险登记与待实机验证项

以下四项无法仅靠静态推演完全免测，必须在对应批次落地时实机核对：

1. **最低支持版本 macOS 13.3（WKWebView 16.4）渲染验证**：确认 `@property` / `color-mix()` / Tailwind v4 生成样式在目标最低系统版本下无布局错位与字体异常；检查最终 universal `.app` 产物双架构切片 `minos` 与 `Info.plist`。
2. **Tauri `pnpm dev` 真实窗口双 HMR 验证**：核实在 Tauri 原生桌面窗口开着时，改 TSX utility 类名与改入口 CSS 变量都不会触发无限重载或白屏。
3. **长画板与双活页高 DPR 触控板帧时间**：在真实 Mac Retina 屏上实测活体设计系统长画板及双活页并排对照下的缩放/平移流畅度与内存占用。
4. **Chrome `preferCurrentTab` 会话授权交互体验**：实测跨 `⌘K` 弹窗、全屏聚焦与刷新活页时视频轨保活稳定性，确保授权一次后在单次审图会话内无需反复重授权。
