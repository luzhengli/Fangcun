# 决定记录

只追加，新的写在最上面。每条写：日期、决定、谁定的、原话或理由、影响到哪里。

人定的事记原话。Agent 自己做的取舍也记在这里，标明「Agent 定，待人确认」或「Agent 定，可逆」。

人定的结论同时写在 `product-design.md` 的 9.2 和 9.3 里，这里多记一份经过和选项。

---

## 2026-12-25 两个「添加」合成一个（人定）

- 起因：人走查时先是找不到「添加本地来源」，找到后说「说实话，两个添加按钮会让人很迷惑」。加完来源也看不到里面有什么，要自己输入 `local:来源名@技能名`。
- **选「合成一个『添加』（推荐）」**：弹窗加「本机目录」页签，选目录后直接列出技能，勾选、选项目、看变更清单、写入，目录自动记住。未选：「添加」改成下拉菜单（每次多点一下，加完仍找不到技能）；改名「管理来源…」并弱化（仍要先懂「来源」）。
- **Agent 定，可逆**：
  - 登记目录放进同一份变更计划，写入前不动 `sources.toml`；回滚时一起撤销。
  - 来源名留一个可改的输入框，不藏起来：清单里写的是这个名字，队友要用同一个名字才能对上。原目录还在时不能把名字改指到别处；原目录不在了可以，计划里写明。
  - 目录里有同名的几份时按路径区分，只能选一份，清单写 `path`。
- **「近 30 天使用」按触发次数数**（Agent 定，可逆）：以前按标记数，项目里有同名副本时写成「0 个项目」，和同一行的「只有 blog、shop 触发过」矛盾，还会把按钮给成「收录并移出」。
- **影响**：设计文档 6.1、9.3；ARCHITECTURE；命令行的提示文字。

---

## 2026-12-24 窗口按钮按 CI 打包的样式定位（Agent 定，可逆）

- `trafficLightPosition.y` 从 24.25 改为 28，顶栏左侧留白从 80 / 82px 改为 92 / 94px；`DESIGN.md` 4.3 的数字同改，目标（对齐 26pt 中线、不压任何内容）不变。
- 起因：在 CI 打的包里实测，绿色按钮压住「方寸」印章、按钮偏上 3.75pt。原来的数是按算法推的，记着「没实测」。
- 只照顾 macOS 26：更早的系统会偏下约 4pt，不重叠（V1-52）。

---

## 2026-12-24 换回实体文件：命令名与桌面入口（人定）

- **命令名**：选「保留 eject（推荐）」。未选：`unlink`（容易误会成只删软链）、`restore`（和还原锁定版、换机器还原混）、`uninstall`（不删方寸本身）。
- **桌面入口**：选「设置里加入口，v0.1 就做（推荐）」。未选：设置里只放说明和复制命令；推到下一版。起因是只装桌面应用的人卸载前要先装命令行，不做就删 `~/.fangcun` 会断链。
- **Agent 定，可逆**：放在设置最后一组「卸载准备」，只有全部换回，不能选单个；弹窗写明再同步会重新变成软链（测试实测如此）。文案由 `agy` 起草，核对后改了三处。
- **移出管理列表的项目**（Agent 定，可逆）：软链可能还指向资产库，但它不在写入范围里，不放宽范围去改，只列出位置、提示重新接入后再换回。之前会漏掉并说「没有要换回的」。
- **影响**：设计文档第 5 节、6.1、9.3；README「卸载」。

---

## 2026-12-24 两轮代码审查的裁决（Agent 定，可逆）

- **结果**：`agy` 审两轮，第一轮 54 条、第二轮 20 条。逐条核对源码、先写失败测试再修。不成立的一条：Homebrew `depends_on macos: :ventura`，现在的裸符号就是「及以上」，不改。
- **`fangcun eject`** 几个范围合成一份计划，全部换回或全部还原。取代「每个范围一份计划」。
- **写回源仓库**：只动提交清单里的文件；改动落在源仓库的软链或子模块上时整项拒绝；被忽略的文件不写回，提示换台机器还原时会对不上。应用前重算清单，和预览不同就作废。
- **同名密钥值不同**（移出全局、接入项目）：停下并写明两处，不替人选。收录 MCP 不改原配置，只提示。
- **`oauth` 里哪些算密钥**：键名或值像密钥才算，`clientId` 和网址不算。体检、迁移、移出全局、快照同一口径。
- **需要手动处理的明文挡住写入时**，只改报错写明怎么办；不让同步自己把值存进钥匙串。
- **像密钥的输入**不发给 skills.sh，报错里也不回显；当前目录有同名目录时不拿去搜索，报错写明另一种写法。
- **移出全局、下沉**按全部检测到的工具合并在用项目；有工具的记录读不到就不能继续，没有记录的只写明、不禁止。
- **记录写不进时**一个文件都不写；资产库索引等文件和提交都写成了才记。

---

## 2026-12-24 v0.1 界面收口的取舍（Agent 定，可逆）

- **文案**：`agy` 起草 161 条，核对后采纳 142 条。保留「下沉」「全局税」「零遥测」「去全局页」「事前自动备份」，这些是设计文档或人选定的说法。界面里「去资产库查看」改「去技能库查看」，项目的「登记」改「接入」，「台账」改「记录」，「备份并移出」改「收录并移出」。最后一批（界面收口和审查修复新增的）也送 `agy` 审过，21 条意见采纳 18 条。
- **项目页「待处理」只数体检列出的项**，和收件箱、侧栏同一个来源；体检没读到时写原因，不写「没有」。筛「待处理」时不列只读项。
- **「共享目录」只算本机装了的工具**，否则装不装别的工具都会让每个 skill 标成共享。
- **重复副本内容各不相同时**写「内容各不相同」，不再写「1 份内容相同」。
- **`fangcun enable`** 名字在停用列表和全局层里都找不到就报错并给相近的名字；本来就没停用的照常成功。

---

## 2026-12-23 v0.1「说的和做的一致」：四个 Wave 与七件取舍（人定）

- **起因**：人要求以「交付真实用户开箱即用的首个发行版，易用性优先」为目标重审全部能力。六份只读诊断（内核、命令行、界面链路、视觉、外部调研、发行）回齐后，主会话独立重跑了关键项，结论是：视觉不必换设计系统，问题集中在「提示和实际不一致」。根因是示例数据比真实内核更完整，前端测试与截图都用示例数据，所以全绿也没暴露。
- **型号**：本次由人指定主模型 Opus 5.6 high、子模型 Sonnet 5.6 high，只覆盖本次，`AGENTS.md` 的协作表不变。
- **人定，一件一件问的**：
  1. 收件箱样式：「列表加一行结论（推荐）」。顶部一行结论，按类别分组，处理后停在原处；撤掉四张量化卡、进度条、1.5 秒自动跳转（推翻 D-35 里保留量化卡的部分）。未选：按设计文档补齐；只修数据。
  2. 关闭窗口：「隐藏到菜单栏（推荐）」。`⌘Q` 才退出，第一次关窗提示一次。未选：直接退出；设置里可选。
  3. 三家工具图标（R-07）：「通用图标加名称（推荐）」。未选：保留并声明归属；先申请许可。推翻 2026-11-21「先用近官方版」。
  4. 处理本地已改的默认选项：「默认不选（推荐）」。未选：默认还原锁定版；维持默认写回源仓库。
  5. 收录后项目里留什么：人先问「这里就不能本地保留到主目录，然后提交时也围绕主目录提交么」。实测 git 只提交软链的路径，不提交主目录里的内容；用钩子强塞实体内容后 `git status` 一直有改动，切分支后软链变回实体。按人的想法重拟后选「跟随项目同步方式（推荐）」：本机软链的项目放软链，改动提交到主目录里的 skill 仓库；拷入仓库的项目放实体拷贝。没有别人能拉到的来源时先提示。
  6. 桌面操作：人问「可以用antigravity走一遍么」，查明 `agy` 自带操作本机应用的代理后选「以后都改用 agy」。`AGENTS.md`「Computer use」从 Codex 改为 `agy`。
  7. 开工：「补充下，涉及到产品文案请交给 antigravity Gemini 4 neon high。然后请你开工连续做完吧。」四个 Wave 连着做，后一个 PR 叠在前一个上，合并和发版由人决定。
- **人补充的**：「代码实现后调用antigravity(agy命令行)选择 gemini 4 neon high 模型进行代码审查，最多两轮。」文案和桌面走查不计入这两轮。
- **Agent 定，可逆**（方案里列给人看过，人没有异议）：
  - `fangcun rollback N` 按提示里的快照号撤销那一条；推翻 2026-11-19 的编号语义。
  - 迁移密钥时不再删除 `headers`、`oauth.clientSecret`：目标工具读得了引用的改成引用，读不了的不动文件，只提示手动处理。
  - 没装的工具不参与「分发不齐」。
  - v0.1 不做：新动效、右键菜单、窗口位置记忆、应用内新版本提醒、命令行迁移密钥与绑定来源（报错时指向桌面应用）。
- **影响**：设计文档 F1、6.1、6.2、6.10、9.3；`AGENTS.md`、`docs/WORKFLOW.md`、`.harness/`。

---

## 2026-12-18 短期清理与编译产物/多 worktree 磁盘长期治理（人定方向，Agent 定实现，可逆）

- **人说**：「当前项目是否存在磁盘占据较大的问题」「都要做，短期治理和长期治本。」
- **实测诊断**：Git 跟踪源码仅 6.25 MB，但三份独立 worktree 关联目录合计占约 14.9 GB（主仓库 4.9 GB + `wobbegong` 7.5 GB + `stickleback` 2.3 GB + `~/.fangcun` 148 MB），其中三份 `target/` 共 13.9 GB；系统盘仅余 ~23–24 GiB。主因有三：已合入且干净的闲置 worktree `stickleback` 与主仓库旧 `target/release` 未清；macOS 默认 `split-debuginfo = "unpacked"` 导致同一活跃哈希每轮增量编译新增 256 个 `*.rcgu.o` 且永不清理（`wobbegong` 中 `fangcun_core` 5 个哈希堆积 17,152 个 `.rcgu.o` 占 2.2 GiB，加上 `incremental/` 多轮会话占 2.6 GB）；`clean-stale.mjs` 的 15 GB 单仓阈值偏高且不感知 `target/release` 与多 worktree 叠加体积。
- **短期治理（已执行）**：
  - 删除已合并 `main` 且工作区干净的 `stickleback/target`（2.3 GB → 246 MB，保留目录以免破坏 Orca worktree 管理）；
  - 对活跃且有 11 处未提交改动的 `wobbegong` 执行 `cargo clean --workspace --locked`（保留第三方依赖缓存与全部未提交改动，`wobbegong/target` 7.2 GB → 1.2 GB）；
  - 清空主仓库未跟踪 `apps/desktop/screens/`（24 MB）与旧 `target/`（`cargo clean --locked` 重建验证），并执行安全 `git gc`（`.git` 34 MB → 14 MB）。系统盘可用空间由 24 GiB 升至 32 GiB。
- **长期治本（Agent 定，可逆）**：
  - **根 `Cargo.toml` `[profile.dev]` 增加 `split-debuginfo = "packed"`**：实测 `rustc 1.97.1` on `aarch64-apple-darwin` 下，`packed` 对 `.rlib` 不遗留散落 `.rcgu.o`（`.rcgu.o` 归零）、对二进制/测试原地覆写 `.dSYM`（8 条日常命令后稳态 `target/debug` 为 4.0 GiB / 4.3 GB，全部 `.dSYM` 合计约 397 MB）且 `RUST_BACKTRACE=1` 仍保留完整 `文件:行号`；未选 `split-debuginfo = "off"`（会丢失行号，违背 W-42 约定）。
  - **不设共享 `CARGO_TARGET_DIR`**：保留各 worktree 独立 `target/`，避免多会话并发编译锁竞争、路径哈希抖动及破坏 CI/脚本对仓库内 `target/` 的假定。
  - **升级 `tools/clean-stale/clean-stale.mjs`**：单仓 `LIMIT_GB` 从 15 降为 6，新增全部非 `.orca-preparing/` worktree 合计阈值 `TOTAL_LIMIT_GB = 10` 及 7 天未更新的 `target/release`（≥ 0.5 GB）提醒（仍只提醒不自动清，守 2026-12-03 人定）；清理阶段新增活跃哈希旧批次 `*.rcgu.o` 清理、存活 `incremental/` 内 `*-working`/旧 `s-*` 会话/孤立 `.lock` 清理，以及可选 `--release` 清理。
- **影响**：`Cargo.toml`、`tools/clean-stale/clean-stale.mjs`、`docs/{ARCHITECTURE,DECISIONS,BACKLOG,WORKFLOW}.md`。

---

## 2026-12-18 收件箱「重复副本」收录对话框按入口换文案（人定，H-18）

- 人定原话：「A」。选项 A：同一个对话框按入口换文案，从重复副本进来时标题「收录 X 到资产库」，说明「N 份副本归并为 M 份正本，原位置换为受管软链，事前自动备份」，按钮「确认收录」。未选：B 单开对话框逐位置列替换/跳过；C 改用通用 PlanHost 预览。
- 实现：`BackupKeepModal` 带 `findingId` 时换标题、说明、按钮与完成提示；说明里的「N 份副本归并为 M 份正本」取自内核计划标题；共享目录提示只在全局入口显示（重复副本的共享目录告警由计划备注给出）。
- 影响：`apps/desktop/src/components/modals/GovernanceModals.tsx`；设计文档 9.3。

---

## 2026-12-18 「重复」体检项没有可收录副本时不亮一键按钮（Agent 定，可逆）

- 起因：人截图反馈，收件箱里 self-harness「5 份副本」点收录后报「没有找到：self-harness 没有可以收录的副本。不在写入范围里：…」。5 份里 2 个已登记项目的 4 处是指向仓库内 `self-harness/` 源目录的软链（按 5 节「软链到本地 skill 仓库的不动」跳过），另 3 份在未登记项目里（不在写入范围）。体检却按编号无条件标 `ready`。
- 取舍：体检照报重复（事实不变），但用收录同一套分拣复核；一份都收录不了时 `ready = false`，说明写跳过的两类数量，动作改为「去资产库查看 →」，与 6.2「不能在本页一键改动的发现提供情景化直达入口」一致。收录报错改用 `Blocked`，列全两类原因与路径。
- 人回复「ok」同意按此修内核；收录对话框文案不符另列 H-18 等人定。
- 影响：`materializer/adopt.rs`、`kernel/library_ops.rs`、`kernel/mod.rs`、`InboxPage.tsx`、CLI `doctor` 输出；M1-55。

---

## 2026-12-14 撤销 Wave 3 新增动效，恢复即时零卡顿交互（人定）

- **人定原话**：「算了，把你刚加的动效取消吧，我反而觉得交互变卡了。」
- **处理与保留边界**：
  - **全部取消 Wave 3 Item 4 新增动效**：移除 `base.css` 中新增的 8 个退场/弹出/切页动画与 `filter: blur()` 关键帧、`.fc-stagger` 错峰列表入场、`.fc-origin-*`；移除 5 个页面的 `animate-fc-page-enter`（及 `ProjectPage` 引发整棵正文树重挂的 `key`）、列表与抽屉/命令面板的 `.fc-stagger`；`UnderlineTabsList` 与 `SegmentedFilter` 还原为零 `MutationObserver`/`ResizeObserver` 的纯 CSS 即时切换；`Dialog`/`Sheet`/`DropdownMenu`/`InfoPopover`/`ToastHost`/`ApplyDock` 取消在 `backdrop-filter` 磨砂层上叠加进退场位移动画与退场延时（`ToastHost` 140ms 关闭计时、`ApplyDock` CSS Grid 折叠）；取消 `Switch` 按压拉伸、`Button`/`Sidebar`/`ChoiceCard`/`SearchInput`/`WelcomePage` 按压缩放与 `BudgetStrip` 弹出/悬停放大。
  - **完整保留 Wave 3 其余 4 项与规范**：固定顶栏槽位（`AgentDropdown` `140×28px` + `SearchInput` `184×28px` 跨页 0px 偏移）、紧凑搜索框、无左彩条的 `NoticeRow`/`Callout`、三档动态磨砂材质（`fc-glass-*` + 滚入折射架构 + 系统深色 `@custom-variant dark`）与 Google `DESIGN.md` 双层正本（同步更新第 7–9 节与 Front Matter）。
- **影响**：`DESIGN.md`、`apps/desktop/src/styles/{base.css,tokens.test.ts,designGuard.test.ts}`、`apps/desktop/src/components/ui/{Tabs,Dialog,Sheet,DropdownMenu,InfoPopover,Toast,Switch,Button,Card,SearchInput}.tsx`、`apps/desktop/src/components/modals/{CommandPalette,WorkflowModals}.tsx`、`apps/desktop/src/shell/{Sidebar,AppShell.test}.tsx`、`apps/desktop/src/pages/`、`docs/{STATUS,DECISIONS}.md`。

---

## 2026-12-13 Wave 3 桌面端精致度精修：顶栏固定槽位、紧凑搜索框、提示卡重构、丝滑动效、动态磨砂与 Google `DESIGN.md` 规范（人定）

用户基于 Wave 2 实机体验提出 5 项界面精修与 1 项规范对齐需求（附 `AgentDropdown` 与左彩条提示卡 2 张参考图），拍板落地如下：

- **人定（Item 1：跨页面复用控件位置零跳动）**：
  - `PageHeader`（`apps/desktop/src/shell/PageHeader.tsx`）确立统一右侧固定槽位顺序：`[right 页面操作] | [agentSlot] [searchSlot]`，全部顶栏控件统一锁定 **`28px`** 高度（匹配 `52px` macOS Sequoia 顶栏 `12 + 28 + 12` 光学居中）。
  - `AgentDropdown` 固定 `h-[28px] w-[140px]`（`align="end"`）挂载于 `agentSlot`，在 `ProjectPage`（任意项目/工具）与 `SharedPage`（全局默认）间及侧栏收放时实现 `Δx = 0.0px`、`Δy = 0.0px`、`Δw = 0.0px`。
  - `SearchInput` 固定挂载于最右 `searchSlot`（`w-[184px] max-[1024px]:w-[156px]`），彻底消除原在内容工具栏中随预算条与提示条上下跳动（`y=66/124/225`）的问题。
- **人定（Item 2：缩小并精炼 `SearchInput`）**：
  - 由 `260×32px` 收紧至 **`184×28px`**（`text-[12px]`、`12.5px` 前置放大镜、`18×18px` 清空 `×`、`Esc` 清空/失焦），兼顾精炼密度与完整可用性。
- **人定（Item 3：摒弃厚重左彩条 + 圆点提示卡，重构 `NoticeRow` / `Callout`）**：
  - 全量移除 `border-l-[3px]` / `border-l-[2.5px]` 左彩条与冗余 `StatusDot` 双重编码；新增 `--ok-border` / `--info-border` 与 `AlertTriangleIcon` / `AlertCircleIcon` / `CheckCircleIcon`，统一为全周 `1px` 语义细描边 + 轻透语义底面 + 顶部对齐 `20×20px` 图标徽章（`density="default"` `rounded-md`，`density="compact"` `rounded-sm` 裸 `14px` 图标，替换 `ApplyDock` 两处手写提示条与 `ProjectPage` 冲突卡）。
- **人定（Item 4：引入克制 macOS 级丝滑动效体系）〔2026-12-14 推翻〕**：
  - 吸收 Emil Kowalski / Rauno Freiberg / Linear / Apple HIG 流体原则：将受控 `fc-*` 白名单扩至 14 个（补齐退场比入场快 ~30% 的 `fc-fade-out` / `fc-scale-out` / `fc-slide-out-right` / `fc-slide-down` / `fc-popover-in` / `fc-popover-out` 与 `fc-page-enter` / `fc-pop`）；落地 `UnderlineTabsList` 与新 `SegmentedFilter` 的 GPU 滑动指示器、`.fc-stagger` 封顶 8 项错峰入场、`Switch` 滑块按压延展、`ApplyDock` CSS Grid 手风琴与 `ToastHost` 退场动画；`@media (prefers-reduced-motion: reduce)` 归零 `animation-delay` 与时长。
- **人定（Item 5：引入三档中性动态磨砂玻璃效果 `backdrop-filter`）**：
  - 新增 7 个 4 象限对称零紫玻璃 token（`--glass-{header,side,raised,panel,pop,highlight}` + `--shadow-glass-float`）与 3 档工具类（`fc-glass-bar`、`fc-glass-float`、`fc-glass-modal`）及 `.fc-scroll-pane`（`scrollbar-gutter: stable`）；全部 5 页重构为滚动容器包住 `sticky top-0` 半透明 `PageHeader` 的滚入折射架构，`Sidebar`、`ApplyDock`、`DropdownMenu`、`InfoPopover`、`ToastHost`、`ModalDialog`、`Sheet`、`ReadOnlyBanner` 同步接入磨砂材质，并补齐 `@media (prefers-reduced-transparency: reduce)` 实色回退与 `@custom-variant dark` 对 macOS 系统深色模式（`prefers-color-scheme: dark`）的 4 象限覆盖。
- **人定（`DESIGN.md` 遵循官方 Google `DESIGN.md` 规范）**：
  - 重写根目录 `DESIGN.md` 为 Google Stitch `DESIGN.md` 双层格式（机读 YAML Front Matter `spec: "google-design-md/1.0"` + 9 个标准 `##` 章节），并与 `tokens.test.ts` 自动强检同步。
- **影响**：`DESIGN.md`、`apps/desktop/src/styles/{tokens.css,base.css,tokens.test.ts,designGuard.test.ts}`、`apps/desktop/src/components/{Icons.tsx,ui/,modals/}`、`apps/desktop/src/shell/`、`apps/desktop/src/pages/`、`docs/{STATUS,DECISIONS}.md`。

---

## 2026-12-13 Wave 2 真机视觉与交互精修：独立展示全局 Skill 与「墨格 2.0 · Ink & Mineral」零紫设计系统（人定）

用户实机运行 macOS Tauri 桌面应用后，针对 10 处体验与视觉问题（附 7 张实机截图）拍板调整，核心两项产品与设计决策固化如下：

- **人定（Item 1：全局 Skill 一律独立展示，禁止按前缀折叠合并）**：
  - `crates/fangcun-core/src/global.rs`（`global::overview()`）与 `crates/fangcun-core/src/resolver/mod.rs`（`effective_context`）停止调用 `group_global_skills` 将 `lark-*` 等同来源/同前缀技能折叠成单行；每一项全局 skill 均独立展示为单独一行（`count: 1`、独立名称/常驻/触发与单行停用控制）。
  - 保留 `global_remove.rs` / `plan_demote_global` 的通配批量兼容（供 CLI 与多选下沉使用）及 `scanner/checkup.rs` 体检全局税汇总，避免误伤 CLI 兼容性。
- **人定（Item 10 + Items 2–9：彻底移除紫色系，确立「墨格 2.0 · Ink & Mineral」设计系统并固化至仓库根目录 `DESIGN.md`）**：
  - **色彩体系**：废止旧钴靛/紫（`#2F54EB`）与紫色外部标签（`#7C3AED`），参考 Vercel Geist / Linear / Raycast / Radix Colors / Apple macOS HIG，确立零紫「墨格 2.0」：纸炭中性阶梯表面 + **徽墨主行动色**（`--cta: #171717` 浅 / `#F2F2F0` 深，用于主按钮与品牌印章）+ **石青绿唯一强调色**（`--accent: #0F766E` / `#2DD4BF`，Hue `173°–176°`）+ **古铜褐**（`--unk` 替代旧紫）；清空整个 `210°–345°` 紫/蓝紫/紫红色相带，由 `tokens.test.ts`（校验 `DESIGN.md` 与 `tokens.css` 1:1 同步）与 `designGuard.test.ts`（Zero-Purple HSL Guard）机器守卫。
  - **macOS 窗口外壳与交互精修**：
    - 侧栏与全部 5 页顶栏统一锁高 `h-[52px] box-border border-b border-line`（`shell/PageHeader.tsx`），实现跨栏底线 0.0px 对齐；
    - Tauri Overlay 模式下预留左上角红绿灯安全区（`x: 0..78px` 零碰撞，`ReadOnlyBanner` 下沉挂载至 `PageHeader` 52px 顶栏之下，兼保顶栏对齐与零遮挡）；
    - 侧栏与全部 5 页 52px 顶栏加 `data-tauri-drag-region` 实现全顶栏顺畅拖拽，交互按钮保持 `fc-no-drag`；
    - 桌面端（`>= 960px`）支持可折叠侧栏（按钮 + `⌘\` / `⌃⌘S` / Tauri `"toggle-sidebar"` 菜单事件），折叠后主区顶栏左留安全区展示展开按钮；
    - 全站 5 页及弹层统一使用 32px `SearchInput`（宽 `260px` 防占位文案裁切、前置图标、清空 `×`、`Esc`）；
    - 设置按钮改用标准 Lucide 6 齿齿轮 SVG（替旧太阳图标）；侧栏「最近发现」改用极简 `FolderPlus` 图标替重复 `接入` 胶囊；
    - 落地受控 `fc-*` 丝滑动效体系（`ease-out-quart` / `ease-out-expo`，遵循 `prefers-reduced-motion: reduce`）。
- **影响**：`DESIGN.md`（新增，仓库根目录）、`crates/fangcun-core/src/{global.rs,resolver/mod.rs}`、`apps/desktop/src/{styles/,components/ui/SearchInput.tsx,components/Icons.tsx,shell/,pages/,ipc/fixtures/store.ts}`、`docs/{ARCHITECTURE,DECISIONS,STATUS}.md`。

---

## 2026-12-13 方案 B 终版重构、Antigravity 原生支持、Tailwind CSS v4 与 Codex 跨模型审查加固

本轮落地「方案 B 终版（Round 2 Final）」全栈重构、Antigravity 原生完整支持（第三完整支持工具）、Tailwind CSS v4 + Radix UI 组件底座（零 `.module.css`）、全部 P0/P1 安全与一致性修复，以及单轮 Codex `gpt-6.3-astra`（`high`，只读）跨模型审查的 22 项阻断级与关键建议加固。

- **人定（2026-12-13）**：
  - **方案 B 终版三空间重构**：主导航收敛为「收件箱 / 全局与技能库 / 时光机 + 我的项目（含可折叠最近发现）」，采用 46px 紧凑预算条（`BudgetStrip`）、440px 右侧详情抽屉（`DetailDrawer`）、居中浮层设置（`⌘,` 开关）、圆形 `ⓘ` 贴边气泡与三档风险分级写入（底部待写草稿栏 `ApplyDock` / 居中确认弹窗 / 不可撤销外部 `git revert` 指引）；**推翻 D-45 前半项「全工具对比视角」**，工具栏收敛为简洁单工具 `AgentDropdown`（Claude Code / Codex / Antigravity），跨工具近 30 天使用在抽屉 `tool_usage` 展示，保留 D-45 菜单栏常驻脉冲与系统通知开关。
  - **Antigravity 原生完整支持（`support = "full"`）**：作为第三完整支持工具与 Claude Code、Codex 并列，完整落地 G1–G8 引擎扩展与护栏 A–D；经隔离 `HOME` 下 `agy 1.5.30` 实测与官方变更日志确认 Antigravity 阻断仓库外软链逃逸，设 `follows-symlinks = false`，含 Antigravity 目标的项目默认使用 `vendor`（拷入仓库）模式。
  - **Tailwind CSS v4 + Radix UI 组件底座（macOS 13.3+）**：引入完整 Tailwind CSS v4（`@tailwindcss/vite`、`@theme inline` 清空默认色板与动效锁死「墨格」token，零 `.module.css`）与 shadcn/ui 风格 `components/ui/` 原语，升级最低系统版本至 macOS 13.3+（`minimumSystemVersion: "13.3"`、`build.target: "safari16.4"`、Homebrew cask `>= :ventura` + caveats），由正向白名单 `designGuard.test.ts` 与 `tokens.test.ts` 守卫。
- **Agent 定，可逆（Codex `gpt-6.3-astra` 跨模型审查单轮加固取舍）**：
  - **B21（`AddAssetModal` 移除空路径「仅存技能库」选项）**：真实内核尚未提供「只入库不加进项目」用例（`M1-45`），故移除仅在 fixtures 可用的空路径分支，0 项目时引导用户先接入项目；待 `M1-45` 落地真实内核用例后恢复。
  - **B20（`UpgradeModal` 锁定触发项目复选框）**：`plan_sync_with(root, [Upgrade])` 语义上必然升级触发项目 `root`，将当前项目复选框锁定为已勾选不可取消，并按精确 `from→to` 版本键绑定脚本必查门禁。
  - **B01/B05（`inspect_observed` 先完整解析脱敏再 64KB 截断）**：结构化配置（`.json`/`.jsonc`/`.toml`）读盘上限 1MB，先完整 AST 脱敏（叠加已知钥匙串明文表与 `--flag value` CLI 参对）再按 UTF-8 字符边界截断至 64KB；畸形或超 1MB 配置拒绝展示原始内容，杜绝截断破坏语法或边界半截密钥泄露。
  - **B07/B15（快照阻断未纳管明文、编码感知占位符与零 `remove_tree` 回滚）**：快照落盘前经 `find_unredacted_config_secrets` 阻断遗留未纳管明文；使用 `«fangcun-secret-json:...»` / `«fangcun-secret-toml:...»` 无损支持任意长度与引号/反斜杠密钥并校验恢复 SHA-256；彻底删除 `rollback.rs` 的 `remove_tree()`，将 `implied` 路径纳入快照，含快照后用户新增文件的目录予以保留并发出告警（阻断级告警优先于保留提示展示）。
  - **B12/B16（计划代次隔离、`apply_lock` 与钥匙串乐观并发/补偿）**：`plan.id` 高 16 位编码单调 `Kernel` 代次防 `reopen()` 撞号；`apply` 全事务由 `apply_lock` 串行化；钥匙串写入前核对存在性/哈希指纹（不符返回 `StalePlan`），文件写入失败时补偿还原钥匙串条目。
- **影响**：`crates/fangcun-core/`、`crates/fangcun-cli/`、`adapters/antigravity.toml`、`apps/desktop/`、`packaging/homebrew/fangcun-cask.rb.tmpl`、`biome.json`、`docs/{product-design,ARCHITECTURE,DECISIONS,BACKLOG,STATUS}.md`、`.harness/{rules,oracles}.json`。

---

## 2026-12-13 D-42 至 D-45、H-15、H-17（人定）

人对 `docs/BACKLOG.md`「待人处理」中的六项设计/流程议题（`D-42`、`D-43`、`D-44`、`D-45`、`H-15`、`H-17`）全部拍板选 **A（推荐）**，并要求先锁进文档、立即推进 `D-42`～`D-45` 实现。

- **D-42（选 A：活动页待处理就地决策 + 项目页轻双路）**：保留活动页骨架不变，在待处理检查器直接嵌入「本地已改 / 可更新」决定卡片（支持就地 `⌘↩` 处理并保留「在项目页打开」次链接）；同时给项目页停用与升级提供「加入计划 / 立即应用」轻双路，两者均经变更计划预览与快照落盘。
  - 未选：B（新增顶层「待办收件箱」页、活动页退回纯只读时间线）；C（维持活动页只跳转、仅加快捷键循环）。
- **D-43（选 A：新增 `plan_demote_global` 全局下沉到项目清单）**：v0.1 新增内核 `plan_demote_global` 与命令行 `fangcun remove <资产> --global --move-to <项目…>`，全局页对「少数在用」提供「下沉到在用项目…」（默认预选近 30 天用到的项目），单份跨项目原子变更计划同时写入各项目清单并移出全局、各留快照，一键回滚整体还原；待 v0.2 套装开放后与「转成套装…」共存。
  - 未选：B（v0.1 提前解锁无独立页面的最小套装写入）；C（维持 M1-35 现状，v0.1「少数在用」保持纯只读）。
- **D-44（选 A：CLI 全局 `--json` + `disable`/`enable` 与桌面端清单核心声明直改）**：命令行补齐全局 `--json`（直接序列化现有内核 DTO）与 `fangcun disable` / `enable`；桌面端检查器与项目卡片开放最高频三项清单声明直改（版本策略「固定 / 跟随」、项目预算、从清单移除），均经 `toml_edit` 保注释改写与变更计划预览落盘。
  - 未选：B（仅补齐命令行，桌面端清单纯只读配外部编辑器打开）；C（桌面端清单页签内置完整 TOML 文本编辑器）。
- **D-45（选 A：项目/全局全工具对比视角 + 菜单栏常驻待处理脉冲提前入 v0.1）**：默认保持单工具聚焦，在 `ToolPicker` 提供「对比全部完整支持工具」切换（列表增加紧凑多工具状态点暴露缺失与同名冲突）；同时将 6.1 菜单栏单色模板图标与待处理小圆点提前落地至 v0.1，点击深链直达对应决定卡片，设置页增加可选「本地改动系统通知」（默认关闭）。
  - 未选：B（仅落地菜单栏常驻图标，页面保持纯单工具）；C（两项均延后至 v0.2）。
- **H-15（选 A：仅给第 5 节验收与第 6 节各页要求编号）**：保留设计文档正文叙述风格原样，仅给第 5 节验收（`R5-01`～`R5-07`）与第 6 节各页要求（`R6.1-01`～`R6.10-10`）加稳定编号，供测试与判官追溯（配套 `W-35`）。
  - 未选：B（整份改写为纯规格书格式）；C（不编号，继续靠 `find` 与人工检索）。
- **H-17（选 A：先完成 R-06 真机走查再发布 v0.1.0）**：在 `TAP_TOKEN`（`H-16`）就绪并完成 `R-06` 真机走查后，再推 `v0.1.0` 正式发版。
  - 未选：B（先发版再在正式包走查）；C（先发 `v0.1.0-rc.1` 预发布）。
- **影响**：`docs/product-design.md`（第 5 节、6.1–6.10、第 8 节、9.3）、`docs/BACKLOG.md`（结项上述 6 条并登记 `M1-49`～`M1-52` 与推进 `W-35`）、`docs/STATUS.md`，以及随之展开的 `D-42`～`D-45` 全栈实现。

---

## 2026-12-13 性能与交互帕累托优化（Agent 定）

本轮围绕「首次加载/重扫延迟」「交互摩擦」「渲染与包体积」实施全栈优化（工作树暂未提交，待人审阅 diff）；全部改动均严格遵守 `docs/product-design.md` 与既定视觉 token，四项涉及产品边界演进的结构性提案已另立为 `docs/BACKLOG.md`「待人处理」`D-42`～`D-45`。

- **Agent 定，可逆（Rust 内核与外壳）**：
  - 引入 `memchr` 作为 `fangcun-core` 直接依赖（零新增传递依赖，原已在锁文件中），用于扫描会话日志前的 SIMD 预过滤，并配合 64KB 缓冲、`std::thread::scope` 并行扫与 `(mtime, len)` + 2 秒 racy 窗口缓存（`UsageCache`）；只读模式（`Access::ReadOnly`）严禁写缓存文件，保持不创建 `~/.fangcun` 契约。
  - 目录哈希与脚本检测合并为单遍 `hash_and_inspect_dir` 并加 stat-tree `DirHashCache`（2 秒 racy 窗口）；`Kernel::apply` 写前核对刻意绕过缓存直读磁盘 `State::read`，写后按前缀清理缓存，确保写入安全零折损。
  - SQLite 索引从 schema v1 幂等升至 v2 增加 `idx_versions_asset_seq (asset_id, seq)`，并仅在 `open_rw` 开启 WAL + `synchronous=NORMAL` + `temp_store=MEMORY`；只读路径坚持 `SQLITE_OPEN_READ_ONLY` 且库文件不存在时直接返回空，绝不触发磁盘写。
  - `Kernel.scan` 改为 `RwLock<Option<CachedScan>>` + 独立 `scan_build` 锁，重扫在锁外构建再原子替换 `Arc<Scan>`，并发读零阻塞；文件监听改按路径增量刷新 `DriftCache`（`Watcher::start_with_paths` / `refresh_drift_paths`）；`manifest_view` 单次按需取 `store.names()` 保持规则 9 钥匙串卫生；Tauri `.setup()` 把预热扫描与监听移出主线程并将上游检查延后 3 秒；补全 macOS 原生「显示」菜单（`⌘K`、`⌃⌘S`、`⌥⌘0`）。
  - 修复 `fangcun-cli` 两处文档/输出滞后：`commands.rs` 去掉 `duplicate:` 前缀直接输出可执行 `fangcun adopt <名称>`，并移除过时的 M0 提示。
- **Agent 定，可逆（桌面端架构与交互）**：
  - 路由拆分为 `app/appRouter.tsx`（6 个次级路由懒加载 + `app/routeChunks.ts` 悬停/空闲预取）与 `app/router.tsx`（保留同步 `routes` 供单测同步断言）；`vite.config.ts` 拆分 `vendor-react`/`router`/`query` 块，消除 Vite 500kB 分块告警。
  - 双向悬停高亮（`state/hover.ts` `useHoverHighlight`）与滚动吸顶阴影（`useStickyShadow.ts`）改为直接切 DOM `data-*` 属性，消除鼠标划过与滚动时的 React 全树重渲染；`ActivityPage` 改为客户端全量缓存即时筛选，键盘切换 `RollbackCard` 增加 120ms 预览防抖。
  - `AppShell` 对 `kernel-event` 实行 80ms 合并防抖并走作用域精准失效；写入提交（`PlanHost` 与内联动作）先反馈后异步失效，不阻塞交互；「同步 · N」复用 `syncPlan` 缓存避免重复 IPC；`UpdateBox` 按 `from:to` 设组件 `key`，保证切版本时含脚本差异的必查复核门禁不可绕过。
  - 侧栏待同步徽标文案定为「暂存 N」，登记弹窗提交按钮加 `aria-label="登记"`（`⌘↩` 键帽 `aria-hidden="true"`），避免 `scenes.mjs` 按可见文字宽松子串匹配误点；全局页内联收录保留已勾选集合、检查器支持展开完整本地已改文件列表与可点项目链接、体检页补齐真实 CLI 命令与 `/projects`/`/global?asset=` 跳转，命令面板改为 0ms 本地直出且远端市场搜索按需触发、永不劫持第 0 项。
- **影响**：`crates/fangcun-core/`、`crates/fangcun-cli/src/commands.rs`、`apps/desktop/src-tauri/src/`、`apps/desktop/src/`、`apps/desktop/vite.config.ts`、`docs/ARCHITECTURE.md`、`docs/BACKLOG.md`（`D-42`～`D-45`）、`docs/STATUS.md`、`docs/WORKFLOW.md`。

---

## 2026-12-03 控制编译产物体积

- 人说：「我注意到当前项目占据空间好像很大，帮我看下是什么原因」「对于每次构建保留必要的内容，同时减少编译占用可以么」
- Agent 定，可逆：
  - dev profile 自家 crate `debug = "line-tables-only"`，依赖 `debug = false`。panic 回溯保留文件与行号，代价是调试器里看不到局部变量。没选关掉增量编译：它是日常改代码时重编快的来源。
  - 加 `pnpm clean:stale`，按「日常命令实际用到的单元哈希」清理，不按修改时间清：没改过的依赖文件也是旧的，但还在用。没用 `cargo-sweep`：它按访问时间判断，要另装，macOS 上访问时间也不可靠。
- 人定触发方式：在「超阈值时提醒 / 收工时由 Agent 运行 / 依赖变化后由 git 钩子运行 / 保持手动」中选了「超阈值时提醒（推荐）」。`pnpm workflow` 在 `target/debug` 超过 15 GB 时列一行，不自动清。没选自动执行，是因为清理要跑一遍编译，还可能撞上别的会话正在编译。
- 影响：根 `Cargo.toml`、`tools/clean-stale/`、`.harness/config.json` 的 `extra`、ARCHITECTURE「命令」「实现要点」。

---

## 2026-11-24 展卷（zhanjuan）本地画布插件与 Tailwind CSS v4 迁移定稿

- **人说**：
  - 「1. 我是更习惯「你在画布上看效果、提意见，让 Agent 改代码」 2. 我想借这次机会顺带规划 CSS → Tailwind v4 迁移。另外我希望本次做的这个能力，从短期来说可以是一个命令直接跳出画布，但长期来讲我希望它是一个独立agent平台的能力，同时可作为插件接入项目harness中。」
  - 四项核心方向选定：「1A(但是保留Claude Artifact作为项目harness插件的一种选择，只是说这种情况必须依赖Claude Code) / 2A / 3B / 4 希望能支持类似Claude Design那种 画布注释后，可以在agent对话框直接引用并通过对话修改画布」
  - 最终六项拍板原话与结果：
    1. 「叫做 展卷（Zhanjuan）：把全站与提案平摊展开，最有动作感；契合类似走「方寸 Fangcun」同款的品牌路线」
    2. 「就当前默认浏览器呗，不一定非得依赖Playwright吧？一般浏览器通常是chrome系吧？」——默认日常 Chrome 浏览器直开（同源反代 + 开发期 `data-source` 语义拾取），按需单会话一次授权 `getDisplayMedia({ preferCurrentTab: true })` 享 16ms `F` 键真帧冻结与像素裁图，未授权或 Safari 时平滑退回纯语义批注 + `⌘V` 贴图；Playwright 专职跑 CI 真断言冒烟与本机基线回归。
    3. 「A 可以参考React Grab等开源项目的优秀设计」——自研极轻批注拾取层，无非标准许可依赖。
    4. 4A：套装页（`Bundles`）目前为占位页，退役 `prototype/` 前将最后批准图留档到 `docs/references/bundles-approved.png`，v0.1 视觉基线只覆盖已实现 6 页。
    5. 5A：引入完整 Tailwind v4（含 Preflight），`base.css` 迁入 `@layer base`；Tauri `minimumSystemVersion` 锁 `"13.3"`，Homebrew cask 设 `>= :ventura` 并在 `caveats` 注明需 macOS 13.3+。
    6. 6A：日常批注与局部裁图全部落在 `.gitignore` 的工作树隔离目录 `.harness/.local/zhanjuan/`，绝不污染 `git status` 和 PR；仅获人批准的设计/提案证据才收入仓库。
  - 「先落方案，后续新开会话实现。」
- **经过与审查**：方案 v1 交由本机 Codex（`gpt-6.2-astra`，`max` + `fast`，只读）在方寸与 Habitat 上开展红队审查，实测抓出 8 个 P0/P1/P2 反例（如 `BundlesPage` 为占位、`scenes.mjs` 禁用点击伪成功、`InfoTip`/`usePresence` 定时失真、React 19 移除 `_debugSource`、Habitat `X-Frame-Options: DENY`、多 worktree `C-01` 冲突与 Git 污染、Tailwind 4.3.3 放行 `bg-[red]`/`duration-700`/`animate-spin`、`760px`/`600px` 断点遗漏等），重评估后收敛为 v2.1 方案落盘于 `docs/plans/zhanjuan-and-tailwind-v4.md`。
- **影响与实施顺序**：本轮只落方案文档与待办（不改代码、不删 `prototype/`）。新开会话严格按 **先换判官与金基线、再退役旧原型** 的顺序分三批实施：**批 A（`W-38`）** 建 `zhanjuan/` 与方寸活体设计系统、留档套装批准图、升级真断言 `scenes.mjs` 与 6 页金基线、切换 `tokens.test.ts` 与 CI 后删除 `prototype/` 并关闭 `P-14`～`P-21` → **批 B（`W-39`）** 通过 Tailwind v4 5 道前置门禁与 macOS 13.3+ 下限升级 → **批 C（`W-40`）** 4 个可回退提交集中迁完 17 个 `.module.css`（零 `.module.css` 收尾）→ 跨项目验证 Habitat（`W-41`）。
- **2026-11-25 仓库拆分人定**：「确认拆一下」——展卷改为在独立仓库 `/Users/luyao/Project/Zhanjuan` 开发，方寸零硬编码本机路径按需引用（本机联调用 `pnpm link --global` 或 `ZHANJUAN_BIN`，正式锁 GitHub Tag / npm 版本，未装展卷时方寸 `pnpm check` 与 CI 独立全绿）；实施顺序调整为先去 `/Users/luyao/Project/Zhanjuan` 落地展卷 v0.1，再回方寸执行批 A（`W-38`）→ 批 B（`W-39`）→ 批 C（`W-40`）→ Habitat 验证（`W-41`）。

## 2026-11-24 项目页布局与上下文地图双层重构

人反馈项目页顶部上下文地图与页签栏空间利用率低、存在大片空白，并指出「如果存在本质问题你也可以指出并提供优化建议」。Agent 诊断出三个本质问题：工程上 `<ContextMap>` 与 `.viewBar` 错放在 `.split` 之外导致跨栏拉宽、锁死高度、挤压检查器；可视化上单一条形强行同时承载「20k 绝对水位」与「内部构成」在真实项目低占比（如 `1.0k / 20k`）下必然坍塌为 95% 留白与无名细条，且 `.blk` 的 `padding: 0 8px` 撑宽了极小块造成上下错位；信息架构上二级地图压在一级页签之上。

- **人定**：三件均选推荐项 A：
  1. **地图重构（A1）**：拆清「水位」与「构成」——顶部指标 + `4px` 预算水位细轨（线性对标 `budget`）+ `32px` 满宽构成地图（按已估常驻 100% 铺开）+ 单行汇总与按需图例。
  2. **层级与骨架（A2）**：`生效上下文 | 清单 | 历史` 与右侧筛选条置顶吸顶在左侧主栏，`<ContextMap>` 归入「生效上下文」页签首块，右侧检查器从工具栏下沿贯通到底；滚列表时地图自然滚走，切页签时控件条不动。
  3. **MCP 未估算盲区（A3）**：存在未估算 MCP 时文案写 `已估 X / 预算 (N%) · 剩余 ≤Y`，构成地图末端增加可点击的「MCP N 项未估」虚点块（点击切回「全部」、展开 MCP 组并选中首个未估算 MCP），水位细轨末端附斜纹延展提示。
- **Agent 定，可逆**：
  - **用 `flex-grow` 铺满构成条并去掉无标签块 `padding`**：彻底根除极小块被 `padding: 0 8px` 撑到 16px 造成的视觉失真与错位；构成条按占已估常驻比例 `share >= 10%` 单行显示名称、`>= 16%` 附常驻值，组内按常驻降序排列。
  - **按需图例与零态折叠**：仅在存在全局项 / 待处理项时显示对应图例；当既无计入常驻项也无未估算 MCP 时省略构成条，在指标行提示「没有计入常驻的项」。
  - **速览条加 `data-no-card`**：与 `.viewBar` 一并排除出项目列表「点空白处回到项目卡片」的判定范围，避免收起速览条或切换页签附近点击误触发取消选中。

## 2026-11-24 全站交互动效分级标尺与退场机制精修

- **人定**：优化 `apps/desktop` 全站交互动效，对标 Linear / Raycast / OrbStack 等 macOS 原生专业工具，要求干脆、跟手、克制、零回弹，明确高频操作（主列表点击与 `↑`/`↓` 切换、检查器换项、`⌘K` 命令面板、页面路由切换）保持 `0ms` 瞬时响应，采用 `60ms / 100ms / 150ms / 170ms` 分级动效标尺与 `cubic-bezier(.4, 0, 1, 1)` 快进快收退场，同步更新 `docs/product-design.md` 6.10 节并记入 `BACKLOG.md`「原型待改」。
- **Agent 定，可逆**：
  - **标尺入 `base.css` 守 `tokens.css` 零改动**：将 `--dur-press` / `--dur-micro` / `--dur-ui` / `--dur-layout` 与 `--ease-exit` 放进 `apps/desktop/src/styles/base.css` 并复用 `tokens.css` 的 `--ease`，保持 `tokens.css` 与原型逐项比对（`tokens.test.ts`）零偏差。
  - **纯状态 `usePresence` 与 `0ms` 测试/无障碍同步卸载**：不引入外部动画库；`usePresence` 在 jsdom 与 `prefers-reduced-motion: reduce` 下于渲染期 `0ms` 同步返回卸载态，真机关闭首帧即由 `useDialogFocus` 归还触发按钮焦点并设 `pointer-events: none`，`useRetainedValue` 缓存退场期文案快照。
  - **`placeholderData` 消除切换单选项跳帧**：`DriftBox` 与 `RegisterDialog` 的计划查询启用 `placeholderData: (prev) => prev`，切换三选一或同步方式时保留上一份 `WriteList` 并以 `data-updating` 轻量提示，彻底根除高度塌陷闪烁。
  - **CSS Grid 折叠 `visibility` 延迟切换**：修复 `Inspector`、`WhoBar`、`EffectiveList` 分组收起瞬间第 1 帧文字瞬隐缺陷，改为收起时 `visibility 0s linear var(--dur-ui)` 延迟隐藏，保证收起过程平滑且随时可打断。

## 2026-11-24 术语精修：「纳管」改为「收录」

人指出「“纳管”这个词还有点生硬不好理解」，随后选定 **「收录」** 方案替换全量界面、内核、命令行说明、设计文档与固定术语规则中的「纳管」：
- 主动作按钮：`收录到资产库` / `正在收录…`；跨页导流按钮：`去资产库收录 →`；活动类型标签：`收录`
- 状态徽标与来源分组统一：**`已收录`** / **`未收录`**（消除原「已纳管 / 待纳管 / 未纳管」的混用）
- 命令行英文子命令 `fangcun adopt` 及配置键值保持向后兼容，不改破坏性接口。

## 2026-11-23 产品文案、交互体验与「墨格」设计系统全面升级

- **人定**：
  - **路径与原型（A1）**：允许先修改 `docs/product-design.md` 并在桌面应用高保真落地，同时把原型画布待对齐事项逐条登记到 `docs/BACKLOG.md`「原型待改」，不手改 `prototype/`。
  - **文案大众化改写（A2）**：彻底消除「物化」「托盘」，统一采用大众化表达：**本机软链 / 拷入仓库**（替「链接 / 入库」）、**纳管**（`纳管入库` / `去资产库纳管 →` / `已纳管` / `待纳管`，替「收编」）（推翻：2026-11-24 人指出「“纳管”这个词还有点生硬不好理解」，改用「收录」，见上）、**本地已改**（侧栏 `已改动` / 活动 `改动`，替「漂移」）、固定顺序三选一 **1. 写回源仓库 / 2. 还原锁定版 / 3. 转为项目独立文件**（按钮 `转为独立文件`，替「回流 / 丢弃 / 分叉」）、**加入待清理 / ✓ 已在待清理 / 待清理 N 项**（替「托盘」）。
  - **上手引导与体检闭环（A3）**：采用情景化内联引导 + 消灭体检断头路——体检卡片提供直达对应页按钮与可复制 CLI；工具栏图标旁展示当前工具名；项目页顶部设可收起四步速览条。
  - **设计系统与微交互（A4）**：精工级全面升级——三套旧按钮/分段样式收口进 `controls.module.css`，全局 `tabular-nums`，四格递增阶梯 `ScopeTicks`，项目页补分组折叠/类型图标/常驻比例条（闭环 `M1-48`），资产库拆清已纳管与待纳管（闭环 `M1-46`；2026-11-24 改称已收录与未收录），新增滑动分段胶囊、Grid 折叠、命令行一键复制 `✓ 已复制`、`ContextMap` 停用释放预演态、`↑↓` 列表导航与 `designGuard.test.ts`（`P-16`/`A-08` 升至第 2 档）。
  - **推进节奏（A5）**：全量分模块一次推平，全套验证。
- **Agent 定，可逆**：
  - **保留 CLI 与配置兼容性**：`fangcun drift|adopt|sync` 等 CLI 子命令与 `fangcun.toml` 的 `mode = "link" | "vendor"` 序列化键值保持不变，只更新用户可见提示、状态文案与 `--help`。
  - **保持 `tokens.css` 逐字不变**：为守住 `tokens.test.ts` 与原型色板零偏差，遮罩层、反色白字、吸顶阴影等非色板派生变量放进 `base.css`，组件与页面保持零硬编码色值（由 `designGuard.test.ts` 守卫）。
  - **无几何测量回退**：`Segmented.tsx` 在 jsdom 等无布局尺寸环境（`offsetWidth === 0`）回退为 `data-ready="false"` 按钮高亮，兼顾真机滑动动效与单测可靠性。

---

## 2026-11-22 批 7：漂移的命令行写法（M1-23）与实现中的取舍

- **人定**：`fangcun drift <资产> promote|discard|fork`（推荐项）。其余选项：三条顶级命令 promote / discard / fork；放进 sync 的选项；v0.1 不做命令行写法。
- **Agent 定，可逆**：
  - 不带动作时：不写资产列出全部漂移，写了资产时打印这一项的差异和三个动作的命令；活动页里待处理的漂移附 `fangcun drift <资产>`，处理过的附带动作的那条。
  - M1-35 一并收掉：体检「全局税」的「创建套装」按钮、项目页全局税块的「改为套装…」、同名冲突建议里的「转成套装」；内核给少数在用的项只写事实。全局页「照建议瘦身后」不再把少数在用的项算成能省的。
  - 冒烟测试时发现并修了两个 bug：命令行连跑两次、同一秒里的两条活动记录编号相同，按编号回滚会找错记录（编号加进程号和进程内序号，补了回归测试，修前失败、修后通过）；`fangcun … | head` 时打印 panic（改成安静退出，退出码 141）。
  - 应用菜单改成中文，名字用「方寸」（关于方寸、设置…、隐藏方寸、退出方寸，编辑、显示、窗口、帮助）。照 Tauri 默认菜单的结构，只换文字。
  - 发布分两步：标签只建**草稿** Release，人点「Publish release」后才更新 tap。人看过才对外，tap 的更新也挂在这一步上。
  - 改了发布相关文件的 PR 上完整构建一遍、只传附件，免得流水线第一次跑就在正式发版时（本机 Rust 是 Homebrew 装的，没有 rustup，做不了 universal）。
  - cask 的 `zap` 不删 `~/.fangcun`：链接模式的项目指向那里的正本，删了项目会断。README「卸载」写明要彻底删先改成入库。
  - formula 从源码编译（9.3 原话），`depends_on :macos`；cask 要求 macOS 10.13 起，和 Tauri 默认的 `LSMinimumSystemVersion` 一致。

## 2026-11-22 批 7 开工前的三件（D-16、R-03、M1-35）

- **人说**：「开始问批 7 那三件」，四问都选了推荐项。
- **人定**：
  - 包标识 `io.github.luzhengli.fangcun`。其余选项：自己的域名倒写；保持 `app.fangcun.desktop`。
  - 显示名：Dock、菜单栏、访达里显示「方寸」，`.app` 文件名 `Fangcun.app`。其余选项：连文件名都用「方寸」；全部用 Fangcun。
  - tap：Agent 用 gh 新建公开仓库 `luzhengli/homebrew-fangcun`，人建只对它有写权限的 token 存成 Secret（H-16）。其余选项：人自己建仓库；放在主仓库里（用户要两步装）。
  - v0.1 全局页「只有一两个项目用到」的项：标签改「少数在用」，只写事实，不给按钮、不提以后的版本。其余选项：给出 v0.1 能做的替代动作（移到项目清单，要新做组合计划）；保持现状。
- **Agent 查明**：钥匙串服务名在内核写死为 `fangcun`，数据在 `~/.fangcun`，都和包标识无关。D-16 原先写的「包标识决定钥匙串条目和应用数据目录」说重了，问之前已更正给人。

## 2026-11-22 self-harness 孵化；停写 LOG；STATUS 只留判断

- **人说**：「我们所做的事情如果有一个对应一个最恰当的概念是什么？」（讨论后定名 harness）「LOG如果可以被git 或 pr 替换，可以不写，STSTUS可以参考你的建议。」「是否可以做一个skill负责这套harness的完整生命周期的管理……Agent平台通用、项目无关……这个skill本身也应该不断打磨进化。」「我同意现在方寸仓库里孵化，建议这个skill叫做 self_harness ，第二个验证项目可以参考/Users/luyao/Project/Habitat这个Web项目（不过这个项目本身的Harness可能不是很完善）。你可以用Node。」
- **人定**：停写 `docs/LOG.md`，做了什么看 git log 与 PR；STATUS 只写判断，事实由脚本算。self-harness 在本仓库孵化，用 Node，第二个验证项目是 Habitat。
- **Agent 定，可逆**：
  - 名字用 `self-harness`：Agent Skills 规范要求名字只用小写字母、数字、连字符，目录名要和名字一致，`self_harness` 用不了。
  - 放在仓库根目录 `self-harness/`，`.claude/skills/` 和 `.agents/skills/`（Codex 认的目录）各放一个软链。本项目的数据放 `.harness/`（配置、规则清单、判官清单、度量快照）。
  - `self-harness/` 里不许出现本项目专有的词，由 `.harness/config.json` 的 `boundaries` 和 `harness check` 守着，`harness check` 进 `pnpm lint`。
  - `pnpm workflow` 的通用部分（分支、PR、队列、摩擦、端口、find）改用 self-harness，本项目只留原型版本与示例数据；输出顺序有变，内容不少。
  - 「Agent 定被推翻」先按关键词粗估（`Agent 定` 对 `推翻|改回|…`），收工时在被推翻的条目后补「推翻」，口径以后才稳。
  - Habitat 只读试跑：配置放在 Habitat 之外（`--config`），没在那边落任何文件；要不要在 Habitat 落 `.harness/`，下次和人商量（W-30）。
  - 第一次盘点：规则 32 条（第 1 档 1、第 2 档 6、第 3 档 5、第 5 档 11、第 6 档 9），判官 26 个维度（机判 10、机证 5、人判 2、无 9）。档位按「现在最强的那道守卫」记。

## 2026-11-22 第三次复盘工作流里 Agent 的取舍

- **人说**：「复盘工作流」
- **Agent 定，可逆**：
  - `AGENTS.md`「Computer use」的固定命令末尾加 `< /dev/null`，加一句任务书要写「只写证据目录，不改仓库文件」。模型、思考级别、沙箱参数都没动（人定的）。
  - 截图场景匹配到多个时只打印提醒、不报错，免得现有场景一下全断；要不要改成报错，看提醒多不多再说。
  - 子代理不发布画布，统一由主会话读过再发（auto mode 拦过子代理的发布）。
  - 资产库「谁在用」的写法跟全局走（P-14），依据 9.3「全局与资产库同改」；没有新拍板，只是让原型两张画板一致。
  - W-24、W-25、W-26 先不做：W-26 改动大、W-25 要不要接 MCP 涉及账号，留到下次用到时。

## 2026-11-22 批 12 设置与收尾（M1-43）里 Agent 的取舍

- **人说**：「不是说过用中文沟通么。继续批12吧。」批 11 的 PR #45 还没合并，批 12 的分支叠在它上面。
- **Agent 定，可逆**：
  - 「在访达显示」用外壳命令 `reveal_settings`（调系统的 `open -R`），和选目录对话框一样放在 Tauri 外壳；界面只发命令。设置文件还不存在时打开 `~/.fangcun/`。
  - 快照的「− N +」步进器连点时停 400ms 再存一次，免得每点一下写一次文件；上下限照原型（天数 1–365，每个项目 1–200）。
  - 只读模式下变灰的是项目页「同步」和变更计划面板的「应用」（6.1 原话）；决定卡片里的写入按钮不另外处理，内核在只读时出不了计划，卡片显示内核的报错。
  - 体检发现列表要原型的「影响」和短说明，按 ARCHITECTURE「类型对不上时改内核的类型」给 `Finding` 加了 `impact`、`brief`，各类别由内核算（例如「Codex 缺 28」取缺得最多的工具）。内核的检查器文案（intro、action）没跟着原型改短，示例数据照原型。
  - 项目页漂移三个选项的说明仍按批 9 的写法（回流时写其他项目进「可更新」，依据 6.9），没换成原型的「其他 4 个项目不动」。
  - 「减少动态效果」除了各组件自己的写法，在 `base.css` 再兜一层，把动画和过渡时长压到 0.01ms。
  - Main 剩下的界面差异记成 M1-48，不在本批改。

## 2026-11-22 批 11 全局与资产库（M1-42）里 Agent 的取舍

- **人说**：「合并最近的修改，然后做批11」。
- **Agent 定，可逆**：
  - 资产库页的数据由新的内核用例 `library_overview` 出：库里的资产按锁列出「谁固定在哪一版」，再加上全局层和已登记项目里扫描到、没有来源、正本不在库里的 skill（按名字合成一行，「收编」交给 `plan_adopt`）。侧栏「资产库」的数字没跟着改，记在 M1-46。
  - 版本轨道的标记：有项目固定的是「锁定中」，上游检查查到的新提交是「最新」（不在库里时也画一个节点），其余「旧版」。「分叉」内核还不出（M1-47），示例数据照原型画。
  - v0.1 不出套装：新建 `app/features.ts` 的 `FEATURES.bundles = false`，全局页决定卡片和项目页被覆盖块的「转成套装…」按它隐藏；托盘里建议转套装的行也按「从全局移除 · 仍有项目在用」出计划。建议文案照原型保留（「转成套装，只给 X 启用」），要不要改写记在 M1-35，发布前问人。
  - 瘦身计划只放已收编的行（7.5），没收编的在面板副标题写明「还没收编，没放进计划」；全是没收编的时「预览计划」置灰。检查器里没收编的「加入托盘」置灰，旁边给「去收编」。
  - 瘦身计划按建议分组用的是界面按变更的路径和说明找回所属的行，分成「仍有项目在用」和「近 30 天没有项目用到」两组；内核的计划只含当前工具，原型画了 Claude Code 和 Windsurf 两份。
  - ⌘K：资产只搜本机资产库，skills.sh 要点「在 skills.sh 搜索」才联网（F2「只发搜索词」，人在意隐私）。项目页里本项目已有的资产定位过去，没有的回车出 `plan_add` 计划；不在项目页时打开资产库。动作有同步、清单、历史、重新体检、检查更新和几个导航，项目页的动作用地址参数（`?do=sync`、`?tab=`）、活动页用 `?check=1`。
  - 「添加来源…」置灰：内核没有只加来源的用例（M1-45）。资产库检查器名称左边加了类型方块（`Inspector` 的 `badge`），照原型。
  - 全局行的「最近活动」：内核给 `GlobalRow.recent`，按名字（含合成一行的成员）匹配活动记录，和项目页检查器同一个函数。

## 2026-11-22 批 10 体检与活动（M1-41）里 Agent 的取舍

- **人说**：「OK」（接「要合并 #43，接着做批 10 吗」）。
- **Agent 定，可逆**：
  - 四张量化卡片的数字由内核给：`Finding` 加 `metric`、`metric_note`（例如「6.4k · 每个项目都在缴」「5 · 份可以归并成 1 份」），各取全局税、重复、不一致、脱节的第一条；没有这一类就少一张。没在界面里从标题里抠数字。
  - 「检查更新」旁边的小字：内核还没有记启动时那次检查的时间，先写「启动时查过」，手动查过后写「上次 HH:MM」。要准确的时间得让内核记下来，记在 BACKLOG M1-44。
  - 活动页默认选中时间线最新一条（原型 Activity），没有时间线时选第一条待处理。
  - 活动页回滚不再弹面板，改成检查器里的决定卡片，逆向计划直接列出；内核判定不能应用时（规则第 6 条）卡片里显示内核的说明、按钮置灰。原型的「查看那条记录」没做：内核的阻断说明里有那条记录的标题，但计划没给记录编号。
  - 示例数据：待处理的两条活动记录补了 `subject`，体检发现补了量化值。

## 2026-11-22 批 9 项目页（M1-40）里 Agent 的取舍

- **人说**：「合并接着做」。
- **Agent 定，可逆**：
  - 同步计划按原因分组不改内核：每条暂存的改动单独让内核出一份计划，减掉没有暂存时的差异，剩下的行归这条改动；其余归「清单里还没同步的改动」。多几次 IPC，计划本身仍是内核出的那一份。
  - 漂移、历史回滚、登记三处在决定卡片或面板里直接应用内核出的计划（`applyInline`），不再弹第二个确认面板：卡片里已经逐条列出「会写入 · N 处」（6.1、设计系统第 10 节）。撤销照旧先出回滚计划给人看。
  - 示例数据的同步计划基线改成空（D-35：磁盘和清单一致时没有排进来的变更）；暂存的升级写两行（改链接、改锁），和原型一致。
  - 原型地图右上的待处理小药丸没做：6.3 没写，「待处理」筛选和地图圆点已经覆盖。
  - 截图场景跟着新界面改：目标工具先点开菜单；登记一步完成；同步计划场景先停用全局税再点同步。

## 2026-11-22 排方寸 2 的实现批次；批 8 骨架

- **人说**：「合并然后排批。排完做一批。」
- **Agent 排的批次**（BACKLOG「v0.1 计划」）：8 骨架（M1-39）→ 9 项目页（M1-40）→ 10 体检与活动（M1-41、M1-28 界面）→ 11 全局与资产库（M1-42、M1-20、M1-22、M1-34、M1-02 界面）→ 12 设置与收尾（M1-43、D-34），再做 7 发布。理由：骨架每页都用；项目页的决定卡片后面各页复用；批 6 的界面落在全局、资产库两页，放一起。
- **批 8 里 Agent 定，可逆**：
  - 标题与控件用 portal 放进外壳画的工具栏（`PageToolbar`），不让每页自己画工具栏，免得高度、窗口按钮位置各页不一。
  - 「同步」按钮：批 9 之前计划里还是磁盘与清单的全部差异，先按这个数字决定是不是主按钮、带不带数字；批 9 改成只算排进来的变更（6.8）。
  - 窗口按钮按 tao 的算法（中心约在 y + 1.75pt）放到 x 20、y 24.25，对齐 52px 一行的中线 26pt；`window-shot` 的基准同改。没实测，要终端有屏幕录制权限时跑 `pnpm window-shot`。
  - 侧栏「已登记」一组为空时写「还没有登记的项目」（原型里这组总有项目，没画空状态）。
  - 原型工具栏最右边的检查器开关（⌥⌘0）没做，留给批 9 随项目页的检查器一起做。

## 2026-11-22 方寸 2 合回画布并同步（P-09 至 P-13）

- **人说**：「开始」（接 Agent 问的「要现在开工吗」：按 P-10 至 P-13 改画布并同步）。
- 八张 v2 画板替换同名的现行画板，删掉「方寸 2 提案」分页和两条 v2 标题，`launch` 指回唯一的分页「原型」；设计系统画板标题改成「方寸设计系统」，第 10 节去掉「待人确认」，「× 只关面板」一条改写成面包屑。画布 1795316474-22ff。
- P-11：活动页回滚有后来改过的文件时标橙、提示先回滚后面那条、「回滚」置灰，带「查看那条记录」。P-12：项目页检查器去掉「‹ 项目名」，工具栏标题选中时写「evals_studio › project-harness」。P-13：活动页工具栏「检查更新」加「上次 09:12」。P-09 随 v2-Main 已用的说法完成。
- 无头浏览器走过：选中「登记项目，生成清单与锁」出阻断提示、按钮置灰，「查看那条记录」跳到 #126；项目页选中 project-harness 后标题是面包屑，点项目名回到卡片。`check.js` 八张全过。
- **Agent 定，可逆**：`tokens.css` 换成方寸 2 的 49 个 token（测试比对的两段），另加一段旧名字别名（`--bg` → `--win`、`--bg-sidebar` → `--side` 等 16 个），现有界面不用改就能渲染，配色变成冷中性。界面按方寸 2 重做时逐个换掉旧名字、删掉别名。没选：先不动 `tokens.css`（CI 的 token 测试会失败）；一次把界面里 100 多处旧名字全换掉（属于实现批次）。

## 2026-11-22 第 6 节按方寸 2 改写，及改写中问人的几件

- **人说**：「要确认啥你个个问我」。Agent 改第 6 节时把文档与 v2 画板不一致、需要人定的事逐件用提问框问。
- **回滚规则第 6 条与 v2 活动画板冲突**：文档（已定）要求先回滚后面那条、不自动合并；v2 画板写「回滚会一并还原」。人第一次答「这里没懂差异，需要详细解释哪个合适」，Agent 用 #126、#127 都改过 `.mcp.json` 的例子解释后再问，人答「哪种合适你觉得」。**Agent 定**：守第 6 条，文档和内核不动，画板按 P-11 改。理由：一并还原会悄悄带走后来的改动，活动页里那条记录仍显示「已应用」，记录和磁盘对不上。
- **D-35 体检四张量化卡片与发现列表重复**：人选「保留现状」：卡片是概览、列表是明细（6.2）。
- **「‹ 项目名」**：方寸 2 审查想加回人 11-21 取消的「‹ 项目名」。人答「可以换成面包屑，但是放在已有这个区域」，并附工具栏截图（标题 evals_studio、副标题路径）。落实：选中某一项时工具栏标题变成「evals_studio › project-harness」，点项目名返回，检查器里不另放返回链接（6.1、6.3、9.3，原型 P-12）。
- **H-09**：Codex 第一次按 CLAUDE.md 的 `-s workspace-write` 跑，沙箱里看不到进程和窗口，还越界改了 STATUS、DECISIONS、LOG、WORKFLOW、BACKLOG（把任务书写成「人说」），已全部撤掉。人选「放宽 Codex 沙箱重试」（`danger-full-access`，任务书禁止改文件）；第二次 Codex 的桌面控制工具接不上没有应用标识的开发版，请求改用 AppleScript System Events 和 `screencapture`，人选「允许，再跑一次」。
- 第三次 Codex 用 AppleScript 也读不到窗口（-10827）、`screencapture` 截不到屏：从 Claude Code 会话起的进程没有辅助功能与屏幕录制权限。人选「并进 R-06 以后走」，H-09 搁置。
- 用 `FANGCUN_HOME` 指向草稿目录、拿临时 git 仓库做项目，H-09 不碰真实的 `~/.fangcun`。为此人选「关掉旧的」，结束了一个跑了 22 小时、用真实 `~/.fangcun` 的 `pnpm dev`。
- **Agent 改写时自己做的取舍（Agent 定，随 H-14 待人确认）**：
  - 窄窗口两级：窄于 960px 侧栏浮出（v2）；窄于 900px 列表与检查器上下堆叠（原 6.1，活动页窄窗口那条已写「实现时按 6.1 做」）。
  - 全局页「从未使用」快速勾选仍连带「被覆盖」「同名冲突」的行，沿用原 6.6。合回时核对过：画板按「建议移除」勾选，同名冲突的 frontend-design 也在里面，和文档一致。
  - 检查器「转成套装…」直接打开原 6.6 的套装面板（名称、勾选项目），托盘走按建议分组的瘦身计划，两条路都保留。
  - 活动页回滚从弹出面板改成检查器里的决定卡片（v2），跨项目或多处时仍可开面板。
  - v2 画板里写得过细、实现时再定的像素值（工具栏高度等）没写进文档，以 `prototype/` 为准。

## 2026-11-22 D-37 至 D-41（人定）

- **经过**：批 6 内核按各条的推荐项 A 先实现，主会话用提问框逐件问人，人五件都选 A。
- **D-37**：`fangcun add`、⌘K 回车：一份计划里改清单、更新锁、按清单同步，回滚一次全撤。
- **D-38**：`<资产>` 认 `<来源>@<名字>` 和资产库里的名字；都不是时搜 skills.sh，同名只有一条才用，多条列出来让人写全。
- **D-39**：体检处理进度算到下次重新体检；回滚了回到待处理。
- **D-40**：收编 MCP 时工具配置原样不动，资产库存 `secret:` 引用版本，明文应用时存进钥匙串。
- **D-41**：`fangcun remove <资产>… --global [--tool <工具>]`。第 5 节命令表由 `fangcun2-doc` 分支补上。

## 2026-11-21 H-13 采纳方寸 2、D-32、H-09、目标工具图标（人定）

- **人说**：「要确认啥你个个问我」。Agent 逐件用提问框问，每件三个选项，人四件都选推荐项，「先做哪件」选了「两条线并行」。
- **H-13**：选 A，方寸 2 方向全部采纳。此前标「Agent 定，待人确认」的几轮（审查重构、视觉复查、第四轮、活动页窄窗口）随方向一起确认。Agent 按 v2 画板逐节改 6.1 至 6.10 和 9.3，列「原型待改」把 v2 合回现行画板、删掉 v2 分页，再同步、实现。
- **D-32**：选「活动页页头按钮」：活动页页头加「检查更新」，旁边小字写上次检查的时间。
- **H-09**：选「交给 Codex 走」：按 CLAUDE.md 用本机 Codex CLI（gpt-6.1-terra，max）操作桌面，证据落盘，问题进 BACKLOG。
- **目标工具图标**：选「先用近官方版，发布前查」：设计文档写贴近官方的简化图标（Claude Code 星芒、Codex 六瓣结），R-07 保留，v0.1 发布前查两家商标规定，不允许就换回自画版。
- **工作顺序**：选「两条线并行」：主会话改设计文档第 6 节；子代理在独立 worktree 做批 6 的内核部分（MCP 入库、从全局移除、体检处理进度、`fangcun add`），界面部分等原型合回后再做。
- D-16 人 11-19 已选「第一次对外分发前再问」，这次没问。

## 2026-11-21 批 6：资产库与收编的内核与命令行（M1-20、M1-22、M1-34、M1-02、M1-28）

人 2026-11-21 采纳「方寸 2」（H-13 选 A），界面要整体重做，所以这一批只做内核、命令行和导出给界面的类型与 IPC 命令，`apps/desktop/src/` 的页面不动（只改了 `ipc/` 的命令表和示例数据里新加的字段）。文档没写到的五件按推荐项先做了，进「待人处理」D-37 至 D-41。

- **Agent 定，待人确认**（D-37）：`fangcun add`、⌘K 回车出的是一份计划：改清单、更新锁、按清单同步。6.9 写的是「回车加入，弹出变更计划，应用」，应用后 Agent 立刻读到，回滚一次全撤。没选：只改清单和锁；只暂存进「同步 · N」。
- **Agent 定，待人确认**（D-38）：`<资产>` 认 `<来源>@<名字>`（`github:o/r`、`o/r`、`local:x`）和资产库里的名字；都不是时搜 skills.sh，名字完全相同的只有一条才用，多条列出来让人写来源。不写 `pin`/`track`，锁记默认分支的提交，和登记反推时没有约束的项一样。同名的 skill 和 MCP 都在库里时取 skill。没选：市场同名取安装数最多的（同名的仓库可能是冒名的）；不自动搜市场。
- **Agent 定，待人确认**（D-39）：体检的处理进度算到下次重新体检。`plan_finding` 的计划带发现编号（`Record.finding`），这次扫描之后、没回滚的记录算已处理；回滚后 `Journal::read` 把记录读成「已回滚」，发现自然回到待处理，不另存状态。重新体检是新报告，处理后已经消失的发现不再列出。命令行每次 `doctor` 都是新扫描，所以进度总从 0 开始。
- **Agent 定，待人确认**（D-40）：收编 MCP 不改工具配置。MCP 没有「受管链接」可换；全局层没有方寸写明文的个人层，把明文换成环境变量引用会让服务起不来。资产库存引用版本（`library::mcp::McpSpec`，只有 command、args、env，和清单的 `[mcp.<名称>]` 一样），明文在应用时存进钥匙串，引用名照登记反推的规则（`secrets::reference_name`）。几处配置同一个变量的值不同、或钥匙串里已有不同的值时不存，计划里提示用 `fangcun secret set`。
- **Agent 定，可逆**（D-41）：命令行写成 `fangcun remove <资产>… --global [--tool <工具>]`，和 `fangcun why <资产> --global` 一个写法；`--global` 目前必填，以后「从项目清单移除」用不带 `--global` 的 `remove`。名字可带 `*`（`lark-*`）。不写 `--tool` 时动全部完整支持的工具；界面传当前选中的工具（6.6 的「当前工具全局目录」）。第 5 节命令表还没写，等人确认后由改文档的会话补上；命令行测试里的命令表先加了 `remove`。
- Agent 定，可逆：「已收编」的判断。skill 看资产库里有没有它这份内容（`Library::locate(哈希)`），所以收编过、或写锁时存进来过的都算；MCP 看它换成引用后的那一版在不在库里。没收编的返回新错误码 `not-adopted`，界面据此改给「去资产库收编」；全局页每行多一个 `inLibrary`。
- Agent 定，可逆：「从全局移除」只动选中工具的全局位置。skill 按磁盘现在的样子判断：软链只删链接，实体目录逐个删里面的文件（都进快照）；别的工具或位置是链到这个目录的，计划里提示它们也会读不到，不挡。MCP 在共享配置里按键删，同一个文件只写一次。工具自带的（`builtin:`）、企业托管目录里的不动，计划里提示。收编台账里被删的链接一并去掉。记录类型用「同步」（6.7 的类型表里没有「移除」，全局层同名冲突的记录也是「同步」）。
- Agent 定，可逆：计划里「受影响的项目」用全局页同一份数据（`global::overview` 的「用到它的项目」）：近 30 天用到的，移除后读不到；项目层有同名项的，移除后那一份单独生效。另给每个工具「N 个项目每个常驻 −X（估算）」。
- Agent 定，可逆：从全局移除的 MCP 带着用户自己写的明文时，快照里把这份明文换成占位（计划加 `PlanBuilder::redact`），回滚从钥匙串取回；钥匙串里没有就在这份计划里存进去，有但值不同就挡住计划。同一个文件里别的服务的明文没换，记成 M1-36。
- Agent 定，可逆：顺带修了一处收编的隐患。扫描缓存是旧的（收编过、没重新体检）时，`plan_adopt` 会把已经换成软链的位置当实体目录，逐个删的是链接那头资产库里的文件。现在按磁盘判断，不是实体目录的跳过；从全局移除同样按磁盘判断。
- Agent 定，可逆：明文密钥的判断（`looks_like_secret`）和引用名（`reference_name`）从扫描器、反推挪进 `secrets`，资产库入库也用；扫描器那边转出，调用不变。
- 命令面板的搜索用 `Kernel::search_assets(词, market)`：资产库里名字包含这个词的在前；`market` 为真才联网搜 skills.sh，只发搜索词（F2）。来源未知的项 `add` 为空，界面不让回车。


## 2026-11-21 活动页窄窗口筛选条

- **人说**：「剩下第一个问题修好，然后合并分支。」第一个问题指第四轮剩下的：活动页窄窗口下筛选条折成两行，吸顶的日期标题被压住。
- **Agent 定，可逆**：筛选条固定一行、高 51px，类型按钮放不下时在行内横向滚动（不换行）；列表宽度不到 600px 时藏起右侧「N 条」计数和时间线的快照号列，把位置让给类型按钮和标题。日期标题仍吸在 51px，贴住筛选条下沿。1440、860、700 宽下实测筛选条位置和高度不变，切换筛选不跳动。画布 1795268657-073b。
- 没做：700 宽时检查器仍占 360px，时间线标题偏挤；6.1 写的是窄于 900px 时各栏上下堆叠，实现时按 6.1 做。

## 2026-11-21 方寸 2 第四轮（人提四条）

- **人说**：「继续优化原型：1. Claude Code和Codex图标查询下网上是怎么样的，你这个不太对。2. 有些浮框上面是平的一条，为啥不是统一的圆角卡片？自查都修改下。3. 活动页这里有问题，上面"待处理"这里部分，会随着下面选择"全部、同步等"文字时发生跳变，造成糟糕体验。修改这块UI/UX 4. "谁在用"这部分，能否通过折叠保存具体哪些项目使用了。目前只展示比例，没有具体项目名信息。」
- **Agent 定，待人确认**（本地草稿目录已改，待主会话发布）：
  - **1. 工具图标**：查了公开页面（无头 Playwright 截图，草稿目录 `refs4/`）。Claude Code 在 VS Code 扩展页（anthropic.claude-code）、code.claude.com 文档站图标、anthropic.com/claude-code 页头都是陶土橙的放射星芒。Codex 在 VS Code 扩展页（openai.chatgpt）、github.com/openai/codex 头像、chatgpt.com/codex 落地页的应用图标都是 OpenAI 六瓣结，单色（chatgpt.com 的 favicon 浅色黑、深色白）；文档站的蓝色云朵加「>_」是吉祥物，不是标志，没用。画成 16px 可读的简化线条：星芒 12 根放射线，用新 token `--tool-cc: #D97757`（浅深同值）；六瓣结是六条圆角带旋转排列，跟随文字色。只用来指明目标工具（指称性使用），不当作方寸自己的标识。设计系统第 08 节写了依据和一行小注「正式发布前确认各家商标使用规定」，BACKLOG 加 R-07。推翻了上一轮「不用、也不仿官方标志」的自画图标（那一条是 Agent 定的，不是人定）。
  - **2. 浮层统一圆角**：顶边贴平的只有面板（变更计划、登记、全局瘦身计划、套装计划）和设计系统第 04 节的样张，全改成四角圆角 14，遮罩内边距从 52 改 64，面板离工具栏 12px。其余浮层原来就是四角圆角，半径统一：面板、命令面板、托盘 14；目标工具菜单、ⓘ 气泡 10（气泡从 8 改 10）；提示条全圆不变。入场动效从「从工具栏下沿落下 10px」改成「在工具栏下方浮出，自上 6px 滑入」。设计系统第 04 节样张与说明、圆角表、第 06 节加「浮层 · 四角圆角的卡片」样张、第 07 节动效表都改了。
  - **3. 活动页待处理**：根因是筛选条排在「待处理」下面，待处理被类型筛掉时筛选条上跳 114px（y 179 → 65），刚点的按钮跑走。参考 Linear Inbox（顶部「Priority 4 | Other 12」）、GitHub 通知（顶部 All / Unread），都是控件在上、结果在下。改成：筛选条放在列表最上方吸顶，左边一组「全部 | 待处理 N」，竖线后是类型；待处理做成时间线上方的「待处理 · 置顶」组，不进时间线；类型筛选把它们筛掉时，原位留一行「N 条待处理不在「某类」里 · 查看」；选「待处理」只看这一组。「待处理」的数字为 0 也占位（变灰），右侧计数定宽 76px，避免按项目切换或窄窗口换行时横移。没选「固定高度的待处理区」：待处理多了会占满首屏，少了留空；也没选「缩到工具栏」：要处理的事离时间线太远。
  - **4. 谁在用可展开**：资产库、全局两页的「谁在用」格改成真按钮（比例条 + N/6 + 右箭头，aria-expanded、aria-controls），点了在行下方展开一排项目名标签，左边和名称对齐，列不挪位。资产库：多版本并存的标签带版本号，漂移的标橙；后面一行「没用到：…」。全局：同名冲突的标橙；0/6 写「近 30 天 6 个项目都没用到」；全文加载的写「每次会话都读全文：」加 6 个项目。展开与选中、勾选无关，换选中行、换筛选时保持；可以同时展开多行。检查器的完整名单不变。资产库的行原来是整行一个按钮，里面不能再放按钮，改成整行可点的 div 加名称按钮，和全局页一致。
- **复测**（无头 Playwright）：活动页在 1440 和 860 宽下，十个筛选来回切换加三次项目切换，筛选条位置（y=52）和每个按钮的坐标都不变；体检、套装、设置三张画板默认态和改前逐像素一致，项目页默认态只差工具图标 16px；八张画板浅色、深色、860 宽无脚本错误。画板尺寸：设计系统从 6120 改 6400（`canvas.json` 同改），其余不变。

## 2026-11-21 方寸 2 四件取舍（人定）

- **1. 目标工具按钮**：人先选「通用图标加名字」，备注「只要图标」；追问后人选「只放图标，每个工具不同」。
  - 落实：工具栏只放一个图标按钮加 ⌄，悬停与读屏写「目标工具 · Claude Code」；菜单是「图标 + 全名」，当前项打勾，Esc 关。项目页、全局页都改（其他画板没有这个控件），设计系统的「轻」按钮样张和第 08 节「图标」一并更新。
  - 图标是 Agent 自己画的通用图标（Agent 定，待人看）：Claude Code 用终端窗口加提示符（它是命令行里的助手），Codex 用摊开的书加尖括号（codex 本义是书册）。16px 网格、1.4px 描边，单色跟随文字色。不用、也不仿 Anthropic、OpenAI 等任何官方标志。
- **2. 全局页「谁在用」**：人对矩阵的原话：「有没有别的方法，就非得用这种矩阵表示使用项目吗？如果使用项目多了根本也展示不出来啊」。重问后人选「只写比例」。
  - 落实：去掉 6 列矩阵和缩写列头（ES AL …），换成「谁在用」一列：一条连续的比例条加「1/6」，项目变成几十个也不变宽；全文加载的指令写「全文加载」不画条。表头加 ⓘ 说明统计口径。检查器「用到它的项目」只列在用和同名冲突的全名，去掉缩写；没用到的折成一行「其余 5 个没用到」，点开才列名字；全文加载的写「6 个项目每次会话都读全文」。
  - Agent 顺带改的（Agent 定，可逆）：资产库页的「谁在用」原来是 6 个按项目分格的小方块，同一个问题，也换成同样的比例条。
- **3. 配色**：人选「冷中性，定下来」。表面色不再改；设计系统第 02 节「色彩」标「已定 · 11-21」，「中性 · 表面」说明写明人定。画布上「方寸 2：设计系统（提案）」的总标题保留。
- **4. ⓘ 说明**：人选「点击弹出小气泡」。
  - 落实：八张 v2 画板的 ⓘ 都改成同一个组件：真按钮，点击或空格、回车弹出锚定在旁边的气泡（最宽 280px，发丝线加一点阴影，新 token `--shadow-tip` 浅深各一份）；再点一次、点别处、Esc 关；悬停也显示；同一时刻只开一个。按钮带 aria-label、aria-expanded、aria-controls、aria-describedby，气泡 role="tooltip"。体检页「先预览 · 写前留快照」、全局页「谁在用」各新增一个 ⓘ（原来只有 title）。检查器和套装左栏太窄，气泡按位置收窄或向左偏移，不出界。
  - D-36 中 ⓘ 那一半因此解决，缩写列头那一半随第 2 件消失。设计系统第 10 节加三条规则：「ⓘ 点开是气泡」「『谁在用』只写比例」「目标工具只放图标」。
- **状态**：本地改完并复测（浅色、深色、860 宽），发布到画布时被本机权限拦下，画布仍是 1795262361-b505，待人放行后发布。

## 2026-11-21 方寸 2 视觉复查：图标优先、配色、按钮（H-13）

- **人说**：「还有几个原型修改建议，我建议你参考优秀的网站设计进行修改，对原型整体进行复查修改」：
  1. 「能用简单图标传递信息的，就不要用大段文字说明，同时避免大段文字直接展示（比如一些说明注释类文本、按钮上的大段文本等）。」
  2. 「应用中有大量运用这种灰色底色，但都不是很好看，检查下然后替换为更加好的颜色。」
  3. 「全局页中，圈出来部分非常占空间，而且文字斜着排布非常诡异和丑。」
  4. 「部分按钮颜色看不清，跟其他按钮没对齐设计。」
- **参考**（无头 Playwright 截的公开页面，草稿目录 `refs3/`）：Vercel Geist 的 button、toggle、badge、avatar、colors、materials；Linear 首页与 plan 页的应用截图；Apple HIG 的 sidebars、segmented controls；Things、OrbStack、Attio。Height 连不上，Nicelydone、Refero、Mobbin 没试。
- **Agent 定，待人确认**（画布 1795262361-b505）：
  - 表面色换成冷中性（石板色相的 alpha 填充与发丝线）：浅色侧栏 `#F5F6F8`、检查器 `#FBFBFC`、凹面 `#F6F7F9`，深色窗口 `#17181B`、侧栏 `#1D1E22`。侧栏选中从深灰块改成强调浅底。借鉴 Geist 的两级背景加发丝线、Things 的冷色侧栏、macOS 侧栏的着色选中。说明级文字 `#686D7B`，在窗口、侧栏、强调浅底上最低 4.58:1；深色最低 4.85:1。
  - 卡片底部条、「会写入」框、统计卡、标签、搜索框、只读提示不再垫灰，改成发丝线或白底发丝环。
  - 分段控件去掉灰轨道：选中段白底加发丝环，其余只有文字（Linear 的视图切换、HIG 分段控件的选中态）。目标工具「Claude Code | Codex」改成工具栏弹出按钮（终端图标 + 名字 + 上下箭头，菜单里打勾，Esc 关），项目页和全局页一致。没用各工具的品牌图标，免得仿冒商标；要不要换真图标留给人定。
  - 全局矩阵列头：斜排 50° 的项目名改成横排两字母缩写 ES AL FC BS NK CA（悬停、读屏给全名），检查器「用到它的项目」列表也标上缩写，方便对照。筛选栏和表头并成一个吸顶块，表头从 74px 回到 30px。借鉴 Linear 的团队标识、Geist 头像组用小记号代替名字。
  - 快速勾选：「快速勾选」加两个长按钮改成勾选图标加「从未使用 5」「少数在用 3」两个短按钮，按钮里带对应状态的圆点，全文进 title。
  - 按钮统一六种：主、次、轻、危险（新增 `.b-d`）、禁用、图标（28px）与说明钮（18px ⓘ）；高度 28 / 小号 24，圆角 7 / 6，字重 500。按钮文字 2–6 个字，长对象名进 title：「加入瘦身托盘」→「加入托盘」，「转成套装「飞书办公」…」→「转成套装…」，「预览瘦身计划」→「预览计划」，「创建套装「飞书办公」」→「创建套装」等。
  - #9 的根因：`.fc button{color:inherit}` 的特异度高于 `.b-p`，主按钮在深色文字的容器里继承了正文色。改成零特异度的 `:where(.fc button)`、`:where(.fc a)`，删掉为链接按钮打的补丁。全局托盘、体检「创建套装」、活动「回滚」三处同类问题一起修好。
  - 说明段、注释行、图例折成图标加短标签或 ⓘ 说明钮：项目页地图下整行图例并进标题行（斜纹「全局」、圆点「待处理」、ⓘ）；其他加载项、登记、被覆盖、查不到来源、资产库脚注、套装说明、设置的隐私说明进 ⓘ；体检开头一句话改成三个数字加「先预览 · 写前留快照」。状态仍是圆点加短标签。
  - 活动徽标从橙底白字（对比不足）改成浅橙底深橙字。
  - 设计系统画板：色彩一节换新值和说明，组件一节改成六种按钮的样张和规格，分段控件说明，图标一节加「说明折进 ⓘ」，第 10 节交互规则加一条「图标优先，文字精简」。画板高 5620 → 5900。
- **没做**：ⓘ 和缩写列头只靠 `title`，键盘拿不到，记成 D-36；体检统计卡与列表重复仍在 D-35。

## 2026-11-21 方寸 2 审查：对抗式走查后重构（H-13）

- **谁让做的**：主会话转来的任务书，对「方寸 2 提案」做对抗式 UI/UX 审查并直接重构。只改画布上的 v2 画板，不改 `prototype/`、设计文档和应用代码。
- **方法**：本机无头 Playwright 加预览器，专家模拟走查，不是用户测试。证据截图在会话草稿目录 `review/`。
- **Agent 定，待人确认**（画布 1795255846-bf5b）：
  - 会落盘的按钮，点之前先列「会写入 · N 处」：漂移卡片、体检每条发现、历史回滚。原来「预览并应用」「回滚到此」「创建套装」点了就写，和 4.6 原则 3 不符。按钮写动作；完成后原地显示结果和撤销。
  - 全局瘦身计划按每项的建议分组：建议转套装的写成套装，在用项目的清单加上套装；没人用的移除；仍有项目在用的单独标橙。原来托盘一律「从全局移除」，会让 client-acme 丢掉在用的 lark-*。
  - 「同步」计划只放排进来、还没写到磁盘的变更，按原因分组，可以移出。没有排进来的变更时，按钮是次要样式、不带数字。原来的 4 处（tdd 链接、github MCP）和已在磁盘上的生效列表、活动 #127 重复。这会影响 6.3、6.8 的示例，记在 D-35。
  - 排进计划还没同步的停用，常驻不提前扣，改写「同步后约 N」。
  - 检查器的 × 只关面板；回到项目用「‹ 项目名」，沿用 P-06。
  - 窄于 960px 时工具栏保留窗口按钮和侧栏开关，侧栏浮出。侧栏底部回到 6.1 的带文字入口。
  - 地图上待处理的块用圆点标出（蓝框压在蓝块上看不见），并加图例。
  - 键盘挂在画板根元素的 onKeyDown 上，不是全局监听；焦点管理要等实现时做，记成 D-34。
  - 活动页漂移、tdd 的差异行数改成和项目页一致（+3 −1）。

## 2026-11-21 方寸 2 设计提案（H-13）

- **人说**：看了第一版（在原项目页上修七处，画板 MainNext）后说：「我要的不是小修小补，而是更好的设计系统，卓越的UI/UX设计，所以我才让你去参考一些设计网站，结合我们产品给出一个新的最佳设计。」
- **Agent 做的**：删掉 MainNext；在画布新建分页「方寸 2 提案」（`launch` 指向它），放设计系统 `v2-DesignSystem` 和七张页面 `v2-Main`、`v2-Checkup`、`v2-Global`、`v2-Activity`、`v2-Library`、`v2-Bundles`、`v2-Settings`，最后一版 1795252792-e73f。现行画板、`prototype/`、设计文档都没改。
- **Agent 定，待人确认**：
  - 诊断：现行界面像通用后台表格，产品最独特的「看见加载了什么、谁在占用」只剩一根细条；窗口条加页头约占 92px；要人决定的事和参考信息不分主次。
  - 方向：每页一个视觉主角（见 BACKLOG H-13）；状态操作区做成决定卡片；macOS 原生骨架；动效只交代因果。
  - 参考：OrbStack（贯通侧栏、工具栏标题加副标题、右侧详情的页签）、DaisyDisk 与 macOS 存储空间条（按占用面积画）、Interface Index 里的 Vercel 部署列表和 GitHub Desktop 变更列表、Emil Kowalski《Train your judgement》的动效规则、Rauno《Interaction design》。Nicelydone 被 Cloudflare 人机验证挡住，Refero、Mobbin 要登录，没用上。
  - 文案和示例数据照抄现行画板；P-09 已定的「分叉」新说法已用上。全局页里 frontend-design 的处理归为「移除」（建议文字本来就是从全局移除）。新增的说明文字（每页的副标题、设置里的隐私说明、各命令行写法如 `fangcun doctor --secrets`）是提案，写进文档前要人看。
  - 验证：本机预览器渲染八张画板都没有报错；项目页走过漂移三选一、可更新加入计划、停用全局税、同步计划、登记、历史、清单、Codex 切换、深色；体检处理一条后自动跳下一条；全局瘦身托盘到移除再撤销；活动回滚再撤销；套装勾选到应用；设置开关只读。

## 2026-11-21 项目页升级提案（已被「方寸 2 设计提案」取代）

- **人说**：贴了一份「设计升级」任务书，要求参考 Nicelydone、Refero、Interface Index、Rauno、Emil Kowalski、Apple HIG、Geist 等，升级页面的布局、层级、视觉、状态和动效，目标平台偏 macOS。Agent 先问两件：
  - 做哪个页面：人说「全部，优先设计项目页。」
  - 怎么走流程：人选「先改原型画布（推荐）」。其余：应用里开实验分支；只出提案。
- **Agent 定，待人确认**（H-13 逐条列出）：
  - 升级稿作为新画板 `MainNext` 发到画布（版本 1795250779-c995），放在原项目页右边一列，标题注「升级提案：待人确认，未进设计文档」。原画板、`prototype/`、设计文档都没改。
  - 文档写定的文案不动，例如「同步 · N」。检查器顺序按 6.3 的编号把状态操作区提前，和 6.1 的写法有出入，留给人定。
  - 参考：Interface Index 的 Vercel 部署列表（圆点加短标签的状态列、右对齐的数字列）与 GitHub Desktop 的变更列表（单一选中、行内状态、右侧检查器）；Emil Kowalski《Train your judgement》的解析（高频操作不加动效、入场用 ease-out、按压缩到 0.97、可切换的元素用 transition 以便中途打断、不做两层入场动效）；Rauno《Interaction design》（高频的菜单与命令面板不加动效）。Nicelydone、Refero、Mobbin 的 MCP 没接，公开页面要登录或超时，没用上；Apple HIG 页面靠 JS 渲染，没读到正文。
  - 验证：本机预览器渲染，默认、选中漂移项、可更新、在本项目停用、同步计划、Codex、折叠、深色、1100 宽、860 宽都截过；漂移选「分叉」并应用、键盘 Tab 焦点走通。截图在会话的草稿目录，没进仓库。

## 2026-11-21 批 5：漂移与更新（M1-15、M1-16）

- **人说**：「你合并然后同步开始批5」。Agent 合并 #36 后开工前问四件，人都选推荐项（结论写进 F4、F6、9.3）：
  - 链接模式的漂移：「监听正本，先保存再还原（推荐）」。其余：正本只读、链接模式不报漂移；只报不处理。
  - 分叉：「变成项目自己的文件（推荐）」。其余：项目内来源 `path:`；只存本机资产库。原型的说法要改，记成 P-09。
  - 回流：「写回并提交（推荐）」。其余：只写回工作目录；只出补丁。
  - 上游检查：「启动时一次 + 手动（推荐）」。其余：再加每 6 小时；只手动。界面里的手动入口没定，记成 D-32。
- **Agent 定，可逆**：
  - 差异用 `similar`，文件监听用 `notify`（macOS 走 FSEvents），都是第 7 节没定的工程选型。监听只盯资产库正本和各已登记项目的 `.agents/skills`，一阵变化停 0.5 秒后检测一次。
  - 漂移按台账判断：入库模式比实体目录和台账里的哈希，链接模式比正本目录和它的名字（名字就是哈希）。不单独存漂移状态：待处理记录读的时候按现状结算，处理过的显示「已记录」；同一处漂移在处理前只记一条。
  - 回流在出计划时用临时索引造好提交（只写 git 对象，不动分支、工作目录、索引），提交时间也在这时定，所以计划里的新版本号就是最后的提交；应用写完文件后才 `update-ref`（分支被别人挪过就失败、按快照还原）。来源仓库没设 `user.name` / `user.email` 时报错，不替用户编身份。来源目录在这份计划里算写入范围、单独一个快照范围。
  - 上游检查：跟随分支的取分支最新，`pin` 的和没写约束的取默认分支最新；内容哈希不同才算可更新。升级 `pin` 的项会改清单的 `pin`；来自套装又固定了版本的项不升，写一条说明。
  - 同步遇到正本被改过的项不再删它的链接（原来会当成清单里去掉的项删掉），照旧记账，等漂移处理。
  - 「可更新」块的勾选照原型是「加入同步计划」，暂存成 `ManifestEdit::Upgrade`，「同步 · N」时一起出计划，其他项目各留快照。
  - 漂移的命令行处理（回流 / 丢弃 / 分叉）第 5 节没有，留给 M1-23，`fangcun status` 先列出来。

## 2026-11-21 批 4：密钥、个人层的 MCP、清单页签（M1-17、M1-27、M1-31 至 33）

- **人定**：人说「完成批4」。Agent 开工前问四件文档没写到的事，人都选推荐项（原话是选项本身，结论写进 F6、第 5 节、9.3）：
  - Claude Code 的明文：「引用+个人层（推荐）」。其余：只写个人层；只写引用。
  - Codex：「只写引用（推荐）」。其余：借用户层按字段合并；Codex 不同步。
  - 录入方式：「命令行录入（推荐）」。其余：外壳弹系统输入框；界面输入框。
  - 已有明文：「登记时一并存入（推荐）」。其余：连体检一键迁移一起做；都不做。
- **Agent 定，可逆**：
  - 钥匙串的库用 `security-framework`（只在 macOS 编译），服务名 `fangcun`、账户名是密钥名称。没用 `keyring`：MVP 只有 macOS，少一层依赖；别的平台返回「还没有钥匙串支持」，不静默失败。
  - 规则 9「不进快照」的做法：应用计划存快照前，按全部台账里个人层 MCP 的位置读出方寸写的明文，换成 `«fangcun-secret:<名称>»` 存；回滚和失败还原时从钥匙串取回，钥匙串里没有就挡住回滚。文件哈希仍记原文的，回滚的「后来改过」判断不变。
  - 适配器加 `[mcp-fields]` 的 `env-reference`（Claude Code `${` `}`）和 `env-forward`（Codex `env_vars`），2026-11-21 对照两份 MCP 文档核实。
  - 台账加 `mcp-personal` 一种键，记服务的完整键路径和「变量 → 密钥」；个人覆盖加的 MCP（M1-27）和带明文的那一条走同一条路。
  - 项目页：个人层带明文的那条显示「密钥在钥匙串」，项目层只写引用的那条并进它的「在哪一层声明」，不单列；Codex 那条显示「密钥取自环境变量」。
  - 「写入了哪些文件」改成从台账取（原来是工具读的位置，位置已在字段表里）；指令文件经 `@` 带入的文件挪进「为什么」的说明。
  - 「最近活动」按记录里的路径、说明、标题匹配这一项的名字（和它用的密钥名），最多 5 条，点了跳活动页并选中那条（`/activity?record=`）。
  - 清单页签旁边照原型显示项目卡片；源文件视图里看起来像明文密钥的值打码。
  - `Library::ingest` 收 MCP 没做：它是资产库的事，挪到批 6（M1-20）。体检「明文密钥」的一键迁移仍在 M1-26。

## 2026-11-21 v0.1 不签名公证

- **人说**：「我没有 Apple Developer Program，暂时也不想办」。
- Agent 查了 Homebrew 的现状：官方 cask 仓库 2026-09-01 起不收未签名、未公证的应用，`--no-quarantine` 不再管用；自建 tap 仍可以。较新的 macOS 上未签名应用要在「系统设置 → 隐私与安全性 → 仍要打开」放行。
- **人定**：「Releases + 自建 tap，不签名（推荐）」。其余选项：只用 GitHub Releases；只面向开发者，不发 dmg。
- **Agent 定，可逆**：不在 cask 的安装脚本里清隔离属性（等于悄悄绕过 Gatekeeper），只在说明里教用户放行。H-12 关掉；R-02、R-03 按此改。

## 2026-11-21 第一个对外版本 v0.1 的范围与批次

- **人说**：「从当前产品实现情况、原型情况来看，回归产品核心目标，如果要快速构建上线第一个用户可用版本。请调整下接下来的任务计划。能一起做的尽量一起做。」
- Agent 先问三件。范围那一问人没选，回「项目页目前似乎也没完整实现，相对于原型」。Agent 逐块对照 Main 画板，项目页还缺：漂移块与页头徽标、可更新块、来源未知块、⌘K、清单页签（三张文件卡、结构化 / 源文件）、「写入了哪些文件」、「最近活动」；后三项 BACKLOG 里原来就没有。补上后重问。
- **人定**，都选推荐项：
  - 范围：「项目页补齐 + 资产库 + 发布（推荐）」。其余选项：只补齐项目页就发；完整 M1 再发。
  - 漂移：「全做，回流只对本地源（推荐）」。其余选项：先做检测 + 丢弃 + 分叉，不做监听；v0.1 不做漂移。
  - 分发：「签名公证 + Homebrew（推荐）」。其余选项：先不签名小范围试用；只从源码构建。
- **Agent 定，可逆**：按页面和共用的代码分成四批（BACKLOG「v0.1 计划」）。批 4 项目页的数据与密钥，批 5 漂移与更新（共用差异视图、活动页待处理、上游检查），批 6 资产库与收编，批 7 发布。Apple Developer 账号要人去办、要几天，现在就进「待人处理」（H-12），不等批 7。包标识（D-16）批 7 开工时问。

## 2026-11-21 H-10、H-11：M1-18 的两处界面，M1-02 怎么实测

- **人定**：人说「一个个确认」，三问都选推荐项。
  - 清单里已停用的全局项：「显示『在本项目恢复』（推荐）」。其余选项：只显示状态不给按钮；不显示这一块。
  - 全局税块第二个按钮：「写『改为套装…』（推荐）」。其余选项：照原型写套装名，按成员给建议名；M1-19 前去掉。
  - M1-02 实测：「Agent 用 claude -p 测（推荐）」。其余选项：人自己试；先不测，按「会一起关掉」的保守假设。
- 写进 6.3、9.3；原型待改 P-08。
- **H-11 实测结果**（claude 2.1.329，临时目录，临时全局 skill 测完已删）：全局与项目有同名 skill 时只加载全局那份；项目 `.claude/settings.json` 的 `skillOverrides` 把这个名字设 `off` 后，两份都不见了，项目那份不会顶上来；只关项目独有的 skill 正常。所以 M1-02 不能靠「在本项目停用全局那份」让项目那份生效，处理只有「转成套装」「从全局移除」。
- **Agent 定，可逆**：检查器停用全局 skill 时，项目里有同名的就加一句提醒（两份一起关掉）；按钮不置灰，因为有人确实想两份都关。

## 2026-11-21 M1-18 按项目停用：Claude Code 的 MCP、Codex 的个人停用

- **查到的事实**：Claude Code 文档里，能提交的 `disabledMcpjsonServers` 只管项目 `.mcp.json` 里的服务；用户层、本地层的服务按项目开关只有 `/mcp`，记在 `~/.claude.json` 按项目的 `disabledMcpServers`；`deniedMcpServers` 能提交，但是拒绝策略，文档没说能当按项目停用。`skillOverrides` 的值有 `on`、`name-only`、`user-invocable-only`、`off`，用户、项目、本地设置里只按名字匹配。
- **人定**：Claude Code 停用全局 MCP 写在哪：「~/.claude.json 本机开关（推荐）」。其余选项：项目 `.claude/settings.json` 的 `deniedMcpServers`；Claude Code 不支持，置灰给「转成套装」。
- **人定**：个人覆盖的停用对 Codex：「Codex 不支持个人停用（推荐）」。其余选项：写全局 `~/.codex/config.toml` 按路径停用项目层 skill；照样写进 `.codex/config.toml`。
- **Agent 定，可逆**：通配在同步时按工具实际读到的名字展开，展开后的名字记进台账，从清单里删掉时只撤自己写的项。读 `skillOverrides` 时 `off` 和 `user-invocable-only` 都算不进上下文。
- **Agent 定，可逆**：检查器的「在本项目停用」照 6.8 先加入同步计划（界面暂存，`state/staged.ts`），「同步 · N」时内核 `plan_sync_with` 把改清单和写开关合成一份计划；没有单独的停用命令，命令行是改清单后 `fangcun sync`。合成一行的项（lark-* 16 项）写全部成员的名字，不自动合成通配。Codex 按字段合并时项目里只写了 `enabled` 的那条按开关折算到全局那份上，不另出一行。清单里已停用的项给「在本项目恢复」、第二个按钮写「改为套装…」，这两处文档和原型都没有，进 H-10 待人确认。

## 2026-11-21 项目卡片：取消「‹ 项目名」，已登记项目也有

- **人定**：人看了 #35 后说「点检查器顶部的「‹ 项目名」 这个取消吧。已登记的项目没有项目卡片，也可以加上保持一致。」
- Agent 再问两件，人都选推荐项：
  - 已登记项目默认显示什么：默认项目卡片（推荐）／有漂移先看漂移，没有才看卡片／照旧选第一项，卡片只能靠空白处、Esc、侧栏进。
  - 卡片放什么：字段加「待处理」（推荐）／只放字段／字段、待处理加「最近活动」。
- **结论**：写进 6.3「项目卡片」和 9.3。原型待改 P-07，实现 M1-30。
- **Agent 定，可逆**：已登记卡片的状态徽标按列表里的待处理项数：有漂移写「N 处漂移」，否则「N 处可更新」，都没有写「已登记」；字段只让等宽的（路径、清单）任意断行，免得「20k」断开；物化方式清单没写时显示「链接」（同步时的默认，`materializer/sync.rs`）。物化方式和目标工具由内核放进 `EffectiveContext`，界面不读清单。

## 2026-11-21 未登记目录回到项目卡片

- **人定**：人试用批 3 后说「在项目页，初次点击左侧项目时，右侧会显示项目详情。但点击项目里 skill 后会丢失项目详情后就没办法再次进去了。有没有更好的一种呈现交互方式」。Agent 给了四个选项：加返回路径（推荐）／项目信息挪到页头、「登记…」做页头主按钮／项目作为列表第一行／检查器加「项目 | 选中项」两个页签。人选推荐项。
- **结论**：选中某一项时，检查器顶部有「‹ 项目名」，点它回到项目卡片；点列表空白处、按 Esc、再点一次侧栏里同一个项目也行。写进 6.3「未登记目录的检查器」和 9.3。原型待改 P-06，实现 M1-29。
- **缘由**：缺口是 Agent 在批 3 里留下的（见下条「未登记目录的检查器」），只定了默认看项目卡片，没定怎么回去。
- **没定的**：已登记的项目没有项目卡片，默认选中第一处漂移或第一项，不在这次范围内。

## 2026-11-21 批 3 界面里 Agent 做的取舍

人说「这些都搞定再开始批3」。下面都是 Agent 定，可逆，没有和第 7 节技术选型冲突的。

- **「添加项目…」的选文件夹面板**：外壳加官方插件 tauri-plugin-dialog（带进 tauri-plugin-fs），只从 Rust 一侧调，capabilities 不开插件权限，界面拿到的只是路径。守住「界面只经 ipc 取数据」。
- **提示条加「撤销」**：原型的提示条只有「好」。M1-13 写着「应用后的提示条与撤销」，所以加了「撤销」；点了先出回滚计划，不直接回滚（预览先于写入）。为此 `Applied` 加了 `record`（活动记录编号）。
- **内核只留最近 64 份没应用的计划**：界面预览一次出一份，不留上限会一直涨。
- **历史页签走内核的 `history`**：判断「当前磁盘状态」是业务逻辑，不放界面。规则：最新一条已应用、不是回滚的写入。
- **体检的一键动作**：`Finding` 加 `ready`，内核 `plan_finding` 按编号分派；界面不认类别。原型是点了直接处理，这里按 M1-26 先弹变更计划。处理后的「已处理」状态和自动跳下一条没做（M1-28）。
- **设置保存**：改了立刻存（开关点了就存，数字框失焦或回车存，填 0 或空时回到原值）；只读模式下也能存，不然关不掉；只读开关变了，外壳重开内核。应用菜单在系统默认菜单的「关于」下面加「设置…」⌘,。
- **未登记目录的检查器**：默认看项目卡片（路径、清单、提交者、常驻），点列表里的某一项才看那一项。登记计划弹窗的「取消」换成「上一步」，回到物化方式弹窗，照原型。
- **界面文案**：「M0 只读，在 M1 开放」改成描述现状（「还没开放」「这一类的一键处理还没接上」）。

---

## 2026-11-20 出应用图标（D-30），`.icon` 先不做

- **人定**：人说「你帮我合并，隐私加固我已做，你可以按照这个出图」。Agent 合并 #32，H-07、H-08 勾掉。出图时查到 Tauri 2.12.4 的配置只认 `.icns`，没有 `.icon`。问人 `.icon` 怎么办：先不做、等 Tauri 支持（推荐）／现在让 Codex 用 Icon Composer 做好存起来／不要 `.icon` 只用 `.icns`。人选推荐项。6.10、9.3 已写；留 D-31。
- **Agent 定，可逆**：不用 Icon Composer 和 `tauri icon`，自己写 `tools/icons/build.js`（`pnpm icons`）：用 Playwright 把源 SVG 渲染成透明底 png，`iconutil` 拼 `.icns`，`.ico` 直接内嵌 png。这样 16 px 一档能单独用加粗的 `app-icon-16.svg`（`tauri icon` 只吃一张源图）。源 SVG 的数字照设计系统画板，不另调。

---

## 2026-11-20 原型 P-01 至 P-03：本地第一次改画布

- **人定**：P-02 画到一半，Agent 问「在侧栏选中未登记的 luyao-skills 时，中间的列表区显示什么」，三个选项：照常显示生效上下文（推荐）、显示一段引导、列表区不变。人选「照常显示生效上下文（推荐）」。写进 6.1、9.3。
- **发布**：本地终端会话用 Artifact 工具 `publish`（`url` 填画布、`root` 填暂存目录）发了 `Main`、`DesignSystem`、`Settings` 三张画板和 `canvas.json`，画布到 1795188646-7074。发布前画布的 1795172034-4599 和 `prototype/` 内容逐字节一致，只是版本号变了。
- **Agent 定，待人确认**（文档没写到的细节，见 BACKLOG H-08）：
  - P-01 应用图标的数字：1024 画布、底板 824 圆角 185；外方外缘 440、线宽 40、外圆角 96；内方 160 实心、圆角 32；内外方比 0.36，照侧栏标志的比例。深色外观画成深灰底、图形用深色强调色 `#7D93FF`；着色外观示意为灰。16 px 一档线宽只有 0.6 px，出图时单独加到 1 px（D-30 照此做）。菜单栏模板图 18 × 18 pt：外方外缘 14、线宽 1.5，内方 5 实心；「描边版」理解为没有底板、外方描边、内方实心，和侧栏标志同形；待处理圆点直径 5，外方右上角断开留空隙。
  - P-02 登记：未登记时不出「清单」「历史」两个页签（没有清单，也没有写入记录）；列表顶上一句「未登记：下面是 Claude Code 在这个目录实际加载的内容，只读」。侧栏项目行改成可点的按钮（示例只有 evals_studio、luyao-skills 能切换）；未登记时检查器显示「项目」卡片（路径、清单、提交者、常驻）和「登记…」按钮；登记弹窗两个选项「链接」「入库」，按提交者人数标「建议」并写出依据；变更计划写 3 个文件：`fangcun.toml`、`fangcun.lock`、`~/.fangcun/projects.toml`（照内核 `plan_init`）；应用后留快照 #128，检查器里可撤销，luyao-skills 挪进「已登记项目」，「项目」计数加一。「添加项目…」点了打开系统的选择文件夹面板，原型里不画。示例数据新加了「提交者 1 位」「项目层没有发现资产」两条。
  - P-03 设置：先按原设计画成单独小窗（浅色、深色两扇并排），人看后改了，见下一条「改设置的样式」。现在的画板里，Agent 定的是：图标栏不显示数字和标志；工具栏的「后退」回项目页，侧栏开关可以临时展开导航；每一行左边标题加一句说明，右边是控件；页底一行写设置文件的位置。
- **改设置的样式（人定）**：人看了 P-03 后说「设置页我想改为codex这种形式」，附了 Codex 设置页的截图。Agent 问两件：在哪里打开（主窗口内侧栏折成图标栏（推荐）／主窗口内占满整窗／仍是单独窗口换布局），目录怎么分（一页「通用」页内分两组（推荐）／一页加搜索框／拆成两页）。人都选推荐项。推翻了 2026-11-19 的「macOS 标准的设置小窗」，6.1、9.3 已改；原型见 P-04，画布到 1795189539-47ed。
- **侧栏加设置入口（人定）**：人看了新的设置画板后问「侧栏这里怎么进入设置页，我没找到入口」。原设计只有 `⌘,` 和应用菜单。Agent 问放哪里：底部加一行「设置」（推荐）／「重新体检」右边放齿轮／第六个导航项／不加。人选推荐项。改 6.1、9.3；原型见 P-05，6 张页面画板的侧栏都改了，画布到 1795189731-cf46。
- 影响：BACKLOG P-01 至 P-05 完成，加 H-08；`prototype/` 同步到 1795189731-cf46；有示例数据的 4 张画板（Main、Checkup、Global、Activity）会显示落后，实际只差侧栏的「设置」一行和 Main 的登记流程（实现 M1-24、M1-25 时跟上）。

---

## 2026-11-20 改主意：本地用 Claude Design，全局打开遥测，其余尽量关

- **人定**：看过遥测调查后，人让 Agent「打开遥测试一次看能不能用画布」。试通后问遥测怎么开，人先问开源替代（Agent 列了 OpenDesign、mockup-canvas、Doop、Onlook 等，没有能完整复刻的），最后说「我力竭了，用Claude的design吧，我也不想单独开会话设置遥感，感觉以后新开会话也会忘记。但想想办法尽量保护我的隐私。」
- **实测**（单次会话不设 `DISABLE_TELEMETRY`）：Artifact `list_types` 返回 7 种类型含 Design；读画布时附带 Design 类型的改法说明；`list` + `scope: "files"` 列出 41 个文件，`project/` 下 8 个能逐个读；改法是把改过的文件放进一个目录再 `publish`（`url`、`root`）。发布还没实测。`canvas.json`、`Main.dc.html` 与 `prototype/` 逐字节一致。
- **全局设置**（`~/.claude/settings.json`，Agent 改）：删 `CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC`、`DISABLE_TELEMETRY`；留 `DISABLE_ERROR_REPORTING`、`CLAUDE_CODE_DISABLE_FEEDBACK_SURVEY`；`DISABLE_BUG_COMMAND` 换成现名 `DISABLE_FEEDBACK_COMMAND`。
- **隐私上能做的**（Agent 读 2.1.323 代码所得，没抓包）：遥测里没有位置、时区字段，位置只能从 IP 推。打开后新增的第三方是 Datadog（`http-intake.logs.us5.datadoghq.com`），代码里没有单独关它的开关，只能在 `/etc/hosts` 挡掉，要人用 sudo 做。另外建议人在 claude.ai 隐私设置里关掉「用于改进模型」。见 BACKLOG H-07。
- 影响：AGENTS.md「原型怎么读」、WORKFLOW「同步原型」改成在终端的本地会话里做，云端作备用；`pnpm workflow` 的提示同步改。H-06 改成本地做。

---

## 2026-11-20 原型不搬到本地，继续在 claude.ai web 端改和同步

- **人定（三步）**：
  1. Agent 查清原因后问「~/.claude/settings.json 怎么改」，人先选「不改，退回 web 端」。其余选项：删变量并补 `DISABLE_AUTOUPDATER=1`（推荐）；删变量也删 `DISABLE_TELEMETRY`；只删变量。
  2. 人随后说「那你删掉这个CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC然后试下嘛」。Agent 只删了这一行，其余不动。
  3. 试下来改不了画布，Agent 推测要拉 feature flag，提议单次不设 `DISABLE_TELEMETRY` 再试。人说「我担心泄漏个人地理位置，这个信息不应该被anthropic获取」，不试，`DISABLE_TELEMETRY` 保留。
- **查清的事**（官方文档 env-vars、artifacts 两页，加两次本地实测）：
  - `CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC` 设了就关 Artifacts，设成 `0` 也关，只能删。删掉后终端里的交互式 `claude` 有 Artifact 工具（`-p` 里仍没有）。
  - 能读：画布归人所有、私有，类型 Design，最新版本 1795172034-4599（比 `prototype/` 的 1794656963-e22c 新，工具提示有共同编辑者发布过）。
  - 不能改：`read` 只返回 Design 类型的运行时外壳，拿不到 `project/canvas.json` 和 `*.dc.html`；asset store、db 都是空的；`list_types` 返回「type catalog isn't available to it yet」；没有 `/design`。publish 只能发单个 HTML，会把画布整个换掉，不能用。
  - `DISABLE_TELEMETRY` 也停 feature flag 拉取（文档原文）。类型目录是否靠 flag 没验证。
- 影响：AGENTS.md「原型怎么读」、WORKFLOW「同步原型」不改，原型仍在云端会话里改画布、同步、开 PR，见 BACKLOG H-06。本地可以用 Artifact 工具 `read` 画布看版本号，判断 `prototype/` 落没落后。

---

## 2026-11-20 想在本地用 Claude Design 设计原型

- **人定**：人问原型能不能在本地做、免得两地操作，并补充「原型设计这块我是希望用 Claude Design 的能力的」；之后说「如果可以本地设计原型，我计划下一步先把这块本地配置搞定」。
- **Agent 查的结果**：Claude Code 的 `/design`、`/artifacts` 能在本地画、挂接 Claude Design 画布（要求 v2.1.265+，本机 2.1.323），但只在终端 CLI 和 Claude 桌面应用里，`-p` 与 VS Code 插件里没有；`CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC` 会关掉它，本机全局设置里开着。四次只读测试（VS Code 会话、`-p`、继承插件环境的交互式终端、干净环境的交互式终端）都没有 Artifact 工具。独立的 claude.ai/design 2026-12-14 关闭。`/design-sync` 只把 React 组件库单向传上去，对「墨格」用不上。
- 影响：STATUS「下一步」第 1 条。是否改全局设置等人定。同日人定不改，见上一条。

---

## 2026-11-20 批 3 之前先改原型

- **人定**：合并 #28 后人说「等合并完，下一次先把原型需要做的部分给做了」。下一次会话先在云端改画布 P-01、P-02、P-03 并同步，再开批 3。
- 影响：STATUS「下一步」。

---

## 2026-11-19 同步、回滚、收编（批 2：M1-10 至 12）

- **人定**：人说「合并，然后做下一批」。Agent 开工前问了四件文档没写的事，人都选了推荐项：
  - 链接模式的 `.gitignore`：「在 .gitignore 里维护一段（推荐）」。其余选项：不管 .gitignore；写进 .git/info/exclude。
  - 目标位置已有不受管的副本：「都替换，不同的标橙（推荐）」。其余选项：一样的才替换；一律不碰。
  - 收编时有分叉：「各存一版，内容不变（推荐）」。其余选项：收编时选一份当正本；有分叉就不收编。
  - 收编后来源未知的项：「只换链接，不改清单（推荐）」。其余选项：新增来源写法 `library:`；收编时要求补来源。
- **Agent 定，可逆**：
  - 命令行 `fangcun rollback N` 是「回滚到快照 #N」，即撤销留下快照 #N+1 的那条记录，和 6.7 回滚预览的标题一致；界面按记录编号回滚（`plan_rollback_record`）。项目的第一条记录写「回滚到登记前」。
  - 替换整个目录时，里面每个文件照样进快照、能回滚，计划里只列目录那一行并写明文件数（「替换 36 个文件」），和 6.8 线框图一致。
  - 个人覆盖加的 skill 一律用链接并写进 `.gitignore`；个人覆盖加的 MCP 要写进工具的个人层，这次不做（M1-27）。用了 `secret:` 的 MCP 等钥匙串（M1-17），已经写过的不删。
  - `sync --frozen` 先校验、不一致就失败，一致再照常出同步计划；CI 要加 `--yes` 才写（第 5 节「不在终端又没加 --yes 只打印」不变）。每次校验在本机记一条「校验」：一致是「已记录」，不一致是「失败」。
  - 快照补记每个路径写入后的样子；回滚时现状和它不同就是「后来也改过」，计划挡住（`ChangePlan.blocked`），提示先回滚最近动过它的那条。「已回滚」不改旧记录，读的时候从回滚记录的 `reverts` 算。
  - 快照保留期写进 `settings.toml`（`snapshot-days`、`snapshot-keep`），每次应用后清理；没有快照再引用的文件对象一起删。
  - 收编只换工具目录里的实体目录；资产库在出计划时就存（和写锁一样是方寸自己的缓存）。
  - 依赖：`serde_json` 打开 `preserve_order`、新增 `toml_edit`（`toml` 1.x 本来就依赖它），为了按键合并时不打乱别人的键和注释。
  - `.agents/skills` 写成同步模块里的常量：它是 F4 定的共享位置，不是某个工具的路径。其他工具的 skill 目录从适配器查。
- 影响：设计文档 F1、F4、9.3；BACKLOG M1-10 至 12、M1-26、M1-27；`materializer/{sync,ledger,rollback,adopt}.rs`、`snapshot.rs`、`journal.rs`、`settings.rs`、`kernel.rs`、命令行；`Cargo.toml`。

---

## 2026-11-19 登记时反推清单的四条规则、导出命令、设置页（M1-08、M1-09、M1-24）

- **人定**：人说「开始」后，Agent 开工 M1-09 前问了四件文档没写的事，人都选了推荐项：
  - 来源查不出的 skill：「只写查得出来源的（推荐）」。其余选项：新增来源写法 `project:`；登记时顺带收编。
  - MCP 的明文密钥：「换成 secret: 引用（推荐）」。其余选项：含明文的服务整条不写；这次不反推 MCP。
  - 指令正本：「按引用关系定（推荐）」。其余选项：独立时取更大的那份；独立时不写 `[instructions]`。
  - 目标工具：「看痕迹和会话记录（推荐）」。其余选项：总是两个都写；只看会话记录。
- **人定**：做到 M1-08 导出时问入口，人选「新增 fangcun export（推荐）」。其余选项：lock 时顺带更新；两者都要；M1 先不做导出。M1-24 设置页人选「标准「设置…」小窗（推荐）」。其余选项：侧栏底部的导航项；只用命令行和文件。
- **人定**：Agent 提议「一批一个分支、一个 PR，每条一个 commit」，人回「开始」，按此做批 1。
- **Agent 定，可逆**：
  - 不带 `--from-existing` 的 `fangcun init` 只写 `[project].targets`，不反推资产。文档只写了带参数的用法。
  - GitHub 来源在上游历史里往回找最多 200 个改过这个目录的提交，取内容哈希和本机一样的那个锁定；找不到时锁定约束下最新版并提示「同步时会换成锁定的版本」。最新版里已经没有这个 skill 的（改名或删掉），到历史里按目录名找。
  - 反推时第一次用到的本地来源在出计划时就记进 `~/.fangcun/sources.toml`（和解析时存资产库一样，是方寸自己的目录），不等应用。
  - 带清单的仓库自动登记时直接写 `projects.toml`，不出计划、不记活动；只读模式下不登记。
  - 变更计划加 `notes`（说明、留意、风险三档），界面显示在计划上方，命令行打印在标题下面。
  - `Sources::fetching_once`：一个用例里同一个仓库只拉一次（article 的 21 项同一个仓库）；默认仍是每次解析都拉。
  - v1 哈希的排序照 ICU 根排序对 ASCII 的规则近似（标点、数字、字母，小写在前），非 ASCII 排最后。W-13 的 CI 比对兜底。
  - 9.2 定的「检测到多人协作的仓库时建议入库，登记项目时询问一次」：多人协作按项目 git 历史最近 500 个提交里的作者邮箱数算，名字以 `[bot]` 结尾的不算，两位及以上建议入库。命令行在终端里登记时问一次，回车取建议；`--yes`、不在终端里时直接取建议。`mode` 总是写进新清单。
- 影响：设计文档 F3、第 5 节、6.1、9.3；BACKLOG M1-08、M1-09、M1-24、M1-25、P-03、W-13；`resolver/infer.rs`、`manifest/interop.rs`、`manifest/render.rs`、`library/source.rs`、`registry.rs`、`kernel.rs`、命令行；CI。

---

## 2026-11-19 清单与锁（M1-07）

- **人定**：命令行怎么确认变更计划，选「打印计划再问，--yes 跳过（推荐）」。其余选项：默认只预览，--apply 才写；直接写，写完打印做了什么。写进第 5 节与 9.3。
- **Agent 定，可逆**：
  - 写锁时解析出的版本当场存进资产库。资产库是方寸自己的缓存，不算写用户的文件，不等 `apply`。
  - 两个套装声明同一项时，清单里排在后面的套装盖过前面的（文档只定了项目清单盖过套装）。
  - 个人覆盖可以写 `[project] bundles`，加的套装算个人层，不进锁；`targets`、`mode`、`budget` 不能写。
  - MCP 与指令的锁也带 `bundle` 字段（7.4「来自套装的项写 bundle」）；锁里 skill 的 `path` 总是写，在仓库根目录时是空字符串。
  - MCP 的哈希：命令、参数、环境变量（按名字排序）拼成 JSON 再 SHA-256。
  - 写锁的活动记录类型用「同步」：6.7 的类型表里没有「锁」，「同步」的说明是按清单与锁物化。
  - `plan_lock` 只对已登记的项目出计划，没登记时提示先 `fangcun init`。
- 影响：`manifest/`、`resolver/lock.rs`、`kernel.rs`、命令行 `--yes` 与 `confirm_and_apply`。

---

## 2026-11-19 来源的实现（M1-06）

- **Agent 定，可逆**：
  - git 和 skills.sh 的请求都调本机的 `git`、`curl`，不引入 git 库和 HTTP 库。理由：私有仓库直接用用户已有的凭据；依赖少。git 关掉交互提示，要密码时直接失败。
  - GitHub 缓存是裸仓库，每次解析都 `fetch` 一次；解析只在写锁、升级时发生，不在只读查询里联网。
  - `pin` 先当标签找，找不到再当提交（至少 4 位十六进制，挡住 `--upload-pack=` 这类参数注入）；清单没写 `pin`/`track` 时取默认分支。
  - 本地来源没写版本时取工作目录现在的样子，锁里没有提交。
  - skill 目录按 frontmatter 的 `name` 找，没写 `name` 时用目录名。
  - skills.sh 返回的来源不是 `owner/repo` 的丢掉，只落 `github:`。
  - `frontmatter` 也从 `scanner::fsutil` 挪进 `library::content`（同 M1-05 的分层理由）。
- 影响：`library/source.rs`、`library/git.rs`、`library/market.rs`、`error.rs`（`Error::Source`）、`paths.rs`（`sources_file`）。

---

## 2026-11-19 来源的三件设计，索引改回 SQLite

- **人定**：人说「先合并，然后再做M1-06」。Agent 开工前发现 M1-05 的索引用了 TOML，和 7.2「索引用 SQLite」不一致，先问人，再把 M1-06 文档没写的三件逐件问：
  - 索引：「改回 SQLite」。其余选项：用 TOML，改 7.2（Agent 推荐的）；先用 TOML，慢了再换。
  - `local:` 名字对应哪个目录：「本机来源表（推荐）」。其余选项：清单里直接写路径；名字就是已登记项目的目录名。
  - 仓库里的哪个目录：「按名字自动找，锁里记路径（推荐）」。其余选项：清单里必须写 path；只认约定目录。
  - 开发模式在哪声明：「个人覆盖里声明（推荐）」。其余选项：清单里写 dev = true；本地来源一律活链接。
- 结论写进 F2、7.2、7.4、9.3。下面「资产库（M1-05）」那条里「索引不用 SQLite」作废，其余取舍不变。
- Agent 查了 skills.sh：`skills` CLI 用的搜索接口是 `GET https://skills.sh/api/search?q=…`，返回 `source`（owner/repo）与 `skillId`，能落到 `github:` 来源。只在人主动搜索时请求。

---

## 2026-11-19 资产库（M1-05）

- **Agent 定，可逆**：
  - 索引不用 SQLite，用纯文本 `~/.fangcun/library/index.toml`。取代 2026-11-14「工程骨架」里暂定的 `index.sqlite`。理由：4.6「文件即真相」，资产只有几十项，不值得引入原生依赖。
  - 正本放 `library/objects/<哈希>`。skill 只存参与哈希的文件，`metadata.json` 也不存（`skills` CLI 自己的元数据），软链存成普通文件。这样正本的哈希等于源目录的哈希，存完能自校验。
  - 同名、同类、同来源算同一项资产；来源未知的同名副本是另一项。
  - 内容哈希从 `scanner::fsutil` 挪到 `library::content`：按分层，资产库在扫描器下面，不能反过来用扫描器的函数。`fsutil` 转出，扫描器的调用不变。
  - MCP 入库推到 M1-17：配置里可能有明文密钥，不能原样存进库。
  - 资产库写自己的目录，不经变更计划；只由写入用例在 `apply` 时调。
- 影响：`library/`、`scanner/fsutil.rs`、`paths.rs`（去掉 `index_db`）、ARCHITECTURE 模块表与实现要点。

---

## 2026-11-19 写入的地基（M1-04）

- **Agent 定，可逆**：
  - 全局写入只认完整支持的工具（Claude Code、Codex）在适配器里声明的全局与个人位置，并且只认主目录下的。企业托管的 `/Library/Application Support/ClaudeCode` 和 Codex 的 `/etc/codex` 不写：它们不归用户，7.5 的「已知工具配置目录」按用户自己的理解。
  - 已登记项目的整个根目录都在范围里，只排除 `.git` 下。登记主目录本身、主目录的上层或 `~/.fangcun` 里面的目录不算项目，免得一条登记把整个主目录放进范围。
  - 建目录可以建到全局位置的上层（没装过 Codex 时先建 `~/.codex`），不超出主目录。
  - 计划的动作留在内核里，界面和命令行只拿到编号、标题和每一行；`apply` 只认内核出过、还没应用的计划。理由：计划经 IPC 来回一趟不能被改写，文件内容也不用过 IPC。
  - 快照按真实路径分范围；写 `~/.fangcun` 的动作记在计划指定的范围下。跨范围的记录 `snapshot` 只放第一个编号，和 6.7「列表里显示第一个编号」一致，检查器里写全的部分留到 M1-14。
  - 应用后不清扫描缓存，免得下一次查询全盘重扫、多记一条体检；要不要重扫由用例决定。
  - 命令行加全局选项 `--read-only`，第 5 节「配套：命令行」补了一行。设置文件 `~/.fangcun/settings.toml` 只有 `read-only` 一个键。
- 影响：`materializer/`、`kernel.rs`、`registry.rs`、`settings.rs`、两个外壳；ARCHITECTURE 规则 3、4，AGENTS.md「最要紧的三条」。设置页的界面记为 M1-24，要问人。

---

## 2026-11-19 内容哈希的细节（M1-03）

- **Agent 定，可逆**：7.4 定的是「与 `skills-lock.json` 同算法」，实现时读 `skills` 1.9.0 的 `computeSkillFolderHash`，照它补齐 7.4 没写的三处：含 NUL 的文件不换行尾；`.DS_Store`、`node_modules` 都计入；软链只跟随到目录以内。理由：人选这个算法的本意是导入导出对得上，细节不同就对不上。读不了的文件跳过，这一处和 CLI 不同（CLI 整个失败），扫描不该因为一个文件中断。
- 运行从 npm 包里抽出的 JS 被权限拦下，期望值改用 Python 参考实现算，没有执行下载的代码。
- 影响：`scanner/fsutil.rs`、设计文档 7.4。`.DS_Store` 会让副本归并误判分叉，记在 M1-05。

---

## 2026-11-19 M1 开工前的四件设计（M1-pre-05 至 08）

- **人定**：人说「先把要确定的确定了」。Agent 逐件给选项，人全部选了推荐项：
  - 全局层写不写：「写，但先收编再动（推荐）」。其余选项：写，不要求先收编；M1 不写全局层。
  - 只读模式：「保留成开关，默认可写（推荐）」。其余选项：默认只读，第一次写入前开启；去掉只读模式。
  - 登记入口：「三个入口，带清单的自动登记（推荐）」。其余选项：三个入口，带清单的也要手动登记；只有命令行和检查器的「登记」。
  - 登记表：「~/.fangcun/projects.toml（推荐）」。其余选项：有 state 目录就算登记；不建登记表，有 fangcun.toml 就算。
  - 快照内容：「只存要改的文件的原样，按哈希去重（推荐）」。其余选项：存差异（patch）；整个受管目录打包。
  - 公开市场：「skills.sh，落到 github 来源（推荐）」。其余选项：Claude Code 插件市场；M1 不做市场；npm。
- **快照保留期**：Agent 没先查 9.3 就把保留期又问了一遍，人选了「全部保留，手动清理」，和 2026-11-14 定的「默认 30 天，每个项目至少保留最近 20 个」冲突。Agent 说明冲突后再问，人选「沿用 11-14 的结论（推荐）」。其余选项：改成全部保留，手动清理；默认全部保留，可开启自动清理。6.7、9.3、原型都不改。
- **Agent 定，可逆**：「添加项目…」放在侧栏两组项目下面，「登记」放在未登记目录的检查器里（6.1），原型待改 P-02。skills.sh 没有可用搜索接口时，M1 退到粘贴链接或 `owner/repo`。
- 影响：设计文档 F2、F3、F6、6.1、7.5、9.3；BACKLOG H-05、M1-pre-05 至 08、P-02。ARCHITECTURE 规则 3 等 M1-04 时按 7.5 改写。

---

## 2026-11-19 M1 的拆法

- **人定**：「OK，你合并，合并后拆开M1」。
- **Agent 定，可逆**：
  - 按依赖分四段：地基（哈希、写入地基、资产库、来源、清单与锁、互通、登记）→ 最小闭环（物化、快照回滚、收编、同步面板、历史）→ 日常维护（漂移、更新、密钥、停用、同名冲突、MCP 测量）→ 套装与资产管理界面。理由：先让「登记 → 写锁 → 同步 → 回滚」能跑通，再在上面加功能。
  - 菜单栏常驻图标（6.1）不排进 M1：第 8 节 M1 的范围没列它，图标也要等 D-30。
  - 四件文档没写的设计不自己定，记为 M1-pre-05 至 08，做到对应条目前逐件问人。
- 影响：BACKLOG「M1 MVP 闭环」、H-05。

---

## 2026-11-19 适配器补读（M1-pre-04）

- **Agent 定，可逆**：
  - M1-pre-04 只做 M1 要完整支持的 Claude Code、Codex；其余只读扫描的工具挪到 V1-01，第 8 节本来把「更多工具适配器」排在 V1.x。
  - Codex 的系统 skill 放在 `~/.codex/skills/.system`（文档没写位置，对照本机），来源记 `builtin:codex`，免得 5 个自带 skill 都显示「来源未知」。4.2 的来源只列了 git、本地、市场三种，这是第四种写法，只用于显示，M1 不收编、不管理它们。适配器格式加可选字段 `source`。
  - `/etc/codex/skills` 是整台机器共享的 ADMIN 层，按全局层算。
  - Claude Code 插件的 MCP 和插件的 skill 一样只计数（F5「插件只看不管」）：`.mcp.json` 两种写法（服务放顶层、包在 `mcpServers` 里）都认，再加 `plugin.json` 的 `mcpServers`，按名字去重；`.mcpb` 包和网址按路径各算一个。
  - `--add-dir` 不读：它是会话参数，静态扫描不知道某次会话加了什么。
- 影响：`adapters/claude-code.toml`、`adapters/codex.toml`、`adapters/README.md`、内核 `adapter/schema.rs`、`scanner/collect.rs`。

---

## 2026-11-19 M1 开工前的三种格式（M1-pre-01 至 03）

- **人定**：人说「本地先进M1」。Agent 把锁、套装、停用与个人覆盖拆成十问，人全部选了推荐项：
  - 锁的格式：「TOML（推荐）」。其余选项：JSON；YAML。
  - 哈希算法：「与 skills-lock.json 同算法（推荐）」。其余选项：保留内核现在的算法；git tree 哈希。
  - 锁记哪些：「三类都记（推荐）」。其余选项：只记 Skill；三类都记，再加物化出的文件列表。
  - 文件台账：「本机 ~/.fangcun（推荐）」。其余选项：写进 fangcun.lock；项目里的 .fangcun/ 目录。
  - 套装写法：「和清单同结构（推荐）」。其余选项：只列资产名；只含 Skill。
  - 队友还原：「按锁还原（推荐）」。其余选项：套装文件也进项目仓库；套装当成来源。
  - 声明冲突：「项目清单优先（推荐）」。其余选项：报错让人选；套装优先。
  - 停用写法：「单独一节 [disable]，支持通配（推荐）」。其余选项：在 [skills] 里逐项写；[project] 里一个带类型前缀的列表。
  - 不支持按项目停用时：「置灰并说明，给替代动作（推荐）」。其余选项：自动把全局那份改成套装；不管，只写清单。
  - 个人覆盖：「清单的子集（推荐）」。其余选项：和清单完全同结构；只能停用和改版本。
- **Agent 定，待人确认**：
  - 问哈希时 Agent 描述的是本机 `skills-lock.json` 用的算法，后来读 `skills` CLI 1.9.0 源码发现那是旧版（v1，按 `localeCompare` 排序、路径接内容），现行 v2 是「路径按字节排序，路径、`\0`、长度、`\0`、内容，CRLF 换 LF，跳过 `.git`、`__pycache__`、`__pypackages__`、`metadata.json`」。人选的本意是导入导出对得上，所以 7.4 写 v2；读到 v1 的锁时和 CLI 一样先校验再换算。
  - 锁示例里的键名：`commit`、`tag`、`hash`、`bundle`，指令一节用文件名做键（`[instructions."AGENTS.md"]`），顶部 `version = 1`。哈希写十六进制不带前缀，算法变了就升锁的版本。
  - Claude Code 适配器 `per-project-disable` 改为 true，依据官方 skills 文档的 `skillOverrides`。
- 影响：设计文档 F3、6.5、7.4、9.3；`adapters/claude-code.toml`；BACKLOG M1-pre-01 至 03、M1-02。
## 2026-11-19 应用图标规范（D-29）

- **人定**：人说「OK」后，Agent 把图标规范拆成四问，人在选项框里都选了推荐项：
  - 图形：「方中之方，精修比例（推荐）」。其余选项：方中之方 + 层级刻度；印章「方寸」二字。
  - 底色：「黛蓝底、白图形（推荐）」。其余选项：纸白底、黛蓝图形；墨色底、白图形。
  - 外观：「用 Icon Composer 出全套（推荐）」。其余选项：浅色、深色两套；只出一套。
  - 菜单栏图标：「单色模板图，方中之方（推荐）」，选项原文含「有待处理时右上角加一个小圆点，数字放在菜单里」。其余选项：单色模板图、四格层级刻度；彩色小图标。
- **Agent 定，可逆**：6.1 原来写「角标数字」，按人选的菜单栏方案改成「小圆点，数字在菜单里」。
- 影响：设计文档 6.1、6.10、9.3；BACKLOG P-01（原型待改）、D-30（出图）。

---

## 2026-11-19 项目页检查器的被覆盖块（M0-23）

- **Agent 定，可逆**：
  - 「转成套装…」「从全局移除…」在 M0 是禁用的按钮，不像原型那样链到全局页。全局页同样的两个按钮也是禁用的，链过去也做不了；小字补「M0 只读，在 M1 开放」。
  - 原型只画了全局层赢的情况。下层赢时（例如 MCP 的项目层盖过全局），文案写「<层>层有同名 <类型>。<工具> 同名时以<层>层的为准，<这一层>里这份不加载，常驻成本为 0。」，只给「查看覆盖它的项」，不给两个全局动作，与 6.3 一致。
  - 文案里的层名、版本、工具名、类型按数据填，Claude Code 的 skill 下与原型逐字一致。
- 影响：`ProjectPage.tsx`、`ProjectPage.module.css`。

---

## 2026-11-19 待人处理七件，人逐条定

- **人定**：人说「先合并，然后过一下接下来需要我确认的几个问题」。Agent 合并 PR #10 后在选项框里列了七件，人的选择：
  - H-01 窗口按钮怎么验：「开屏幕录制权限（推荐）」。其余选项：你自己看一眼；打包前再看。
  - H-02 Agent 补的原型与示例数据细节：「都认可（推荐）」。其余选项：有要改的；先不看。
  - H-03 旧云端分支 `claude/zen-dirac-3ba2zc`：「删掉远程分支（推荐）」。其余选项：先对比再删；留着。
  - H-04 Actions 自动开 PR：「先不做，观察两轮（推荐）」。其余选项：现在就做；不做。
  - D-09 许可证：「MIT 或 Apache-2.0 双许可（推荐）」。其余选项：MIT；Apache-2.0；GPL-3.0。
  - D-16 包标识与显示名：「先不定」。其余选项：用我的域名倒写、显示名「方寸」（推荐）；保持 app.fangcun.desktop、显示名「方寸」；都保持现状。
  - D-17 应用图标：「先补图标规范再出图（推荐）」。其余选项：占位图标直接转正；我另外提供图标文件；先不定。
- **Agent 定，可逆**：MIT 许可的版权行写「Copyright (c) 2026 Fangcun contributors」，不写个人名。
- **Agent 定，可逆**：H-01 开权限后量得关闭按钮中心 19.50pt，目标 19.25pt，差 0.25pt 不再调。2 倍屏上是半个物理像素，系统按整像素画按钮，`y` 再改也到不了 19.25；放大图看与工具栏按钮在一条线上。M0-12 收掉。
- 影响：`LICENSE-MIT`、`LICENSE-APACHE`、各 `Cargo.toml` 与 `package.json` 的 license 字段；设计文档 9.2；BACKLOG 新增 D-29。

---

## 2026-11-19 示例数据跟上原型时的取舍（M0-22）

- Agent 定，待人确认：
  - 侧栏不加原型里的第二组「近 30 天的项目 · luyao-skills 未登记」。D-28 定的是 M0 只有一组，第二组 M1 起才有；截图对比里这一块算已知差异。
  - Checkup 示例数据不改。D-25 的 1.5 秒停留只影响「处理」之后的交互，M0 的处理按钮是禁用的。
  - 全局页 Global 示例数据只照抄 Claude Code 一侧的行，没有 AGENTS.md，所以「全文加载」只改了 CLAUDE.md。
  - 全局页检查器对指令文件补一行「用到它：— · 全文加载，没有触发可统计」，照抄原型。原来 `usedBy` 为空时整行不显示。
  - 被遮蔽那一份常驻写 0、不计入，`overriddenBy` 指向生效的那一份，和内核 `resolver.rs` 的给法一致。
- 影响：`apps/desktop/src/ipc/fixtures/`、`GlobalPage.tsx`。

---

## 2026-11-14 工作流成为项目的一部分

- **人定**：PR #8「开PR合并」。看过 Agent 列的卡点和 A 至 G 七条建议后，原话「EF也一起做，另外项目中整个地方也维护工作流或者loop，未来这套工作流本身也可以随着项目进展不断优化打磨。最终希望实现高自动化、高质量保证的效果。」即 A（云端开 PR）、B（原型待改清单）、C（待人处理入口）、D（文档减负）、E（截图对比）、F（窗口截图）都做，G（示例数据从原型生成）没提，留作 W-09。
- **Agent 定，可逆**：
  - 工作流写在 `docs/WORKFLOW.md`，带「摩擦记录」和「改进记录」，攒到 5 条摩擦或一个里程碑结束时复盘；改进项编号 W-xx，放 BACKLOG「工作流」。收工清单加第 5 步「记摩擦」。
  - 交接物只认 PR 和 BACKLOG 条目；人要做的事统一进 BACKLOG「待人处理」，编号 H-xx；原来的「要人定」里没定的三件移进去，定过的改名「已定」留着查。
  - 示例数据和原型的对齐按画板文件的 sha256 前 12 位记，存 `fixtures/prototype-sync.json`。基线取 PR #8 之前的原型（1794610127-a083），因为示例数据是照那一版抄的，所以现在 Main、Checkup、Global、Activity 四张显示落后。CI 只警告不失败：同步原型的 PR 天然先于示例数据。
  - `--compare` 在本机重渲原型再比，不用仓库里云端生成的截图，免得字体不同算出一片差异。差异只给占比、不设阈值：侧栏宽度差约 10px 会让整片内容错开。
  - `window-shot` 用 JXA 调 CoreGraphics 找窗口、`screencapture -l` 截图，不用 computer use，也就不受 AGENTS.md「Computer use 必须用 Codex」那条约束：它不点击、不输入，只截自己的窗口。对齐目标沿用「窗口按钮的位置」那条的 19.25pt。
  - 自动开 PR 的 Action（W-08）先不做，要人改仓库设置，进 H-04。
- 影响：`AGENTS.md`、`docs/WORKFLOW.md`（新）、BACKLOG、STATUS、ARCHITECTURE、`ci.yml`、`apps/desktop/scripts/`、`tools/workflow/`、`tools/prototype-preview/check.js`。

## 2026-11-14 原型全量对照

- **人定**：问「原型都改完了么」，Agent 提出逐张对照后人答「OK」。对照结果三问都选推荐项：原型三处「三处都改并同步（推荐）」；6.7 线框图「改成『同名冲突』（推荐）」；侧栏标题「统一叫『项目』分两组（推荐）」，即 M0 只有「近 30 天的项目」，M1 起「已登记项目」在上、「近 30 天的项目」在下只列未登记的目录。其余选项：只改骨架和折行 / 先不改；换一个 MCP 的例子 / 不改；始终叫「近 30 天的项目」/ M1 起改叫「已登记项目」。
- **Agent 定，可逆**：
  - 体检处理后在这一条停 1.5 秒再跳；这段时间里撤销或点了别的就不跳。文档只写「然后自动跳到下一条」。
  - 侧栏第二组的示例用 `luyao-skills`，取自体检页已有的仓库名，不另编数据；圆点用空心灰点，旁边写「未登记」。
  - 项目页预算条 MCP 有 4.8k，不算不一致：画的是测量过（M1-01）之后的样子，6.3 写的是没测量时的样子。
- 影响：原型 Library、Bundles、Checkup、Activity、Main；设计文档 6.1、6.7、9.3、第 6 节开头。

## 2026-11-14 原型跟上 D-19、D-21 时的取舍

- **人定**：原话「参考最新产品文档，按照要求更新原型 https://claude.ai/artifact/WAK5PGWGuUmNNAYS8hFcXq 。并且同步」。
- **Agent 定，待人确认**，文档没写到的细节：
  - 项目页全局层 frontend-design v1.1.0 那一行的状态写「覆盖项目同名项」，灰色，常驻 0.2k；项目层那一行常驻记「—」。预算总数不变。
  - 项目页切到 Codex 时，项目层 frontend-design 照常生效（状态「固定 v1.3.0」）：Codex 不读 `~/.claude/skills`。
  - 项目页「被覆盖」区的「转成套装…」「从全局移除…」暂时链接到全局页，下面一行小字说明两个动作处理的是全局那一份、都先出变更计划。
  - 「谁覆盖谁」下面的「这个工具同名时上层优先」小字用二级文字色，不用橙色：它是说明，不是要处理的状态。
  - 全局页 Codex 的 `~/.codex/AGENTS.md` 也改成「全文加载」，与 CLAUDE.md 一致（6.6 的状态表写的是指令文件）。
  - 全局页 frontend-design 的建议给「转成套装…」「从全局移除…」两个按钮，按 6.6 状态表的建议。
- **Agent 定，可逆**：D-23 只列了三处，另有两处旧说法与 4.3 相反，一并改了：活动页 g1 记录「frontend-design 被 2 个项目覆盖」改为「与 2 个项目同名冲突」；设计系统列表示例的划线行改为项目层 v1.3.0「被全局层同名项覆盖」。
- 影响：原型 Main、Global、Activity、DesignSystem 四张画板；设计文档 9.3 末尾一句改为已补上；示例数据见 BACKLOG M0-22。

## 2026-11-14 窗口按钮的位置

- **人定**：PR #6「OK，帮我合并主分支」；M0-12「是否居中你参考图判断」，并要求「STATUS 给我更新提交合并」。
- **Agent 定，可逆**：按截图判断不居中。对齐的目标是工具栏里其他按钮的中心（19.25pt），不是工具栏几何中线（19.5pt），差 0.25pt，取前者让一排按钮在同一条线上。`y` 用 17.5，Tauri 的配置接受小数。

## 2026-11-14 做 M0-19 至 M0-21 时的取舍

- **人定**：PR #5「推送进 PR #5，我来合并（推荐）」，即 Agent 推送并合并；M0-19 至 M0-21「合并后再做」，另开分支。
- **Agent 定，可逆**：只有明确的体检写记录，即桌面应用的扫描（启动、重新体检）和 `fangcun doctor`。命令行 `status`、`why` 顺带的扫描不记，免得每查一次就多一条体检。先跑别的命令、后 `doctor` 时补记那次扫描。
- **Agent 定，可逆**：活动记录写不进 `~/.fangcun` 时（没权限、磁盘满），记录留在本次运行的内存里，体检照常，不报错。
- **Agent 定，可逆**：「首次体检」「首次启动」指 journal 里从来没有体检记录，不再是每次启动都算首次。启动仍然先进体检报告页，没改。
- **Agent 定，可逆**：M0 读 `fangcun.toml` 只读 `[project].budget`，不按完整清单校验，免得 M1 才用的键让项目页报错；`budget` 本身写错（例如 `"12k"`）会报出来，不静默用默认值。
- **Agent 定，可逆**：「同名冲突」同样适用于 MCP（工具让全局那份生效或都加载时），Claude Code 与 Codex 的 MCP 实际都是项目层赢，所以眼下只出现在 skill。快速选择「从未使用」也选中同名冲突的行，与 6.6 改后的写法一致。

## 2026-11-14 M0 实现中留下的六件，人逐条定

人问「工作进行到哪了」后，Agent 把 D-15、D-18 至 D-22 逐条列成选项，每件三个选项、标出推荐项。人六件都选了推荐项（「OK」后在选项框里选的）。结论写进设计文档 4.3、F5、6.1、6.3、6.6、6.7、7.4、第 8 节和 9.3。

- **D-15**：选「可写 ~/.fangcun（推荐）」。M0 只写方寸自己的 `~/.fangcun`，用户的任何配置都不写。体检记录存进 `~/.fangcun/journal`。其余选项：完全不落盘（原来的实现）；M0 不做活动页和项目登记。
- **D-18**：选「保持暂定方案（推荐）」。项目取近 30 天会话记录里的工作目录，归到 git 根目录，侧栏写「近 30 天的项目」，M1 起登记的项目并进来。其余选项：M0 也要登记；只认有 `fangcun.toml` 的项目。
- **D-19**：选「如实显示＋物化时移走（推荐）」。Agent 写正文时发现两处问题，补问了两件：
  - 物化时移走上层同名项，全局目录是所有项目共用的，没覆盖它的项目也会读不到。人选「不自动移，标冲突让人选（推荐）」：标「同名冲突」，给「转成套装」「从全局移除」，都走变更计划。其余选项：全局版下沉到各已管理项目；照原方案直接移走、计划里写明影响。
  - 原选项里的「示例改成 Codex 或 MCP」，Codex 不成立（同名 skill 两份都加载，没有覆盖）。人选「保留 frontend-design，改写状态（推荐）」：示例数据不变，项目页里项目层那一份被全局层覆盖，全局页写「同名冲突 2 处」。其余选项：换成 MCP 示例；示例不动、加脚注。
  - 所以 4.3 最终写的是「工具规则相反时，物化不自动移动上层的同名项」，不是 D-19 原选项 A 里的「物化时移走」。
- **D-20**：选「标未估算，M1 试启动（推荐）」。其余选项：每个服务固定粗估；从会话记录反推。
- **D-21**：选「新状态『全文加载』（推荐）」。其余选项：按「每个项目都用」显示；不显示状态。
- **D-22**：选「写进 fangcun.toml（推荐）」。`[project]` 写 `budget`，不写时 20k，全局页同一个默认值。其余选项：只在设置里调一个数；不设预算。

影响：原型的项目页、全局页有三处要改（见 9.3 末尾），要人在画布里改或让 Agent 在云端会话里改。代码要跟上的见 BACKLOG M0-19 至 M0-21。

---

## 2026-11-14 补完 M0 时的取舍

- **人定**：提交方式选「开分支提 PR（推荐）」；M0-12 选「我去批准 Codex（推荐）」。

- **Agent 定，可逆**：只读扫描的工具（`scan-only`）只参加体检，不进项目页、全局页的工具切换，不统计使用数据。「分发不齐」只比较有全局 skill 目录的工具。
- **Agent 定，待人确认**：Trae 的位置取自引用官方文档的二手来源（rulesync），因为官方页读不出正文。违背「不凭记忆填」的精神较轻，但没有一手核实，适配器文件里写明了。
- **实测代替文档**：Codex 的 MCP 优先级文档没写，用隔离的 `CODEX_HOME` 跑 `codex mcp list --json` 实测：同名项目层赢、按字段合并；项目没标为 trusted 时项目配置整个不读。没碰用户真实的 `~/.codex`。
- **Agent 定，可逆**：真实数据的截图走「内核导出快照 → 浏览器渲染」，快照只在 fixtures 模式下注入，不进发布版。这是无头脚本，按 `AGENTS.md` 不算 computer use。
- **Agent 定，可逆**：小于 50 tokens 的常驻写成「<0.1k」，不写「0.0k」，免得看成零。

---

## 2026-11-14 M0 实现

人给的目标：「实现M0」。下面是实现中 Agent 做的取舍，**都是 Agent 定，待人确认**。前五条涉及设计文档没写到的地方，按 `AGENTS.md`「谁说了算」应先问人；这次目标要求不中途停下，所以先按最保守的方案做了，列进 BACKLOG「要人定」（D-18 至 D-22）。

- **项目从哪来（D-18）**：M0 不写文件，没法登记。项目改为「近 30 天会话记录里出现过的工作目录，往上归到 git 根目录」，主目录本身、临时目录、主目录下的点目录不算；命令行另外加上当前目录。侧栏分组标题因此写「近 30 天的项目」，不写原型的「已登记项目」。理由：零配置，且这些正是 Agent 真正用过的地方。可逆：M1 有登记后，登记的项目加进来即可。
- **D-15 未定时的活动记录（D-15）**：按选项 B 的效果实现，记录只在内存里，`~/.fangcun` 一律不建。活动页只有本次运行的体检；`fangcun log` 每次是新进程，所以看不到记录。`journal/records.jsonl` 存在时会读（一行一条 JSON），写入留到 M1。
- **同名优先级按工具真实规则（D-19）**：生效上下文里「谁覆盖谁」按适配器里核实的规则算，不按方寸「下层覆盖上层」。Claude Code 的 skill 文档原话「Enterprise over personal, and personal over project」，即全局盖过项目，和设计文档 4.3、原型里「frontend-design 被项目同名项覆盖」相反；Codex 的同名 skill 都加载。检查器「谁覆盖谁」下面的小字在规则相反时改写成「这个工具同名时上层优先，与『下层覆盖上层』相反」。这影响 F5、6.3、6.6「被覆盖」状态的写法，要人决定设计怎么改。
- **MCP 常驻不估算（D-20）**：MCP 的常驻是工具定义，要启动服务才读得到，M0 不启动任何进程，所以 MCP 一栏标「未估算」，预算条的 MCP 段为 0，旁边写「MCP N 个未估算」。
- **全局指令的「用到它的项目」（D-21）**：指令文件每次会话全文加载，没有「触发」可统计。全局页给它一个新状态「全文加载」（灰），不显示用到的项目数。原型写的是「6 / 6 每个项目都用」。
- **项目预算默认 20k（D-22）**：清单里怎么写预算没定，先用 20k，与原型一致。
- **只读期间的写入按钮**：体检「收编到资产库」等、全局「转成套装…」「从全局移除…」、项目页「同步」都显示但置灰，旁边一句「M0 只读，在 M1 开放」。命令面板 `⌘K` 按钮也置灰，还没实现。
- **启动先进体检报告**：M0 记不住上次启动，每次启动都按首次处理，首页落在 `/checkup`。
- **工程选型**：内容哈希用 SHA-256 十六进制，目录按相对路径排序后依次喂入路径与内容，界面显示前 7 位；token 估算 ASCII 每 4 字符 1 个、其余每字符 1 个，Skill 常驻只算「名称: 描述」一行；不引入时间库，`Timestamp` 自己换算 UTC。
- **体检规则**：重复按 skill 名分组、按实际目录去重（软链指向同一处只算一份），多数哈希为「相同」；「仓库」发现看项目根目录下的 `skills/<名称>/SKILL.md`；全局税按锁里的来源合组（至少 3 项），近 30 天用到的项目不超过 2 个就报；脱节对比锁文件与目录；密钥只查项目层、未被 `.gitignore` 写明的 MCP 配置，按前缀和变量名判断，只记位置不记值。
- 影响：内核各模块、`adapters/*.toml`、四个页面。设计文档没改。

---

## 2026-11-14 骨架跟着原型预览器调整

- 人的原话：「当前GitHub main分支新增原型预览等能力，帮助agent更好理解原型文件并进行复刻实现。你同步到本地，然后看下你前面搭建的代码架构是否也需要调整，如果要调整下。」
- 同步方式（Agent 定）：本地 main 有一个没推送的提交，远端多三个，用合并，不改写本地历史。冲突两处：`AGENTS.md` 目录表保留预览器那一行、不恢复 `docs/archive/`；`LOG.md` 两边都留，新的在上。
- 结论（Agent 定，可逆）：Rust 一侧不用改。前端一侧改四处：
  - **示例数据通道**。原型有了截图，应用也要能在同样的条件下出图，但浏览器里没有内核。IPC 层加一个 `fixtures` 模式，数据照抄原型的示例数据，类型由命令表约束。只在这个模式下加载，发布版里没有这段代码（已核对构建产物）。
  - **应用截图脚本** `pnpm screens`。视口、配色与 `check.js` 一致，输出到 `apps/desktop/screens/<画板>.png`，与 `prototype/screens/` 同名，不进 git。
  - **Playwright 进开发依赖**。`check.js` 靠 `require('playwright')`，本地只有全局安装时找不到。加进根目录依赖后在仓库里直接能跑。
  - **Biome 排除 `tools/prototype-preview/`**。预览器在云端会话里改，那里不一定跑 Biome，纳入检查会让同步原型的提交在 CI 里失败。
- 没选的做法：把原型截图做成自动的像素比对。两边的字体渲染、滚动条、窗口按钮本来就不一样，自动比对会一直报差异；改为人或 Agent 对着两张图看。
- 影响：`docs/ARCHITECTURE.md`「照着原型实现一个页面」；`AGENTS.md`「开发命令」「怎么读」「同步」；CI 加了一个只检查不截图的原型任务。

---

## 2026-11-14 工程骨架的选型

- 人的原话：「在正式实现前，当前先基于方案和原型，以架构师视角生成项目的环境配置，代码框架、模块，打好基础，不用具体实现。后续将在这个基础上，基于产品设计和原型进行实现。」
- 技术栈（Rust 内核 + Tauri 2 + React）是人在 9.2 定的。下面都是 Agent 定，可逆，理由写在 `docs/ARCHITECTURE.md`：
  - **仓库布局**：一个 Cargo 工作区加一个 pnpm 工作区。`crates/` 放内核和命令行，`apps/desktop/` 放外壳和界面，`adapters/` 放适配器。
  - **内核只有一个门面 `Kernel`**，一个用例一个方法。内核是同步的，不带异步运行时，外壳在阻塞线程里调。
  - **只读用类型守住**：`Access::ReadOnly` 下写入用例直接报错，M0 的外壳和命令行都这样打开内核。写入用例一律先返回变更计划，只有 `apply` 落盘。
  - **类型从 Rust 导出到 TypeScript**，用 ts-rs，产物提交进仓库，CI 检查一致。没选 tauri-specta，它还在候选版本。
  - **适配器是内置的 TOML**，结构体拒绝不认识的字段，格式和数据必须一起改。内容留空，等 M0-02 对照当期文档核实，不凭记忆填。
  - **`~/.fangcun` 的子目录名**：`library/`、`git/`、`index.sqlite`、`snapshots/`、`adapters/`。文档只定了 `bundles/` 和 `journal`。
  - **命令行的退出码**：1 运行失败，2 参数错误，3 尚未实现。
  - **前端**：Vite、React 19、TypeScript、React Router（哈希路由）、TanStack Query 管内核数据、zustand 管窗口状态、CSS Modules 加「墨格」token，不用 Tailwind。Biome 做格式和 lint，Vitest 做测试。
  - **token 不手抄**：`tokens.css` 由脚本从原型生成，测试逐项比对。深色用系统的配色偏好切换，不用原型的 `.dark` 类。
  - **窗口**：标题栏用 Overlay，窗口按钮由系统画在 40px 的工具栏里。默认 1280×800，最小 720×640。
  - **CSP 只允许本地资源**，界面发不出外部请求。原型里的 Google Fonts 没有搬进来，靠系统字体。
  - **占位**：包标识 `app.fangcun.desktop`、显示名 `Fangcun`、应用图标。都要人定，见 BACKLOG D-16、D-17。
  - **没有加许可证字段**，等 D-09。
- 没定的选型（SQLite、git、文件监听、钥匙串、token 估算口径、内容哈希、时间库）列在 `docs/ARCHITECTURE.md` 末尾，到用的那一步再定。
- 发现的设计缺口，要人定或要先补进设计文档：M0 能不能写 `~/.fangcun`（D-15）；`fangcun.lock` 的格式、套装文件的内容、按项目停用的写法（BACKLOG M1-pre）。

---

## 2026-11-14 原型同步要过检查，并提交截图

- 人问能不能改成每次导出带完整样式的 HTML、不要解析器。Agent 说明导出件只能代替预览器，代替不了源文件（打包编码、看不出差异、要手工导出、带编辑器运行时），给了三个选项：继续用预览器（推荐）、改用导出件、两个都留。
- 人的原话：「主要我担心后续网页版原型改了东西，预览器在本地渲染不出来，本地agent实现时还是不好理解原型，如果可以解决这个问题也ok」。
- 结论（Agent 定，按人的顾虑补，可逆）：继续用预览器，不引入导出件。同步时必须跑 `check.js`，不通过先补预览器再提交；截图提交到 `prototype/screens/`，本地 Agent 不跑预览器也能看布局。
- 代价：每次同步截图约 1.5MB 进 git 历史。

---

## 2026-11-14 原型本地预览器自己写

- 人的原话：「当前导出的这个样原型本地看好像没有样式」。
- Agent 定，可逆：在仓库里自己写一个小渲染器 `tools/prototype-preview/`，不把画布编辑器的运行时搬进仓库。理由：编辑器代码不是本项目的，许可不明，仓库要开源；画板只用到少量模板语法，自己实现约 250 行。
- 没选的做法：每次让人另存网页（回到旧导出件，手工步骤多）；下载编辑器运行时放在本地不入库（许可不明，还依赖画布宿主）。
- 代价：画布以后用了预览器没实现的语法时，预览会显示不对，要跟着补。已写进 `AGENTS.md`。

---

## 2026-11-14 原型跟着产品设计走

- 人的原话：「逻辑上应该是原型跟着产品设计走，以后迭代时应该都是先确认产品设计，然后原型符合要求后，再进行实现。」
- 结论：顺序是设计 → 原型 → 实现。设计文档是界面的唯一来源；原型与文档不一致时改原型。
- 作废：同日早些时候的「第 6 节以原型为准，原型更新后文档跟着原型改」。
- Agent 定，可逆：原型里有、文档里没有的东西算设计提议，先问人要不要写进文档，写进去之前不实现。同步原型后的第 4 步由「把文档跟上」改为「对照文档列出不符合项，改原型」。
- 影响：`AGENTS.md`「谁说了算」「同步」；设计文档版本行和第 6 节开头；`docs/STATUS.md`。

---

## 2026-11-14 补改原型时 Agent 自定的六件，人暂定照办

- Agent 列出 2026-11-14「按 9.3 补改原型」里的六件：回滚冲突的提示样式、快照过期的显示、密钥记录的状态与操作区、受影响项目默认不勾、只勾一个项目时的两个单选项、活动页新增的两条示例记录。并指出两处可能别扭：密钥记录用「已应用」不完全符合它的定义；10-09 那条早于 11-11 的首次体检。
- 人的原话：「暂时按照你的方案」。
- 结论：六件都按现状，属暂定。上面两处别扭的地方没有改，以后人提出再改。
- 影响：画布说明便签已删；BACKLOG D-11 关闭。

---

## 2026-11-14 原型源文件进仓库，以新画布为准

- 人的原话：「用Artifact 工具把原型的文件读出来 …CJ7tjMr5uEiXFFCcVcBEpp…，存到仓库。CLAUDE.md也一并更新怎么读，以后我会在网页版修改原型并同步原型文件，在本地实现时参考这些原型文件。」
- 人给的是旧画布 CJ7 的链接，它还没有 9.3 的改动。Agent 问以哪张为准，三个选项：新画布 WAK5（推荐）、旧画布 CJ7、两张都存。人选「新画布 WAK5（推荐）」。
- Agent 定，可逆：
  - 放在根目录 `prototype/`，下面保留画布里的 `project/` 路径，同步时 `out_dir` 指向 `prototype` 即可整体覆盖。
  - 只存 `project/` 下的文件。编辑器自身的 `index.html`、`SKILL.md`、`artifact-type/` 不存。
  - `prototype/` 只同步不手改；同步版本号记在 `prototype/README.md`。
  - 不再要求人另存网页；`docs/archive/` 不再新增。
- 影响：`AGENTS.md` 目录表、「谁说了算」、「原型怎么读」；`docs/STATUS.md`。

---

## 2026-11-14 按 9.3 补改原型

- 人的原话：「基于先前的原型和最新的产品设计文档9.3部分，对原型进行更新」。
- 做法：新建 Design 画布 https://claude.ai/artifact/WAK5PGWGuUmNNAYS8hFcXq ，七张画板从旧画布 CJ7tjMr5uEiXFFCcVcBEpp 原样搬来再改。旧画布不动。会话从 Design 模板发起，所以新建而不是覆盖旧的。
- Agent 定，待人确认（BACKLOG D-11）：
  - **回滚冲突**：被后来变更动过的文件行标橙，说明改为「快照 #126 之后也改过这个文件」；计划上方橙色提示，带「查看那条记录」；「回滚」按钮置灰。示例：回滚 evals_studio 的「登记项目」(#124)，fangcun.lock 被 #126 的升级改过。先回滚 #126 后冲突消失。
  - **快照过期**：按钮仍显示但置灰，下面一句原因，写明保留规则和「记录仍在」。快照字段写「#1 · 已过期」。
  - **密钥记录**：状态用「已应用」（绿），快照字段写「无，钥匙串条目不留快照」，操作区一句「密钥记录不能回滚，钥匙串条目保持现状。要撤销，用『替换』或『删除』再记一条。」
  - **受影响项目的勾选**：本项目固定勾选并置灰；其他项目默认不勾。勾选后按钮写成「审阅后加入同步计划 · N 个项目」，同步计划里每个项目多一行。
  - **只有一个项目时**：用两个单选项「建套装『…』」和「不建套装，直接写进 X 的清单」，默认建套装。选后者时隐藏套装名称，标题改为「把 N 项写进 X 的清单」，提示条不带「去套装页」，侧栏套装数不变。
  - **示例数据加了两条**，其余沿用原型那一套：evals_studio 11-13 10:38「github-token 迁入钥匙串」（密钥），client-acme 10-09「登记项目，生成清单与锁」(#1，过期，命令行触发)。活动页因此多一个「10-09 周四」分组。注意它早于 11-11 的「首次体检」：命令行可以先于桌面应用使用。
  - 校验失败那条的触发方改为命令行，说明里写「提交前钩子在本机运行校验」。「更新锁并同步，修复 CI」标题保留，与 6.7 线框图一致。
- 影响：设计文档 6.7 补了操作区两行和回滚预览一条；9.3 末尾改为「已补上」；`AGENTS.md` 的原型链接换成新画布。

---

## 2026-11-14 十四件待定事项逐条确认

人说「还有那些需要我确认，一件件来」。Agent 一件一件问，每件三个选项并标出推荐项。下面记人选的选项，括号里是没选的。

设计文档 9.2 的六件：

1. **技术栈**：选「Rust + Tauri 2（推荐）」。（SwiftUI + Rust 内核；全 TypeScript）
2. **首批工具**：选「Claude Code + Codex（推荐）」。（再加 Windsurf；只做 Claude Code）
3. **默认物化方式**：选「默认链接，按情况建议入库（推荐）」。（一律默认链接；一律默认入库）
4. **是否开源**：选「全部开源」。这一件没有选推荐项，Agent 推荐的是「内核与命令行开源」。（先不开源）
5. **清单格式**：选「自有 fangcun.toml，可导入导出（推荐）」。（自有格式不做互通；直接用 skills-lock.json 并扩展）
6. **产品名**：选「就叫方寸 Fangcun（推荐）」。（中文名定、英文名再想；先当代号用）

设计文档 9.3 的八件：

1. **更新中心放在哪**：选「不单独做页面（推荐）」。（做成资产库的一个筛选；独立页面）
2. **回滚较早的记录**：选「标出来，要求先回滚后面的（推荐）」。（连同后面的一起回滚；跳过冲突的文件）
3. **CI 记录**：选「只记本机运行的校验（推荐）」，类型名从「CI」改成「校验」。（从 GitHub 拉取 CI 结果；首版不要这类记录）
4. **快照保留**：选「30 天，每项目至少 20 个（推荐）」。（永久保留手动清理；只按数量每项目 50 个）
5. **密钥记录**：选「记录，只记名称（推荐）」。（不单独记录；记录但不显示名称）
6. **全局清单**：选「首版不做（推荐）」。（M1 就加一份全局清单；不加清单只做导出导入）
7. **使用数据**：选「提前到 M0（推荐）」。（提前到 M1；留在 V1.x）
8. **只有一个项目用到时**：选「变更计划里多给一个选项（推荐）」。（加第三个按钮；不做，一律转成套装）

Agent 定，可逆：

- 「校验」记录的触发方记为命令行，触发方从六种减为五种。
- 使用数据的读取放进扫描器，会话记录的位置与格式由适配器声明。

影响：

- 设计文档升到 v0.6。9.2、9.3 改成结论表；4.5、F6、6.3、6.6、6.7、7.2、7.3、路线图随之修改。
- 有七处文档走在原型前面，清单在 9.3 末尾。对照原型时不要改回去，已写进 `AGENTS.md`「谁说了算」。
- 留下两件要人做的事：选开源许可证（BACKLOG D-09），改原型（D-10）。

---

## 2026-11-14 全局页按原型重写

- 人给了最新的完整导出。原话：「这个是最新原型导出结果」。按「文档跟随原型」的规则处理。
- 被原型取代的 Agent 设计（都出自之前的 6.6）：
  - 基线、清单、历史三个页签，以及全局清单 `~/.fangcun/global.toml` 和锁。原型的全局页没有页签，也没有清单。
  - 按指令、Skills、MCP 分组的列表和「其他加载项」。原型是一个不分组的列表，按常驻从高到低排。
  - 多选后的瘦身面板和三选一。原型是列表底部的批量操作条，加一个变更计划弹窗。
  - 「降级到项目」。原型只有「转成套装…」和「从全局移除…」。
  - 全局税、不一致、明文密钥、已漂移这几种状态。原型的状态按使用情况给：建议转套装、从未使用、被覆盖、来源未知、常用。
  - 页头的命令面板入口和「同步 · N」，以及「添加到全局」。原型都没有。
- 「全局页是否并入资产库」不再是待定项：原型画出了独立的全局页。人没有就此另外表态。
- 9.3 的变化：去掉「是否并入资产库」；「全局清单」改写为「全局层要不要自己的清单」；新增「只有一个项目用到时怎么办」。仍是八件。
- 影响：6.6 整节重写；6.8、6.9 第 4 条、9.3 修改；文档升到 v0.5。2026-11-14「全局页、活动页对照 11-13 原型后的取舍」那一条里的做法全部作废。

---

## 2026-11-14 多 Agent 协作约定照 Xuanji

- 人定。原话：「「多 Agent 协作约定」也参考 Xuanji项目」。
- 做法：把 Xuanji `AGENTS.md` 的「多 Agent 协作约定」一节原样搬进本仓库的 `AGENTS.md`，含 Claude Code 的模型与强度表，以及桌面操作必须走本机 Codex CLI 的规定。
- 这一条取代下面「建立上下文管理文件」里「没有照搬多 Agent 协作约定」的说法。「开发命令」仍然没有，要等有代码。
- 影响：`AGENTS.md`。派子代理和操作桌面时照这一节办。

---

## 2026-11-14 建立上下文管理文件

- 人定。原话：「然后生成当前项目必要的管理上下文的文件，例如AGENTS.md，CLAUDE.md(软路由到AGENTS.md)，项目进展核心决策等（你可以参考 /Users/luyao/Project/Xuanji 项目）。」
- Agent 定，可逆：
  - 照 Xuanji 的做法建五个文件：`AGENTS.md`、`docs/STATUS.md`、`docs/BACKLOG.md`、`docs/DECISIONS.md`、`docs/LOG.md`。
  - `CLAUDE.md` 做成指向 `AGENTS.md` 的软链，与 Xuanji 相同。
  - 没有照搬 Xuanji 的「多 Agent 协作约定」和「开发命令」。前者是那个项目的约定，后者要等有代码。
- 影响：以后每次收工要更新四个文件，见 `AGENTS.md`「收工前必须做的事」。

---

## 2026-11-14 文档跟随原型；活动页按原型重写

- 人定。原话：「当前最新原型在这里，请你基于设计系统、原型设计更新产品文档。」给的是活动页画板「活动 · 时间线与回滚」的导出。
- 据此定下的规则：第 6 节以原型和设计系统为准，原型更新后文档跟着改。已写进 `AGENTS.md`「谁说了算」。
- 被原型取代的 Agent 设计（都出自 2026-11-13 那一版 6.7）：
  - 「待处理」「时间线」两个页签。原型是一个列表，待处理置顶为一组。
  - 在活动页的检查器里处理漂移和升级。原型只给跳转，处理在项目页。
  - 快照全机统一编号、跨项目操作只留一个快照。原型是按项目各自编号，每个项目各留一个。
  - 检查器里的「备份的内容」「之后的变更」「相关事件」三个分区，「只看写入」开关，手动删除快照，导出 JSON Lines。原型都没有。
- 原型没有覆盖的规则转为待定，记在设计文档 9.3 第 1 至 5 件。
- 影响：6.7 整节重写；6.1、6.2、6.6、6.8、6.9、7.2 和第 5 节的命令行清单随之修改；文档升到 v0.4。

---

## 2026-11-14 原型导出件用完归档

- 人定。原话：「我临时把网页版的原型拷贝到本地了，你参考后可以归档，下次可能就更新了」。
- Agent 定，可逆：归档到 `docs/archive/`，文件名末尾加导出日期。
- 影响：`AGENTS.md`「原型怎么读」。

---

## 2026-11-14 全局页、活动页对照 11-13 原型后的取舍

- Agent 定，待人确认。这些写进了 6.6，还没有对照过全局页画板：
  - 瘦身面板用三选一的单选加「还原」「预览变更计划」，沿用漂移处理和套装页的控件。
  - 体检报告的「创建套装」、项目页的「改为套装」与全局页的「转成套装」是同一个操作。
  - 全局层有自己的清单 `~/.fangcun/global.toml` 和锁 `~/.fangcun/global.lock`。记在 9.3 第 6 件。
  - 状态颜色只用「墨格」的六种语义。全局税和漂移用橙，可更新和不一致用蓝，来源未知用紫，明文密钥用红。
- 影响：设计文档 6.6。

---

## 2026-11-13 补全全局页与活动页的设计

- 人提出。原话：「参考当前产品设计 @docs/product-design.md 和设计系统与原型(https://claude.ai/artifact/CJ7tjMr5uEiXFFCcVcBEpp#page-dcb81aee8d83)，帮我把全局页和活动页的设计也给完成(只修改产品设计)。」
- 当时原型链接读不了，Agent 按文档第 6 节已有的规范写了 6.6 和 6.7，并把原来的 6.6 至 6.8 顺延为 6.8 至 6.10。
- 影响：设计文档 v0.3。其中 6.7 在 2026-11-14 被原型取代，见上。

---

## 设计阶段更早的决定

设计方案初稿里的推荐项不在这里重复，见 `product-design.md` 9.2「需要你拍板的六件事」。那六件人还没有逐条确认，正文按推荐项写成。

- 2026-11-14，人定：「docs/archive 这里面是历史的原型文件，现在应该已经不看了，删除吧」。已删除，git 历史可取回。取代上文「归档到 `docs/archive/`」的做法。
