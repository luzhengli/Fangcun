# 工程架构

代码怎么组织、哪些规则不能破。产品要做什么看 `product-design.md`，这里只讲工程。改了代码结构或规则，同步改这份文档。

2026-11-14 建立（M0-01），同日实现 M0 的只读用例：扫描、体检、生效上下文、全局页、活动、命令行。2026-11-19 M1-04 放开写入：写入的地基有了，各写入用例仍返回「尚未实现」，随 M1 各条补上。

## 总览

```
apps/desktop/src            React 界面
        │  ipc/（唯一通道）
apps/desktop/src-tauri      Tauri 外壳：把内核用例暴露成命令      crates/fangcun-cli   命令行 fangcun
        │                                                              │
        └──────────────────────────┬───────────────────────────────────┘
                          crates/fangcun-core   内核，门面是 Kernel
                                   │
                          adapters/*.toml       各工具的声明式描述，编译时打进内核
```

| 路径 | 内容 |
| --- | --- |
| `DESIGN.md` | 「墨格 2.0 · Ink & Mineral」视觉与动效规范正本（零紫色板、52px 窗口外壳对齐、图标、搜索与动效） |
| `crates/fangcun-core/` | 内核库。全部业务逻辑在这里 |
| `crates/fangcun-cli/` | 命令行。解析参数、调内核、打印结果 |
| `apps/desktop/src-tauri/` | 桌面外壳。打开内核、暴露命令、转发事件 |
| `apps/desktop/src/` | React 界面 |
| `apps/desktop/scripts/screens.mjs` | 给应用各页面截图，和原型截图对比 |
| `apps/desktop/scripts/window-shot.mjs` | 给真实的桌面窗口截图，量窗口按钮 |
| `tools/workflow/` | `pnpm workflow`，工作流的状态，见 `docs/WORKFLOW.md` |
| `adapters/` | 适配器，每个工具一份 TOML。格式见 `adapters/README.md` |
| `tools/prototype-preview/` | 原型预览器与同步检查，不属于产品代码 |
| `tools/icons/` | `pnpm icons`，从 `apps/desktop/src-tauri/icons/source/` 的 SVG 出应用图标 |

## 不能破的规则

每条后面是它保护的设计原则。要破例，先问人。

1. **业务逻辑只在内核。** 外壳和命令行只做参数转换和输出。界面能做的事命令行都能做，行为一致（7.1）。
2. **外壳只调 `Kernel`。** 不直接用内核下面的模块。一个用例一个方法。
3. **只写写入范围，写前留快照**（7.5，M1-pre-05）。外壳用 `Kernel::open_configured` 打开内核：默认 `Access::ReadWrite`；`~/.fangcun/settings.toml` 里 `read-only = true` 或命令行 `--read-only` 时 `Access::ReadOnly`，一切写入用例（含 `check_upstream`、`search_assets(market=true)` 与漂移 `library/staging` 导出）直接返回 `Error::ReadOnly`，有全路径测试守着，只写 `~/.fangcun/journal`（D-15）。可写时，`materializer::WriteScope` 先执行 `ALWAYS_DENIED_REL`、适配器 `read_only`/`builtin:` 与认证文件拦截，再放行三处：`~/.fangcun`、`~/.fangcun/projects.toml` 登记的项目（不含 `.git`、`is_tool_config_dir` 拒绝把 `~/.gemini`/`~/.codex`/`~/.claude`/`~/.agents`/`$HOME`/`/` 登记为项目）、完整支持工具在适配器里声明的全局与个人位置；全局写入经 `check_global` 额外拦截软链逃逸或指向项目内的全局目录。企业托管目录和 `/etc` 不写。打开内核不创建任何目录。
4. **写入先出计划。** 写入用例一律返回 `ChangePlan`，干跑严禁产生磁盘副作用（入库与本地源仓库提交经 `PlanBody.ingests` / `PendingPromotion` 延后到 `apply`）；只有 `Kernel::apply` 在 `apply_lock` 串行保护下落盘，且计划编号高 16 位编码单调 `Kernel` 代次防重开撞号。方寸目录以外的文件只有 `materializer` 能改（4.6 第 3、4、5 条）。计划动作留在内核里，`apply` 只认本代次内核签发且未应用的计划。
5. **内核不写死任何工具的路径或格式。** 一律从适配器查（7.3）。
6. **界面只经 `ipc/` 取数据。** 不给界面加文件、子进程、网络权限。CSP 是 `default-src 'self'`，界面发不出外部请求，零遥测由此保证。原型里的 Google Fonts 不搬进来。
7. **类型从内核单向流到界面。** `pnpm bindings` 把 Rust 类型导出到 `apps/desktop/src/ipc/bindings/`，不手改、不在前端另写一份。
8. **颜色只用「墨格 2.0」token（`DESIGN.md`）。** 桌面端采用 Tailwind CSS v4（`@theme inline` + `--color-*: initial;` / `--animate-*: initial;`）与零 `.module.css`，`styles/tokens.css` 经 `tokens.test.ts` 与仓库根目录 `DESIGN.md` 1:1 校验，正向白名单 `designGuard.test.ts`（含 Zero-Purple HSL Guard，封禁 `210°–345°` 紫/蓝紫/紫红色相带）拦截组件与页面里的硬编码色值、任意值绕过、非法动效与禁用工程词。
9. **密钥的值不过 IPC、不进日志、不进快照。** 用 `SecretValue` 包着，`Debug` 不输出内容；`secrets.rs` 统一覆盖 `env`、`headers`、`oauth.clientSecret` 与 CLI 参数明文检测及结构化 AST 脱敏（`Change.diff`、`library::diff`、`inspect_observed` 全链路双重清洗），快照落盘前阻断残余未纳管明文并用编码感知占位符保护，由规则 9 序列化零明文回归测试守卫。
10. **不用会 panic 的占位。** 没实现的地方返回 `Error::NotImplemented("模块::函数")`，clippy 禁了 `todo!` 和 `unimplemented!`。

## 内核

模块对应设计文档 7.2。上面的可以用下面的，反过来不行。

```
kernel                                           门面
scanner  resolver  global  materializer  watcher   用例层
library  manifest  journal  estimator  secrets
adapter                                    适配器
model  paths  error                        纯类型，不做 IO
```

| 模块 | 职责 | 哪一期实现 |
| --- | --- | --- |
| `model` | 领域类型：资产类型、四层作用域、版本、六种状态语义 | 已有，随用随补 |
| `paths` | `~/.fangcun` 的布局和清单文件名。`FANGCUN_HOME` 可覆盖 | 已有 |
| `adapter` | 适配器的结构与加载，路径展开 | 已有。格式见 `adapters/README.md` |
| `manifest` | `fangcun.toml`、锁、套装文件、`skills-lock.json` 互通 | 清单、个人覆盖、套装、锁的读写已有（M1-07），互通 M1-08 |
| `scanner` | 按适配器收集（`collect`）、全盘扫描（`scan`）、体检发现（`checkup`）、会话记录（`usage`） | 已有 |
| `resolver` | 生效上下文、`why`；写锁 | 都已有，写锁在 `resolver/lock.rs`（M1-07） |
| `global` | 全局页：每项常驻、用到它的项目、状态与建议 | 已有 |
| `estimator` | token 估算 | 已有 |
| `journal` | 活动记录 | 已有。体检记录和 `apply` 的写入记录；写不进去时留在内存里 |
| `registry` | 登记表 `~/.fangcun/projects.toml` | 读已有（M1-04），登记 M1-09 |
| `settings` | 本机设置 `~/.fangcun/settings.toml`：只读模式 | 已有（M1-04） |
| `library` | 内容寻址的正本、索引、来源；`content` 是内容哈希（扫描也用它） | 正本与索引（M1-05）、来源与市场搜索（M1-06）已有，上游检查 M1-16 |
| `materializer` | 计划、应用、快照、回滚、所有权、按键合并 | 骨架已有（M1-04）：`PlanBuilder`、`WriteScope`、`apply`、`snapshot`。所有权与按键合并 M1-10，回滚 M1-11 |
| `watcher` | 监听正本与 `.agents/skills`，有变化时回调（`notify`） | 已有（M1-15） |
| `secrets` | 钥匙串（`security-framework`，服务名 `fangcun`），测试用 `MemoryStore` | 已有（M1-17） |

内核是同步的，不依赖异步运行时。桌面外壳用 `AppState::run` 把每次调用放到阻塞线程。

**扫描缓存**：第一次调只读用例时全盘扫描一次（读近 30 天的会话记录、各工具的全局层、发现的项目），结果存在 `Kernel` 里，后面的用例都读它。`Kernel::rescan` 重新扫描，对应侧栏的「重新体检」。桌面应用的每次扫描、命令行的 `doctor` 记一条体检记录，写进 `~/.fangcun/journal/records.jsonl`；命令行 `status`、`why` 顺带的扫描不记。

**工具分两种**：适配器 `support = "full"` 的（**Claude Code、Codex、Antigravity** 三工具）进项目页、全局与技能库、使用数据，对应 `Scan::tools`；`scan-only` 的只参加体检，`Scan::global`、`Scan::project_items` 按全部工具（`Scan::scanned_tools`）收集（`checkup` 过滤未安装的 `scan-only` 工具防误报分发不齐）。

**项目从哪来**：M0 没有登记。项目是近 30 天会话记录里出现过的工作目录，往上归到 git 根目录；主目录本身、临时目录、主目录下的点目录不算。命令行另外把当前目录加进来。

**测试主目录**：`Kernel::with_user_home` 换掉用户主目录，回归样例用它。

测试写在各模块里。要碰磁盘的测试用 `FangcunHome::at(临时目录)` 和 `with_user_home`，不碰真实的主目录。适配器的回归样例在 `crates/fangcun-core/tests/adapters.rs`，样例目录是 `adapters/fixtures/`。

## 外壳与 IPC

加一个命令改四处，缺一处编译或类型检查会报错：

1. `fangcun-core`：`Kernel` 上加方法；新的数据类型加 `#[derive(TS)] #[ts(export)]`。
2. `apps/desktop/src-tauri/src/commands.rs` 加命令，`main.rs` 的 `generate_handler!` 登记。
3. `pnpm bindings`。
4. `apps/desktop/src/ipc/commands.ts`：`Commands` 加一行，`kernel` 加一个函数。

错误过 IPC 时是 `{ code, message }`。界面按 `code` 分支，`message` 原样展示。

目前桌面外壳通过 `commands.rs` + `main.rs` 暴露 Tauri IPC 命令（类型由 `ts-rs` 导出），涵盖只读查询、风险分级写入计划、钥匙串迁移（零明文仅传引用名）、本地来源管理、受限观测读取与系统辅助：

- 写入命令成对：`plan_*`（`plan_sync`、`plan_init`、`plan_unregister_project`、`plan_adopt`、`plan_adopt_with_scope`、`plan_adopt_and_remove_global`、`plan_finding`、`plan_secret_migrate`、`plan_rollback`、`plan_rollback_record`、`plan_drift`、`plan_remove_global`、`plan_demote_global`、`plan_add`、`plan_add_custom_mcp`、`plan_add_from_dir`、`plan_lock`、`plan_export_skills_lock`、`plan_update`）出计划，`apply_plan` 落盘。另有 `check_upstream`、`add_local_source`、`bind_asset_source` 等写入/配置命令，全量受 `require_write` 守卫。
- 只读查询与观测命令：`overview`、`projects`、`effective_context`、`manifest_view`、`history`、`doctor`、`rescan`、`global_overview`、`library_overview`、`log`、`status`、`why`、`suggest_mode`、`secret_finding_status`、`secrets`、`local_sources`、`scan_local_dir`（只列一个目录里的技能，不登记）、`inspect_observed`（严格适配器白名单 + 反 TOCTOU + AST 脱敏 + 64KB 截断）、`search_assets`（`market=true` 时需写权限）、`recheck_project`（基于 `fangcun.toml`/`fangcun.lock` 内容哈希指纹校准）。
- 外壳系统辅助命令：`pick_directory`（tauri-plugin-dialog 弹选目录，capabilities 不向前端放开插件权限）、`reveal_settings`（`open -R`）、`settings` / `save_settings`（切换只读模式时 `AppState::reopen` 换新代次内核）。应用菜单「设置…」（`⌘,`）发 `open-settings` 事件开关居中设置浮层；窗口 `WindowEvent::Focused(true)` 触发 `recheck_on_focus`；`tray.rs` 驱动菜单栏常驻单色模板图标与待处理脉冲深链。

内核事件（漂移、清单变更 `ManifestChanged`、活动记录新增）：外壳启动时 `AppState::watch` 按 `Kernel::watch_specs` 监听受管资产、全局目录以及各项目 `fangcun.toml` / `fangcun.lock`，有变化时增量刷新并推送 `kernel-event`；`apply_plan` 之后静默刷新内存扫描缓存（`refresh_scan_silently`，不额外写 `Checkup` 记录）并重设监听目录。启动时在后台线程做预热扫描，上游检查延后 3 秒执行。

## 界面

```
src/
  app/          入口：路由表（appRouter.tsx 懒加载 + routeChunks.ts 预取 + router.tsx 同步测试路由）
  shell/        窗口骨架（6.1）：AppShell（单一 <main>、Tauri overlay 检测）、PageHeader（52px 锁高接缝 + 红绿灯避让 + 全顶栏拖拽 + ReadOnlyBanner 挂载）、Sidebar（三空间 + 我的项目 + 960px 起可收起）、ShellNotices（关窗说明、设置读取失败等常驻提示）、nav.ts
  pages/        业务页：welcome/、inbox/、project/、shared/、timemachine/
  components/
    ui/         shadcn/ui 风格 + Radix UI 基础原语（Button、Badge、Switch、Dialog、Sheet、InfoPopover、DropdownMenu、Tabs、Toast、Card、SearchInput、cn）
    modals/     居中浮层弹窗（SettingsModal、CommandPalette、AddAssetModal、ModalHost）
      workflow/   接入、处理本地已改、升级、冲突、迁移密钥；`planWrite.tsx` 是全部写入弹窗共用的流程
      governance/ 收录、下沉、移出、来源、回滚预览、项目设置
    DetailDrawer.tsx / Icons.tsx（单色 1.5px 内联 SVG，Lucide 齿轮/FolderPlus/PanelLeft，零 Emoji）
  ipc/          到内核的唯一通道
    bindings/   内核导出的 ts-rs 类型，不手改
    commands.ts 带类型的 IPC 调用
    queries.ts  TanStack Query hook、作用域精准失效与 fail-closed 只读判断
    fixtures/   有状态三工具示例数据（store.ts / snapshot.ts），发布版不包含
  realkernel/   用真实内核产出的数据测各页面；`data/*.snapshot` 由内核测试生成
  lib/          纯格式化与前端密钥预检辅助（format.ts 等）
  state/        界面本地状态（zustand：drafts.ts、modals.ts、toast.ts、ui.ts）
  styles/       tokens.css（与根目录 DESIGN.md 1:1 同步的 4 象限「墨格 2.0」零紫色板）、base.css（Tailwind v4 `@theme inline` + 受控 `fc-*` 动效）、tokens.test.ts、designGuard.test.ts
```

- **最低平台要求**：`tauri.conf.json` 锁 `minimumSystemVersion: "13.3"`，`apps/desktop/vite.config.ts` 设 `build.target: "safari16.4"`，Homebrew cask 设 `>= :ventura` 并在 `caveats` 写明 macOS 13.3+。
- **两种状态分开放**：内核数据走 TanStack Query（`ipc/queries.ts`），支持按多项目数组精准失效（`invalidateAfterWrite`）；窗口本地状态放 `state/`（`drafts.ts` 按项目隔离暂存且带单调 `version` 防止异步清掉新编辑；`modals.ts`、`toast.ts`、`ui.ts` 持久化桌面侧栏收起态）。
- **「墨格 2.0」Tailwind CSS v4 + Radix UI 底座（零 `.module.css`、零紫）**：仓库根目录 `DESIGN.md` 为视觉与动效唯一规范正本；通过 `@tailwindcss/vite` 引入完整 Tailwind v4（含 Preflight），`base.css` 使用 `@theme inline` 清空默认色板与动效，以徽墨 `--cta` + 石青绿 `--accent` + 古铜 `--unk` 及 6 个 `fc-*` 受控动效（遵循 `prefers-reduced-motion: reduce`）构建；`tokens.test.ts` 与 `designGuard.test.ts`（正向白名单 + Zero-Purple HSL Guard + 5 组绕过反例）自动守卫；侧栏与全站 `PageHeader` 严格锁定 `52px` 接缝、避让 macOS 红绿灯区并全顶栏可拖拽；全局 skill 在 `global.rs` 与 `resolver/mod.rs` 均按单个资产独立展示，不再按前缀折叠合并。
- **写入弹窗只有一套流程**：`usePlanWrite` 管出计划、等待、过期重算、阻断原因、应用和失败；`PlanSection` 列完整清单；成功走 `showWritten`（写明做了什么、快照号、「预览撤销」），要把结果留在原页的用弹窗的 `onApplied`。新弹窗不要自己调 `apply_plan`。能不能写一律问 `useWriteBlock`，它同时管只读模式和设置读不出来。
- **真实内核数据测试**：`crates/fangcun-core/tests/ui_snapshot.rs` 在临时目录里搭几种用户环境，把各查询的结果写进 `realkernel/data/`，和现状不一致就失败。改了内核里任何给人看的文字或查询字段，跑 `pnpm realkernel:update` 重新生成。`fixtureShape.test.ts` 守着示例数据不出现内核给不出的字段。只在 macOS 上跑；机器上有系统级 skill 目录（如 `/etc/codex/skills`）时会误报过期。
- **风险分级写入与真实计划预览**：轻量编辑经项目页底部 `ApplyDock` 合并预览与 `stale-plan` 内联重算；中高风险弹窗（`WorkflowModals` / `GovernanceModals` / `AddAssetModal`）全部展示真实内核 `plan.notes` 与 `plan.changes`，加载中/出错/空变更/被阻断时禁用确认。`UpgradeModal` 锁定触发项目复选框并按精确 `from→to` 版本键绑定脚本复核门禁。

| 路由 | 页面 | 设计文档 |
| --- | --- | --- |
| `/`、`/welcome` | `pages/welcome`（零项目空状态 5 秒速览） | 6.2 |
| `/inbox`（别名 `/checkup`） | `pages/inbox`（体检发现与跨项目待处理唯一收件箱） | 6.2 |
| `/projects`、`/projects/:projectId` | `pages/project`（46px 预算条 + `AgentDropdown` + `ApplyDock` + 清单/历史） | 6.3 |
| `/shared`（别名 `/global`、`/library`） | `pages/shared`（全局共享 / 本机资产库双页签） | 6.4、6.6 |
| `/timemachine`（别名 `/activity`） | `pages/timemachine`（快照时间线与回滚） | 6.7 |
| 居中浮层（`⌘,` 开关） | `components/modals/SettingsModal.tsx` | 6.1「设置」 |

## 照着原型实现一个页面

界面和内核可以分头做，中间靠类型和示例数据对齐。

1. 读设计文档对应小节，确定要做什么。
2. 看 `prototype/screens/<画板>.png`，再用 `grep` 读 `prototype/project/<画板>.dc.html` 里的结构、文案、示例数据。要点交互时用预览器（`pnpm prototype:preview`）。
3. 在内核里把这一页要的数据类型补全，`pnpm bindings`。
4. 把原型脚本段里的示例数据照抄进 `ipc/fixtures/`。类型对不上时改内核的类型，不改数据。
5. 写页面。`pnpm dev:fixtures` 在浏览器里看。
6. `pnpm screens --compare <画板>`，看 `apps/desktop/screens/compare-<画板>.png` 的「原型 · 应用 · 差异」三栏拼图，直到一致。两边在本机用同一个浏览器渲染，视口、配色、数据相同。示例数据跟上这张画板后，`pnpm workflow accept <画板>`。
7. 在内核里实现真实数据。`pnpm screens --snapshot` 用本机数据截图，`pnpm dev` 在桌面外壳里看。改了窗口外壳（`tauri.conf.json`、工具栏）时跑 `pnpm window-shot`。

对比时已知的环境差异，不算不一致：原型画了红黄绿三个窗口按钮，应用里是系统画的，截图里是空位；原型给滚动条预留了位置，侧栏内容比应用窄约 10px。

示例数据只在 `fixtures` 模式下加载，发布版里没有这段代码。

## 命令

都在仓库根目录运行。

| 命令 | 作用 |
| --- | --- |
| `pnpm install` | 装前端依赖 |
| `pnpm dev` | 桌面应用，连内核 |
| `pnpm dev:fixtures` | 浏览器里看界面，用示例数据 |
| `pnpm cli -- <命令>` | 运行命令行，例如 `pnpm cli -- doctor` |
| `pnpm bindings` | 把内核类型导出到前端 |
| `pnpm screens [画板…]` | 给应用截图，和原型截图对比 |
| `pnpm screens --snapshot target/ipc-snapshot.json [画板…]` | 用本机真实数据截图，写到 `screens/real-<画板>.png`。快照先用 `cargo run -p fangcun-core --example ipc_snapshot -- target/ipc-snapshot.json` 生成，只读 |
| `pnpm screens --compare [画板…]` | 本机重渲原型，写出「原型 · 应用 · 差异」拼图 `screens/compare-<画板>.png`，打印差异占比 |
| `pnpm screens Main@codex …` | 截非默认状态的场景，场景表在 `apps/desktop/scripts/scenes.mjs`：一张画板加几步按文字点击，原型和应用走同样的步骤。`--compare` 另出局部放大对比 `compare-<场景>-focus.png`（默认检查器，弹窗场景是弹窗）。不带参数时截全部画板和场景 |
| `pnpm window-shot [--launch]` | 给真实的桌面窗口截图（`screens/window.png`），放大左上角，量关闭按钮离工具栏按钮中心多少 pt。要终端有「屏幕录制」权限 |
| `pnpm icons` | 从 `icons/source/app-icon.svg`（16 px 一档用 `app-icon-16.svg`）出各尺寸 png、`icon.icns`、`icon.ico`，覆盖 `apps/desktop/src-tauri/icons/`。改图标先改原型的设计系统画板，再改 SVG |
| `pnpm workflow [--fetch]` | 工作流卡在哪：待人处理、没合并的分支、原型待改、落后的示例数据、没复盘的摩擦、`target/` 超过 6 GB 或全部 worktree 合计超过 10 GB、长期未更新的 `target/release`。`accept <画板…>` 记下示例数据已跟上 |
| `pnpm prototype:preview` | 起本地服务器看原型，打开 http://localhost:8000/tools/prototype-preview/ |
| `pnpm realkernel:update` | 重新生成界面测试用的真实内核数据 |
| `pnpm prototype:check` | 原型同步后的检查，重新生成 `prototype/screens/` |
| `pnpm check` | 提交前跑：格式、lint、类型检查、全部测试、前端构建 |
| `pnpm clean:stale [--dry-run] [--release]` | 清 `target/debug` 里没人用的旧产物（含活跃哈希旧批次 `*.rcgu.o`、`incremental/` 多余与中断会话）：跑一遍日常 cargo 命令收集在用的单元，其余删掉。命令失败、或有别的 cargo、rustc 在跑时不删。加 `--release` 一并清掉 `target/release` |
| `pnpm format` | 自动格式化 |
| `pnpm build` | 打包桌面应用 |

环境：Rust stable（1.89 以上，用到 2024 edition 和标准库的文件锁）、Node 24、pnpm 11。截图和原型检查要 Playwright 的浏览器：`pnpm exec playwright install chromium --only-shell`。

CI 在 `.github/workflows/ci.yml`：跑 `pnpm check`，检查类型绑定与内核一致，检查原型能渲染；示例数据落后于原型时留警告，不失败。

## 实现要点

实现时容易踩错、又不在代码里一眼看得出的事。原来在 STATUS 的「接手须知」里，2026-11-14 挪到这里（W-04）。

- **写一个写入用例**：`PlanBuilder::new(标题, 记录类型, 快照范围)`，逐个 `write_file`、`symlink`、`remove`，`Kernel::issue` 出计划。每加一个路径就记下它现在的样子，`apply` 前再核对，变了返回 `Error::StalePlan`。缺的上层目录自动补成建目录的动作，进快照，回滚时一起删。一份计划里一个路径只出现一次；删目录树要先逐个删里面的。登记项目的计划用 `registers` 把项目算进写入范围。
- **资产库**：正本在 `~/.fangcun/library/objects/<哈希>`，skill 存的是参与哈希的那些文件（`.git`、`__pycache__`、`metadata.json` 不存，软链存成普通文件，保留权限），所以正本的哈希就是源目录的哈希。索引是 SQLite `~/.fangcun/index.sqlite`（7.2），写入用 `BEGIN IMMEDIATE`、`busy_timeout` 5 秒；表结构版本在 `PRAGMA user_version`，改表时在 `library/index.rs` 的 `migrate` 里补升级。来源未知存空字符串。资产库写的是方寸自己的目录，不经变更计划，由写入用例在 `apply` 时调用。「被哪些项目使用」不进索引，从锁算。
- **来源**（`library::source`）：`Sources::resolve_skill` 把一项 skill 解析到提交、标签、仓库内路径并存进资产库；`match_installed` 找本机一份已装的 skill 对应上游哪个提交。kernel 用的 `Sources` 开了 `fetching_once`，一个用例里同一个仓库只拉一次。git 和 `curl` 都调本机的（私有仓库走用户自己的凭据），git 关了交互提示。GitHub 裸仓库缓存在 `~/.fangcun/git/github.com/<owner>/<repo>.git`，每次解析先 `fetch`。`pin` 先当标签再当提交（至少 4 位十六进制）；`track` 取 `refs/heads/<分支>`；都没写取 `HEAD`。本地来源没写版本时取工作目录现在的样子，`commit` 为空。测试用 `with_github_base("file://…")` 冒充 GitHub。
- **市场**（`library::market`）：`search` 调 `https://skills.sh/api/search?q=`，只留 `owner/repo` 形式的来源，落成 `github:`。
- **清单与锁**：`manifest::load_project` 读清单、个人覆盖、引用的套装，并校验每份文件只写自己的节。`Project::team_declarations` 是写锁用的（套装 + 清单），`local_declarations` 再叠个人覆盖（同步用）。`resolver::resolve_lock` 对约束没变的项沿用锁里的版本、不联网；新增或换了约束的经 `Sources` 解析，解析时就把那一份存进资产库（资产库是方寸自己的缓存，不算写用户文件）。锁的文本按键排序，同样的锁总是同样的字节，所以「锁已是最新」就是计划里没有变更。
- **登记与反推**（`Kernel::plan_init`、`resolver::infer`）：一份计划写清单、锁、登记表三个文件；已有清单的只登记、缺锁补锁。反推出的 skill 先解析好，作为「上一份锁」交给 `resolve_lock`，约束没变就原样沿用，所以登记后 `fangcun lock` 是「已是最新」。查不出来源、做不到的写进 `ChangePlan.notes`，不报错。`skills-lock.json` 的位置从适配器查（项目层 skill 目录的 `lock`）。扫描时把登记表里的项目也扫进来；可写时带 `fangcun.toml` 的项目直接登记（`registry::register_found`）。
- **`skills-lock.json` 互通**（`manifest::interop`）：v1 哈希是旧算法（`content::legacy_hash_dir`，路径按 `localeCompare` 排），读的时候对已安装的目录校验，对得上才换算成 v2，和 CLI 一样。导出照 CLI 写项目锁的字段顺序。边界样例在 `library::hash_samples`，`content.rs` 的测试和 CI 的比对（W-13）共用，改了两边一起变。
- **同步**（`materializer::sync`）：先查锁与清单一致（`resolver::lock_mismatches`），再按台账（`materializer::ledger`，`~/.fangcun/state/projects/<键>.toml`）判断哪些是自己的。整棵目录的增删用 `PlanBuilder::set_quiet` 只列一行。目录由软链换成实体目录时，下面的路径是「推出来的」（`Action::implied`）：不核对、不进快照，回滚和失败还原时由上级目录的快照整棵还原。MCP 只比较 command、args、env 三个字段，别的字段保留。
- **跨进程写锁**（`process_lock`）：命令行和桌面应用是两个进程，凡是读改写用户文件或方寸自己的共享表（`projects.toml`、`sources.toml`、`upstream.toml`）都先拿 `~/.fangcun/lock`，等 10 秒拿不到返回 `Error::Busy`。同一线程可重入。联网的部分放在锁外面。
- **内容指纹**（`PlanBody.basis`）：改写已有文件前先调 `PlanBuilder::planned_bytes`，返回 `None` 才读磁盘，它会记下此刻的指纹；只当依据、不改写的文件用 `depends_on`。应用前指纹对不上返回 `StalePlan`。先读后调等于没记。要建的目录在应用前已经有人建好不算过期。
- **预览不写盘**：出计划用 `Kernel::sources_preview`，新内容和新认出的本机来源都先放内存，由计划写进资产库和 `sources.toml`。锁默认沿用旧版本，只有 `plan_lock` 打开 `Sources::refreshing_local` 时才把本地来源的新内容带进锁。
- **软链换成目录时的范围判断**：里面的路径用 `WriteScope::check_below` 按软链自身的位置判断，不跟进它现在指向的地方；应用和回滚用同一套。
- **回滚**（`materializer::rollback`）：快照的每个路径记着写入前（`state`）和写入后（`after`）。回滚把每个范围的快照倒着还原；现状和 `after` 不同就挡住计划。记录只追加，`Journal::read` 从新到旧扫一遍，被未撤销的回滚记录 `reverts` 指着的算「已回滚」。时间只精确到秒，同一秒的按写入先后排。
- **收编**（`materializer::adopt`）：同名副本按 `real_dir` 去重，只换 `link_target` 为空、在写入范围里的；台账 `state/adopted.toml`。
- **命令行应用计划**：`commands.rs` 的 `confirm_and_apply` 先打印计划再问，`--yes` 不问，不在终端里又没加 `--yes` 只打印。新的写入命令都走它。
- **快照**保留期在 `settings.toml` 的 `snapshot-days`、`snapshot-keep`，`Kernel::apply` 之后清理。按真实路径分范围：同一个项目经软链的不同写法是同一个范围（macOS 的 `/var` 是 `/private/var`）。写到一半失败时按快照倒着还原。应用后扫描缓存不自动清，要重扫由用例决定。

- **适配器**格式和现状在 `adapters/README.md`。改了适配器跑 `cargo test -p fangcun-core --test adapters`。没核实、没读的位置写在各适配器文件开头，不要凭记忆补。Trae 用的是二手来源，待核实。
- **同名优先级按工具真实规则**（D-19，4.3）。工具规则与方寸相反时，物化不自动移动上层同名项，标「同名冲突」由人选。Claude Code 的 skill 全局优先，MCP 个人 > 项目 > 全局、整条取用；Codex 的同名 skill 都加载，MCP 项目层赢、按字段合并，未受信任项目的 `.codex/config.toml` 不读（后两条是实测）。界面上「谁覆盖谁」的小字在规则相反时会改写。
- **全局页的同名**：项目层真正生效（MCP）是「被覆盖」；全局那份照样生效（Claude Code 的 skill）或两份都加载（Codex 的 skill）是「同名冲突」，见 `global.rs` 的 `same_name_in`。
- **只读扫描的工具**只参加体检，不进项目页、全局页的工具切换。
- **MCP 常驻不估算**，预算条 MCP 段为 0，旁边写「N 个未估算」。
- **体检记录**：从来没有体检记录时才算「首次体检」。测试一律用临时目录，不碰真实的 `~/.fangcun`；`ipc_snapshot` 会在真实的 `~/.fangcun` 记一条，不想要就设 `FANGCUN_HOME`。
- **项目预算**读 `fangcun.toml` 的 `[project].budget`，M0 只读这一个键，别的键不报错；值写错了会报出来。
- **`target/` 的体积**：cargo 不删旧产物，依赖图每变一次，受影响的单元换新哈希重编，旧的留着（2026-12-03 量到 33G，其中 `fangcun_core` 同时有 21 份 rlib）。dev profile 在根 `Cargo.toml` 里只给自家 crate 留行号表（`debug = "line-tables-only"`）、依赖不带调试信息（`debug = false`），并设 `split-debuginfo = "packed"` 将调试信息打包进 `.dSYM`（每次重编原地覆盖，避免 macOS 默认 `unpacked` 在 `deps/` 里按增量轮次无限堆积旧 `*.rcgu.o`）；要在调试器里看变量，临时改 `debug = true`。单仓库 `target/` 超过 6 GB、长期未更新的 `target/release`、或全部 git worktree 的 `target/` 合计超过 10 GB 时 `pnpm workflow` 提醒（阈值在脚本 `LIMIT_GB` / `TOTAL_LIMIT_GB`），由人或 Agent 在没有别的会话编译时跑 `pnpm clean:stale [--release]`，不自动清；清理脚本还会清掉活跃哈希下旧轮次 `*.rcgu.o` 与存活 `incremental/` 内多余/中断的 `s-*` 会话。多 worktree 场景保留各自独立 `target/`（避免锁竞争与路径哈希抖动），给其他 worktree 快速瘦身且保留第三方依赖缓存可跑 `cargo clean --workspace --locked`。日常命令变了（新增分包构建、新 example），同步改 `tools/clean-stale/clean-stale.mjs` 的 `COMMANDS`，参数也要一致（clippy 的 `-D warnings` 会换一份产物），否则那些产物每次清理后都要重编。
- **示例数据**在 `apps/desktop/src/ipc/fixtures/`，按画板分文件，照抄原型。原型和真实内核的差别（例如全局指令的「6 / 6」、MCP 有常驻数）保留在示例数据里，以便和原型截图对比。各画板的示例数据有几处对不上（全局层有什么、tdd 与 project-harness 的差异行数等），文档各小节照各自画板写，没有强行统一。和原型对齐到哪一版记在 `prototype-sync.json`，用 `pnpm workflow accept` 改。
- **看真实数据**：`cargo run -p fangcun-core --example ipc_snapshot -- target/ipc-snapshot.json`，再 `pnpm screens --snapshot target/ipc-snapshot.json`，图在 `apps/desktop/screens/real-*.png`。
- **使用数据**：Claude Code 认 `Skill` 工具调用、用户输入的 `/命令`、`mcp__服务__工具`；Codex 认命令里读了 `…/skills/<名称>/SKILL.md`（插件缓存里的不算）和 `mcp__` 调用。Codex 的 MCP 调用本机没有样本。
- **计划只留最近 64 份**：界面每次预览都在内核里出一份计划（`Kernel::issue`），旧的被挤掉后应用会报「计划不存在」，重新预览即可。「同步 · N」的查询不自动重取，写入后才失效。
- **历史页签的「当前磁盘状态」**是最新一条已应用、不是回滚的写入（`journal::history_of`）；「回滚到此」撤销比它新的写入。`fangcun rollback N` 撤销的是第 N 条本身（提示里写的那个快照号），全局层用 `plan_rollback_global`。
- **体检的一键动作**按发现编号分派（`Kernel::plan_finding`），能用的由 `scanner::finding_ready` 决定，界面只看 `Finding.ready`。
- **设置**存在 `~/.fangcun/settings.toml`，`Settings::save` 不经变更计划（方寸自己的文件），只读模式下也能存。
- **快照按范围各自编号**，跨项目操作每个项目各留一个快照（M1）。
- **按项目停用**（M1-18，`materializer/sync/disable.rs`）：写哪儿全看适配器，`[[skill-switches]]`（`list` 数组或 `map` 对象两种形状）和 `[[mcp-switches]]`（名字表）；都没有时 MCP 写项目层服务表的 `enabled` 字段（要按字段合并）。台账的 `OwnedKey.kind` 区分 MCP 服务表的键和开关，撤销只撤值还是方寸写的那个。读的一侧：项目层、个人层的开关存在 `Collected.project_switches`、`mcp_off`，`Collected::with_project_switches` 再作用到全局层；按字段合并时只写了 `enabled` 的那条是开关，折到下面那份上。
- **同一个配置文件只写一次**：同步里 MCP 和停用都会改 `.codex/config.toml`，`PlanBuilder` 同一路径写两次会互相覆盖。改动先攒在 `Run.docs`（`take_doc`/`put_doc`），`flush_docs` 统一写。
- **界面暂存的清单改动**（6.8）：`state/staged.ts` 按项目存 `ManifestEdit`，「同步 · N」把它们交给 `plan_sync`（内核 `plan_sync_with`），清单用 `toml_edit` 改（`manifest::apply_edits`），和同步一份计划。能不能停用由内核填 `EffectiveItem.disable`，界面不判断。
- **密钥**（M1-17）：内核的测试构建默认用内存存放处，不碰真实钥匙串；要指定用 `Kernel::with_secret_store`。同步时提交的配置按适配器 `env-reference` / `env-forward` 写引用，明文只写个人层（台账 `mcp-personal` 记位置和「变量 → 密钥」）。`apply` 存快照前按全部台账把这些明文换成 `secrets::marker`，回滚用 `snapshot::content` 从钥匙串补回。计划里存钥匙串用 `PlanBuilder::store_secret`，应用时先存再写文件，各记一条密钥记录。
- **检查器的台账数据**（M1-31 至 33）：`kernel/item_state.rs` 给生效上下文填 `files`（台账）、`recent`（活动记录）、`secrets`；`kernel/manifest_view.rs` 出清单页签。
- **漂移**（M1-15）：`materializer::drift::detect` 按台账判断（入库比实体目录，链接比正本目录名）。`Kernel::plan_drift` 的三种处理都走 `sync_into`（分叉传 `forked`，同步留着那一份、不再记账）。整目录改写用 `drift::replace_dir`，只列一行。回流用 `Sources::prepare_promote` / `finish_promote`，计划体里的 `promotions` 在写完文件后执行。待处理记录带 `subject`，`Kernel::log` 读的时候按现状结算（`settle_pending`），侧栏待处理数也走它。
- **更新**（M1-16）：`Kernel::check_upstream` 写 `~/.fangcun/state/upstream.toml`，新版本各记一条待处理；`still_behind` 用锁里的哈希判断还要不要升。升级走 `apply_upgrades`（改 pin 和锁）再 `sync_into`；界面暂存的是 `ManifestEdit::Upgrade`，`plan_sync_with` 里处理，勾选的其他项目用 `upgrade_into`。差异在 `library::diff`，脚本按路径、可执行位、`#!`、扩展名判断。
- **资产库里的 MCP**（M1-20，`library::mcp`）：正本是 `McpSpec`（command、args、env）的 TOML 字节，字段顺序固定、`env` 排序，所以哈希就是版本。`Library::ingest_mcp` 不收带明文的（`secrets::looks_like_secret`）；调用方先 `McpSpec::from_config` 把明文换成 `secret:<服务>-<变量>` 引用（和登记反推同一个名字），明文用 `PlanBuilder::store_secret` 在应用时进钥匙串。`fangcun adopt <名字>` 没有同名 skill 时走 `adopt::plan_mcp`，工具配置不动。
- **迁移明文密钥**（`materializer::secret_migrate`）：只改适配器声明能引用环境变量的字段（`reference-containers`、`env-forward`），其余字段一个字不动，列为「需要手动处理」。Antigravity 没有引用写法，整份文件不动。Claude Code 的服务改成引用后，原来的整条写进 `~/.claude.json` 个人层，连接不断。快照不能带明文，所以同一个文件里这次不动的明文也备份进钥匙串，计划里写明处数。
- **收录跟随同步方式**：拷入仓库的项目只把内容存进资产库，实体文件原样不动，收录台账记 `kept`；本机软链的项目换成软链。`plan_release` 把受管软链换回实体文件，每个范围一份计划。
- **从全局移除**（M1-34，`materializer::global_remove`）：先查「已收编」（skill 的内容哈希在库里；MCP 换成引用后的那一版在库里），否则 `Error::NotAdopted`（`not-adopted`）。skill 按磁盘现在的样子（`State::read`）判断软链还是实体目录，不信扫描缓存：收编后没重扫时扫描里还是实体目录，照它逐个删会删到资产库里。MCP 用 `sync::ConfigDoc` 按键删，一个文件只写一次；配置里用户写的明文用 `PlanBuilder::redact` 在快照里换占位，回滚从钥匙串取回。受影响的项目取 `global::overview` 的 `usage`。全局页的 `GlobalRow.inLibrary` 由 `Kernel::mark_in_library` 补上，`global` 模块本身不碰资产库。
- **加入清单**（M1-22，`Kernel::plan_add`）：`manifest::add_skill`/`add_mcp` 用 `toml_edit` 加一项，别的不动；再 `resolve_lock`（新项联网解析、存库）和 `sync_into`，一份计划，最后把标题改回「把 X 加进 Y」（`sync_into` 会改标题）。已在清单里的出一份没有变更的计划。
- **体检的处理进度**（M1-28）：`plan_finding` 的计划用 `PlanBuilder::finding` 记下发现编号，进 `Record.finding`。`doctor`/`rescan` 之后 `scanner::mark_handled` 按「这次扫描之后、状态仍是已应用」的记录标 `resolved` 和 `Finding.record`，`CheckupReport.progress` 是已处理 / 总数（尚未扫描的不算）。不另存状态，回滚自然回到待处理。
- **测试**：批 6 的端到端测试在 `materializer/sync/tests/batch6.rs`，共用上一层的临时主目录和冒充 GitHub 的仓库，钥匙串用 `MemoryStore`。
- **资产库页**（M1-42，`kernel/library_view.rs`）：`library_overview` 只读。「谁固定在哪一版」从已登记项目的锁算，链接 / 入库看项目里那一份是不是软链；全局层链到正本的算「全局层」。来源未知的行是扫描到的、`source` 为空、哈希和名字都不在库里、也没被锁住的 skill。版本存进来的时间从索引 `versions.added` 读（`Library::version_dates`）。
- **按版本开关的功能**：`apps/desktop/src/app/features.ts`。v0.1 的 `FEATURES.bundles` 为假，套装相关的按钮按它隐藏（M1-35 接着用）。
- **命令面板**（`components/CommandPalette.tsx`，开关在 `state/palette.ts`）：挂在 `AppShell`，`⌘K` 全局。要触发页面里的动作时用地址参数：项目页认 `?asset=`、`?tab=manifest|history`、`?do=sync`，资产库认 `?asset=`，活动页认 `?record=`、`?check=1`。页面按 `location.key` 判断是不是新的一次导航。
- **「谁在用」与最近活动**：`components/WhoBar.tsx` 的 `WhoButton`、`WhoList`、`RecentList`，全局页和资产库页共用；展开哪些行由页面记着，和选中无关。
- **弹层的焦点**（D-34）：新弹层用 `components/useDialogFocus.ts`（打开时焦点进第一个可聚焦元素、Tab 在里面转、关闭后还给打开前的元素）。变更计划、登记、命令面板都接了。
- **只读模式**：界面用 `useReadOnly()`（`ipc/queries.ts`）判断，「同步」和计划面板的「应用」据此变灰；内核在只读时本来就出不了写入计划。
- **外壳命令**：只做系统动作、不碰业务的放在 `src-tauri/src/commands.rs`，例如 `pick_directory`、`reveal_settings`（`open -R`）。
- **窗口按钮**：`tauri.conf.json` 的 `trafficLightPosition.y` 管上下，目标是 52px 一行的中线 26pt，现在是 x 20、y 28。按钮大小跟打包用的 SDK 走：CI 用 macOS 26 的 SDK，在 macOS 26 上按钮直径 14pt、间距 23pt、右缘到 80pt，中心正好 26pt（2026-12-24 实测），所以顶栏左侧留 92 / 94px；本机用旧 SDK 编出来的是老样式（12pt、间距 20pt），中心在 30pt。量之前先用 `vtool -set-build-version macos 13.3 26.5` 把 SDK 标记改成和 CI 一样，再跑 `pnpm window-shot`。
- **内核缓存与并发**：
  - `UsageCache`（`scanner/usage.rs`）：64KB 缓冲 + `memchr` 预过滤 + `std::thread::scope` 并行扫日志，按 `(mtime, len)` 缓存并带 2 秒 racy 窗口与时间窗口校验；只读模式（`Access::ReadOnly`）绝不落盘。
  - `DirHashCache`（`library/content.rs`、`scanner/fsutil.rs`）：`hash_and_inspect_dir` 单遍同时算目录哈希与脚本标记，目录状态树缓存带 2 秒 racy 窗口；`Kernel::apply` 写前核对仍走不缓存的 `State::read`，写后按前缀清 `dir_hashes` 与 `drift_cache`。
  - `JournalSnapshot`（`journal.rs`）：按 `(mtime, len)` 校验外部追加，写后增量更新，维护按事件类型位图与资产名倒排索引；SQLite 索引（`library/index.rs`）schema v2 建 `idx_versions_asset_seq (asset_id, seq)`，WAL 仅在 `open_rw` 开启，只读打开不创建也不写入数据库文件。
  - `Kernel.scan` 用 `RwLock<Option<CachedScan>>` 加独立 `scan_build` 锁：重扫在锁外构建再原子替换 `Arc<Scan>`，不阻塞并发读；`Watcher::start_with_paths` 仅按变更路径局部刷新 `DriftCache`（`refresh_drift_paths`）；`manifest_view` 单次按需读 `store.names()` 避免重复访问钥匙串；Tauri `.setup()` 把预热扫描与文件监听挪出主线程、上游检查延后 3 秒。
- **桌面端路由、失效与渲染不变量**：
  - **路由分块与测试**：`app/appRouter.tsx` + `app/routeChunks.ts` 懒加载 6 个次级路由并配悬停/空闲预取，`vite.config.ts` 拆 `vendor-react`/`router`/`query`；`app/router.tsx` 保留同步 `routes` 供单测同步断言。
  - **写后失效与事件合并**：`AppShell` 对 `kernel-event` 做 80ms 合并防抖，走 `ipc/queries.ts` 的作用域精准失效（`invalidateForKernelEvents` / `invalidateAfterWrite`）；`PlanHost` 与内联写入立即更新反馈并异步刷新，不阻塞关闭；短生命周期查询用 `TRANSIENT_GC_MS`（60 秒），「同步 · N」复用 `syncPlan` 缓存（`getOrFetchSyncPlan`）；`useSaveSettings` 仅在 `readOnly` 变化时失效业务查询。
  - **零重渲染交互与桌面快捷键**：双向悬停高亮走 `state/hover.ts` 直接切换 `data-hl` 属性（`useHoverHighlight`），吸顶阴影走 `components/useStickyShadow.ts` 切换 `data-stuck`，均不触发 React 重渲染；`ActivityPage` 筛选改客户端全量缓存过滤、`RollbackCard` 键盘预览带 120ms 防抖；Tauri 原生「显示」菜单经事件（`open-palette`、`toggle-sidebar`、`open-settings`）驱动 `AppShell`，全局快捷键（`⌘K`、`⌃⌘S`、`⌘[`/`⌘]`、`⌘1`–`⌘4`）在弹层打开或焦点在输入控件内时让行。
  - **共享决定卡片与截图定位守卫**：`components/ItemDecisions.tsx` 抽出 `DriftDecisionCard`、`UpdateDecisionCard` 与 `DriftDoneCard`，同时供 `ProjectPage`（`mode="stage"` + 轻双路 `onApplyNow`）与 `ActivityPage`（`mode="inline"` 就地处理）复用；`UpdateDecisionCard` 按 `item.id:from:to` 设内部 `key`，确保每次切换资产或目标版本都重新执行含脚本差异的必查复核门禁，且点击与 `⌘↩` 共用同一门禁；侧栏暂存徽标文案用「暂存 N」、登记弹窗提交按钮带独立 `aria-label="登记"`（`⌘↩` 键帽 `aria-hidden`），避免 `scenes.mjs` 宽松子串匹配撞车。
  - **多工具对比模式（D-45）**：`useUi.compareTools` 默认 `false`（保住单工具默认布局与基线对比），`ToolPicker` 经 `allowCompare` 按需开放「对比全部工具」开关；`ProjectPage` 与 `GlobalPage` 开启后经 `useQueries` 并行拉取全部 `support === "full"` 工具的数据并按 `(kind, canonicalName)` 合并并列展示状态点与差异高亮。
- **Phase 3 原子下沉、清单直改、CLI 与菜单栏（D-43～D-45）**：
  - **`Kernel::plan_demote_global`（D-43）**：单份跨项目原子变更计划同时把全局资产写入各选定项目清单/锁/同步文件并移出全局；`PlanBuilder` 维护 `planned_bytes` 与 `planned_secret` 对共享文件（如含密钥的 `~/.claude.json`）做同文件写入合并，各范围独立留快照并支持一键整笔逐字节回滚。
  - **清单核心声明直改与 CLI 一等公民（D-44）**：`ManifestEdit` 扩展 `SetVersion`、`SetBudget`、`Remove`，由 `manifest::apply_edits` 经 `toml_edit` 保注释改写并走 `Kernel::plan_sync_with` 重算锁与同步；CLI 全局 `--json` 直接序列化内核 DTO（`secret ls/set/rm --json` 仅输出元数据、绝不输出密钥值，守规则 9），`fangcun disable` / `enable` 复用同一 `ManifestEdit` 路径。
  - **窗口与启动（`src-tauri/src/{window,startup}.rs`）**：红色按钮和 `⌘W` 只隐藏主窗口，第一次时发 `close-hint` 事件并在设置里记 `close-hint-shown`；此时窗口已隐藏，界面的说明要常驻到用户关掉。内核打不开时弹错误窗口、点按钮退出；设置文件坏时只读打开，原因走 `settings_issue` 命令。
  - **菜单栏常驻与可选通知（D-45）**：`src-tauri/src/tray.rs` 内嵌 36×36（18pt@2x）单色「方中之方」模板图（常规与右上角待处理小圆点两态，`icon_as_template(true)` 自动适配深浅色），总数读 `overview().pending`，条目取体检里待处理的发现，和收件箱同一来源；扫描中写「正在扫描…」，读不到不写「一切正常」。点待处理项唤起主窗并发出 `"navigate"` 事件（`/inbox?finding=<百分号编码的编号>`）；`Settings.notify_drift` 默认 `false`（`#[serde(default)]` 兼容旧配置），仅在开启时用 `osascript` `on run argv` 参数化发送系统通知，零注入风险。

- **Antigravity 原生适配器与护栏 A–D（`adapters/antigravity.toml`、`materializer/{scope,jsonc,sync,global_remove}.rs`、`scanner/{collect,usage,checkup}.rs`）**：
  - **护栏 A（写入范围与内置只读）**：`scope.rs` 在检查 `Own/Project/Global` 前优先拒绝 `ALWAYS_DENIED_REL`（认证凭据、`.gemini/config/config.json`、`mcp_oauth_tokens.json`、`antigravity-cli/settings.json`、`settings.json` 等）、`read_only: true`（如 `.agent/skills`）与 `builtin:` 路径；`is_tool_config_dir` 阻止把 `~/.gemini`/`~/.codex`/`~/.claude`/`~/.agents` 登记为项目；`check_global` 阻止软链逃逸或指向项目内的全局目录误伤项目文件。
  - **护栏 B（JSONC 保注释编辑与零明文）**：`materializer/jsonc.rs` 采用基于字节跨度的 CST 修补 + 语义往返核对（递归拒绝重复键、拒绝有损丢注释重写、安全处理多字节 UTF-8 与截断转义）；Antigravity 缺少环境变量引用语法与个人层，同步绝不向 `.agents/mcp_config.json` 落盘明文密钥（跳过敏感变量并发诚实告警）；无法无损编辑的 JSONC 直接阻断整笔 `plan_sync` 事务且不提交账本。
  - **护栏 C（扩展凭据面与规则 9）**：`secrets.rs` 统一覆盖 `env`、`headers`、`oauth.clientSecret` 与 CLI 参数（`--token=...`、`--api-key val`、`-H "Authorization: ..."`、URL 凭据），`check_name` 永不回显输入且拒绝凭据前缀；远程 URL MCP 标 `adoptable: false`。
  - **护栏 D（指令、共享目录与 G8 `follows-symlinks = false`）**：`sync_instructions` 对 `IncludeSyntax::MarkdownAtLink` 绝不生成裸 `@AGENTS.md`，且同步指令前先做项目相对路径与逃逸软链校验；`global_remove.rs` 检查 `~/.agents/skills/` 等跨工具共享目录并合并告警受影响工具（Codex + Antigravity）与项目，禁止删除 `builtin:` 技能；因 Antigravity 阻断仓库外软链，`follows-symlinks = false` 使含 Antigravity 目标的项目默认采用 `vendor` 模式，显式选 `link` 时在 `plan_init` 与 `plan_sync` 均发告警。
  - **G1–G7 解析与会话统计**：支持四态/无效规则（`RuleTrigger` + `FindingCategory::InvalidRule`）、24,000 B 行边界截断、`SwitchShape::StringList`（`.agents/skills.json` `exclude`）、同层优先级按适配器声明序消歧（`~/.gemini/config/skills` > `~/.agents/skills`）、`disable-model-invocation: true` 手动技能计 `0.0k`、多目录 `[[sessions]]` 只读 `rusqlite` `conversation_summaries.db` + SIMD `transcript.jsonl` 流式扫描与 `UsageCache`。
- **规则 9 全链路脱敏、实时迁移与 Codex 跨模型审查安全加固**：
  - **结构化 AST 脱敏与 `inspect_observed`**：`secrets::redact_structured_text` 对 JSON/JSONC/TOML 按 AST 递归脱敏并叠加已知钥匙串明文表；`inspect_observed` 校验可信项目根、锚定白名单规范路径、屏蔽凭据目录与敏感文件、检查 `(dev, ino)` 与二次规范化防 TOCTOU，先对上限 1MB 的结构化配置完整解析脱敏再按 UTF-8 边界截断至 64KB（解析失败或超限拒绝展示）；`Change.diff` 省略 `~/.claude.json`、`library::diff::file_diff` 同步脱敏。
  - **明文密钥实时迁移与并发事务（`materializer/secret_migrate.rs`、`materializer/mod.rs`、`kernel/mod.rs`）**：`collect_hits_live` 强制实时重读目标配置文件（不信扫描缓存）；未接入项目支持原子完成接入 + 写入 `fangcun.toml`/`fangcun.lock`/台账 + 写入 `~/.claude.json` 个人层使后续连续 `plan_sync` 幂等不断连；`apply` 全事务由 `apply_lock` 串行化，`plan.id` 高 16 位编码单调代次防重开撞号；钥匙串写入带 `expected_hash` 乐观前置校验（碰撞或指纹变化返回 `StalePlan`）及文件写入失败时的钥匙串补偿回滚。
  - **快照安全与零 `remove_tree` 回滚（`materializer/{snapshot,rollback}.rs`）**：快照使用编码感知占位符（`«fangcun-secret-json:...»` / `«fangcun-secret-toml:...»`）无损支持任意长度与含引号/反斜杠密钥；持久化快照前运行 `find_unredacted_config_secrets` 阻断遗留未纳管明文；恢复时校验字节 SHA-256 与快照哈希一致并登记进计划脱敏表；彻底删除 `remove_tree()`，`implied` 路径纳入快照记录，含快照后用户新增文件的目录予以保留并告警（阻断级告警排在保留告警之前）；`Promote` 标记 `irrevocable_reason` 与 `revert_hint`，阻断假回滚。
  - **干跑零副作用、聚焦内容哈希校准与本地源重验**：`plan_adopt`、`plan_add`、`plan_drift(Promote)` 延后入库与 git 提交至 `apply`；`apply` 后静默刷新内存 `Scan`（不增记 `Checkup`）并记录 `manifest_stamps` 内容哈希指纹（`recheck_project` 精确检出同秒编辑与 `fangcun.lock` 删除）；`Sources::local_dir` 每次使用前通过 `validate_local_dir` 重验防事后替换软链逃逸；`Access::ReadOnly` 阻断 `check_upstream`、`search_assets(market=true)`、`fetch_github` 与漂移 `library.staging()` 导出。

## 还没定的工程选型

到那一步再定，定了记进 `DECISIONS.md`。

| 事项 | 用在哪 |
| --- | --- |
| SQLite 的库 | `library` 的索引 |
| git 的库，或直接调 `git` | `library` 的来源缓存 |
| ~~文件监听的库~~ | 已定：`notify`（FSEvents），见 DECISIONS 2026-11-21 批 5 |
| ~~钥匙串的库~~ | 已定：`security-framework`，见 DECISIONS 2026-11-21 批 4 |
| ~~token 估算的口径~~ | 已定：ASCII 每 4 字符 1 个，其余每字符 1 个，见 `estimator` |
| ~~内容哈希的算法~~ | 已定：SHA-256 十六进制，见 `scanner::fsutil::hash_dir` |
| 保留注释地改写 TOML 的库 | `manifest` 的写回 |
| ~~时间库~~ | 已定：不引入，`model::Timestamp` 自己换算 UTC |

需要人定的事在 `BACKLOG.md` 的「要人定」里。
