# 工作流

方寸怎么一轮一轮往前走：谁在哪做什么、怎么交接、靠什么把关。这份文档自己也在迭代，见末尾「复盘」。

2026-11-14 建立。目标是交接不靠人传话、能自动查的不靠人眼。

## 角色与地点

| 谁 | 在哪 | 做什么 |
| --- | --- | --- |
| 人 | 任何地方 | 提需求、拍板、验收 |
| 本地 Agent | 本机 Claude Code | 改设计文档、实现、合并 PR、截图自查；在终端会话里还能改画布、同步原型 |
| 云端 Agent | claude.ai 云端会话 | 备用：本地用不了 Artifact 工具时改画布、同步原型 |
| 子代理 | 本地会话派出 | 按任务书做一块，见下面「任务书」 |
| Antigravity（`agy`） | 本机 | 操控桌面、起草产品文案，规则见 `AGENTS.md`「Computer use」。能用脚本截图的，不用它操控桌面 |

画布是 claude.ai 上的原型画布，地址在 `prototype/README.md`。

## 一轮迭代

```
 ① 设计 ───→ ② 原型 ───→ ③ 同步 ───→ ④ 实现 ───→ ⑤ 验收
 本地         画布          本地 → PR    本地 → PR    本机
   ↑                                                  │
   └──────── 设计问题回 ①，实现问题回 ④ ←─────────────┘
```

| 步 | 人说 | Agent 做 | 交给下一步的东西 | 把关 |
| --- | --- | --- | --- | --- |
| ① 设计 | 「改设计：…」 | 改 `product-design.md`。文档没写到的一件件问，每件至少三个选项、标推荐项。人确认后，原话记进 DECISIONS，要改原型的地方逐条写进 BACKLOG「原型待改」 | 合并后的 PR，带「原型待改」清单 | 人确认 |
| ② 原型 | 「按原型待改改原型并同步」；或人自己在画布里改完，说「同步原型」 | 按清单改画布 | 画布的新版本 | — |
| ③ 同步 | （接着 ②） | 按下面「同步原型」做，最后开 PR | PR「原型同步 <版本>」 | `check.js`、CI |
| ④ 实现 | 「合并 #N」「实现 M0-22」 | 先 `pnpm workflow --fetch`。实现，`pnpm check`，`pnpm screens --compare` 对比，跟上的画板 `pnpm workflow accept` | PR，CI 过后合并 | 见「质量关」 |
| ⑤ 验收 | 「看一眼」 | 先自查：`pnpm screens --snapshot`、`pnpm window-shot`。再请人 `pnpm dev` 看 | 人的反馈，进 BACKLOG | 人 |

谁说了算的顺序（设计 → 原型 → 实现）见 `AGENTS.md`「谁说了算」。

## 口令

人说这些话时，Agent 不用再问要做什么。

| 口令 | 在哪说 | Agent 做 |
| --- | --- | --- |
| 看状态 | 本地 | `pnpm workflow --fetch`，按它的输出汇报，给出建议的下一步 |
| 改设计：… | 本地 | 第 ① 步 |
| 按原型待改改原型并同步 | 终端会话 | 第 ②、③ 步，做完开 PR |
| 同步原型 | 终端会话 | 第 ③ 步，做完开 PR |
| 合并 #N | 本地 | 看 PR 的改动和 CI，都过了就合并，再拉 main |
| 实现 <编号> | 本地 | 第 ④ 步 |
| 收工 | 两边 | `AGENTS.md`「收工前必须做的事」 |
| 复盘工作流 | 本地 | 本文「复盘」 |
| 审计 harness | 本地 | `pnpm harness audit`，按结论给建议（self-harness） |
| 发版 vX.Y.Z | 本地 | 本文「发版」 |

## 交接规则

1. **交接物只有两种：PR 和 BACKLOG 条目。** 只写在对话里的东西，下一位看不到，等于没交接。
2. **同步原型的会话收尾必须开 PR**（本地、云端都一样）。 开不了时，把 PR 标题和描述写在最后一条消息里，由人点「Create PR」，STATUS 里写明分支名。
3. **要人定、要人看的事一律进 BACKLOG「待人处理」。** 每条一句话；要选的给选项和推荐项。人可以一次批完。
4. **开工先看状态。** `pnpm workflow --fetch` 列出待人处理、没合并的云端分支、原型待改、落后的示例数据、没复盘的摩擦。
5. **问人之前、写代码之前，先查定没定过。** `pnpm workflow find <关键词…>` 查设计文档第 7 节与 9.2、9.3、DECISIONS、BACKLOG。已经定过的不再问；要做的取舍和第 7 节的技术选型不一致时，不算「Agent 定」，先问人（W-12）。
6. **前后依赖的几个 PR，每个都以 main 为基。** 后一个分支把前一个分支合进来再开 PR，PR 描述第一行写「先合 #N」。按顺序合，`--delete-branch` 不会关掉后面的 PR；前一个合了，后一个的差异自动只剩自己的改动。不要把 PR 的 base 设成另一个功能分支，也不要变基（W-15）。`pnpm workflow --fetch` 会标出 base 不是 main 的 PR。
7. **PR 的 CI 要带上 main 后来的修复时，用 `gh pr update-branch <N>`。** GitHub 上「Re-run」用的是当初的合并提交，main 上修好的东西带不进去（W-22）。
8. **先实测，再问人。** 能不能用某个功能、某个环境变量管什么，先读官方文档里那一行，再开一次性会话试到底，拿结果问人取舍；不要边猜边问（W-23）。
9. **任务说「自主优化」「允许调整结构」时，先拿一页出大方向给人看**，人点头再铺开。先做最稳妥的修补，往往要整轮返工（W-23）。

同步原型的 PR 描述照这个写：

```
画布版本：<旧> → <新>
改了哪些画板：…
对照第 6 节：没有不一致 / 不一致 N 处（列出，已进 BACKLOG）
文档没写到的：N 件（已进「待人处理」）
原型待改：完成 D-xx、D-yy
示例数据会落后的画板：Main、Global（CI 会提醒）
```

## 同步原型

要用 Artifact 工具。在终端里开 `claude`（或 Claude 桌面应用）做；VS Code 插件和 `-p` 里没有这个工具。工具要能拉 feature flag 才认得 Design 画布：全局设置里不能有 `CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC`、`DISABLE_TELEMETRY`（DECISIONS 2026-11-20）。本地不行时退回 claude.ai 云端会话，步骤相同。

改画布：先 `read` 画布，返回里带 Design 类型的改法说明，照它做。把改过的 `project/<名称>.dc.html` 放进一个草稿目录，用 `publish`（`url` 填画布，`root` 填那个目录）只发改过的文件；增删画板、改便签时连 `canvas.json` 一起发。改完接着做下面的同步。

发布前，**在发布的这个会话里**读两遍，少一遍都会被拒为「没看过最新版」（W-19）：

1. 不带 `path` 的 `read` 一次（只读 `canvas.json` 或别的单个文件不算）。
2. 用 `paths` 读每个要覆盖的画板文件，`out_dir` 填草稿目录以外的地方，免得盖掉改动。

本地副本和线上一样也要读。还被拒，说明别人在中间改过：把线上版本合进草稿再发。子代理不发布画布：auto mode 会把子代理的发布当成外发拦下。子代理把改好的文件留在草稿目录，由主会话按上面两步读过再发。

渲染草稿目录里的画板、不碰 `prototype/`：`node tools/prototype-preview/check.js --src <草稿目录> --only <画板> --out <截图目录>`。草稿目录里没有的文件（子画板、设计系统）仍读 `prototype/project/`。

1. 用 Artifact 工具 `list`（`scope: "files"`）列出画布文件。只要 `project/` 下的文件；`index.html`、`SKILL.md`、`artifact-type/` 是编辑器本身，不要。
2. 用 `read`，`paths` 填全部 `project/…` 路径，`out_dir` 填仓库的 `prototype`，一次读完。画布上已删除的画板，把本地对应文件也删掉。不要用网页抓取去读。
3. 改写 `prototype/README.md` 的同步记录，版本号取 `read` 结果里的 version。新增或删掉画板时，改它的画板表。
4. 在仓库根目录运行 `node tools/prototype-preview/check.js`。它用预览器渲染每张画板，重新生成 `prototype/screens/`。只改了几张画板时加 `--only Main,Global`，别的截图不动；本机字体和云端不同，全部重渲会让没改的截图也变（W-17）。没有全部通过（有报错、残留 `{{`、不认识的标签），就先补 `tools/prototype-preview/dc-preview.js`，直到通过，再往下走。不要提交没通过的同步。
5. `git diff --stat prototype/` 看哪些画板变了，逐条对照设计文档。不符合文档的，列给人，改原型；文档里没有的，进「待人处理」，问人要不要写进文档。不要为了迁就原型去改文档。做完的「原型待改」条目标完成。
6. 按 `AGENTS.md`「收工前必须做的事」更新文档，提交，推送，按上面的模板开 PR。

同步改了「墨格」的 token 时，`apps/desktop/src/styles/tokens.css` 要跟着改。它由测试逐项比对原型，没跟上时 `pnpm test` 和 CI 会报出来。

别的会话只需 `git pull` 拿到最新的 `prototype/`，包括截图。

### 改画板时的写法

画布运行时和本地预览器的限制，写画板时绕开（W-21）：

- **悬停联动**：`onMouseEnter` 里 `setState` 前先判断值变没变。预览器每次 `setState` 整块重建 DOM，不判断会在鼠标下反复触发。
- **悬停型弹层**：重建后浏览器对指针下的新元素补发 `mouseenter`，弹层关了又自己打开。Esc 或点关闭时记一个「静音」状态，指针离开再清。
- **弹层定位**：画板里只能 `absolute`，检查器和左栏是滚动容器，气泡会被裁，只能量好位置写死偏移。真实应用用不受 `overflow` 限制的弹层。
- **键盘**：画板不能挂全局 `keydown`，`autofocus` 对动态插入的弹层无效。⌘K、Esc、↑↓ 只挂在画板根元素上，焦点在 body 时收不到。键盘交互写成文字说明，在应用里验证。
- **同一个控件在不同画板上用同样的文字和读屏名**。截图场景按看得见的文字点，两张画板写法不同，场景就要分开写。

## 任务书

派给子代理或 `agy` 的活，任务书写明下面几条，写不全不派（W-20）。

| 写什么 | 默认 |
| --- | --- |
| 能改哪些文件 | 只改任务涉及的代码。不改 `docs/` 的 STATUS、DECISIONS、WORKFLOW、BACKLOG 和 `.harness/`（主会话收工时统一写）；不改设计文档和 `prototype/`。要改设计文档的，记成一条 D-xx 交回主会话 |
| `agy` 的写入 | 走查时只写证据目录；起草文案、审查代码时不写任何文件，结果写在回复里。一律不许改仓库文件：外部 Agent 会把 Agent 写的任务书当成「人说」记进文档 |
| 结果放哪 | 写在最后一条消息里。子代理常被拦着写报告文件，别指望 `report.md` |
| 画布 | 子代理不发布，改好留在草稿目录（见「同步原型」） |
| 中断了怎么办 | 撞上用量上限或被拦下时，主会话用 SendMessage 让同一个子代理接着做，不重新派 |

跑 `agy`：用 `-p` 非交互模式，命令后面接 `< /dev/null`，设 `--print-timeout`；桌面操作经 Antigravity 应用的桌面控制组件，权限授给那个应用。能不能走通见 BACKLOG R-06。Codex 那条路 2026-11-22 三次没走通，2026-12-23 起不再用。

## 调研

- 要 JS 渲染的页面（Apple HIG 等），网页抓取只拿到标题，改用无头 Playwright 取正文和截图。
- 被 Cloudflare 人机验证挡住的站（openai.com），去不设验证的地方找同样的东西：GitHub 仓库、VS Code 扩展页、文档站。
- 设计参考站（Nicelydone、Refero、Mobbin 等）的公开页要登录，MCP 没接，见 BACKLOG W-25。

## 发版

v0.1 起用 GitHub Releases 与自建 Homebrew tap 分发（9.3）。人说「发版 vX.Y.Z」时：

1. 版本号三处一致：`apps/desktop/src-tauri/tauri.conf.json`、根 `Cargo.toml` 的工作区版本、`apps/desktop/package.json`。改了就走 PR 合进 main。
2. 在 main 上推标签 `vX.Y.Z`。`.github/workflows/release.yml` 核对版本、跑 `pnpm check`、构建 universal 的 dmg 与命令行压缩包，建**草稿** Release。
3. 人在 GitHub 上看草稿，补「这一版」的说明，点「Publish release」。
4. `.github/workflows/tap.yml` 随之把 formula 与 cask 写进 `luzhengli/homebrew-fangcun`。要 Secret `TAP_TOKEN`（只对 tap 仓库有写权限），缺了会报错。
5. 装一遍核对：`brew install --cask luzhengli/fangcun/fangcun`、`brew install luzhengli/fangcun/fangcun`。

改了发布相关的文件（流水线、`packaging/`、`tauri.conf.json`、`Info.plist`）时，PR 上会完整构建一遍，产物在那次运行的附件里，发版前先看它过没过。有 Apple Developer 账号后加签名公证的 Secrets，见 `release.yml` 开头。

## 质量关

| 关 | 守什么 | 什么时候跑 | 谁看结果 |
| --- | --- | --- | --- |
| 定没定过 | 不重复问已定的事；实现不违背第 7 节的选型 | 问人之前、写代码之前跑 `pnpm workflow find` | Agent |
| `pnpm check` | 格式、lint、类型、全部测试、前端构建 | 提交前；CI | CI 不过不合并 |
| 类型绑定一致 | 改了内核类型跑了 `pnpm bindings` | CI | 同上 |
| token 测试 | `tokens.css` 与原型的「墨格」逐项一致 | `pnpm test`；CI | 同上 |
| `check.js` | 原型能渲染，预览器认得所有写法 | 同步时；CI | 同上 |
| 示例数据跟上原型 | 原型变了，示例数据有没有跟上 | `pnpm workflow`；CI 留警告 | Agent 跟上后 `pnpm workflow accept` |
| `pnpm screens --compare` | 界面和原型长得一样 | 实现或改了页面后 | Agent 看拼图，差异写进 PR |
| `pnpm screens --snapshot` | 真实数据下没有报错、错位 | 改了内核或页面后 | Agent |
| `pnpm window-shot` | 窗口外壳：红黄绿按钮、工具栏对齐 | 改了 `tauri.conf.json` 或工具栏后 | Agent，拿不准再请人 |
| 人验收 | 用起来对不对 | 每轮末 | 人 |

## 工具

- **`pnpm workflow`**（`tools/workflow/status.mjs`）：通用部分交给 self-harness 的 `status`、`find`（配置在 `.harness/config.json`），本项目只加原型版本和示例数据。一条命令看卡在哪，还会报出占着 1420 端口的进程和它跑了多久（忘了关的旧 `pnpm dev`，可能连着真实的 `~/.fangcun`）。`--fetch` 先拉远端，再列开着的 PR，标出 base 不是 main 的；`accept <画板…>` 记下示例数据已对齐的画板版本，记在 `apps/desktop/src/ipc/fixtures/prototype-sync.json`（按画板文件的哈希比，画板文件一变就算落后，哪怕只改了样式，看过没影响也 accept），第一次给某张画板配示例数据时加 `--fixture <文件名>`；`--ci` 给 CI 用；`find <关键词…>` 查一件事定没定过（W-12），先按文件报处数，超过 40 处时没列出的也报出章节和行号，`--all` 全列，不要用 `tail` 截。
- **`pnpm harness <命令>`**（`self-harness/scripts/harness.mjs`）：`audit` 体检常驻长度、文档、规则档位、判官缺口、断链；`metrics` 出度量，`--record` 记一笔到 `.harness/metrics.jsonl`；`check` 校验清单和边界词，在 `pnpm lint` 里。
- **`check.js`**（`tools/prototype-preview/`）：`--only <画板,…>` 只渲染几张，`--src <目录>` 渲染草稿，`--out <目录>` 截图写到别处。
- **截图场景**（`apps/desktop/scripts/scenes.mjs`）：`{ click: "文字", within: "选择器" }` 只在某个区域里找；匹配到不止一个又没写 `nth` 时打印提醒。
- **`pnpm screens --compare [画板…]`**：在本机重渲原型、截应用，逐张写出「原型 · 应用 · 差异标红」三栏拼图到 `apps/desktop/screens/compare-<画板>.png`，打印差异像素占比。占比是相对信号：侧栏宽度差约 10px（滚动条预留）会让整片内容错开，所以只看变化、看拼图，不设阈值。
- **`pnpm window-shot`**：找到方寸的窗口，提到前台，用 `screencapture` 按窗口截图，写出整窗图、左上角放大 4 倍图，并报出关闭按钮中心离工具栏按钮中心（19.25pt）差多少 pt。`--launch` 自己起 `pnpm dev`。第一次要给运行它的终端（或 VS Code）「屏幕录制」权限。

## 复盘

工作流本身也按「发现问题 → 改进 → 记录」迭代。

方法在 `self-harness/references/evolve.md`，这里只写本项目的约定。

- **记摩擦**：谁遇到流程上的卡点（等人传话、重复劳动、返工、缺工具、规则互相打架），就在下面「摩擦记录」加一条 `- [ ] 日期 现象：谁卡住了，耽误了什么`。是 self-harness 方法本身的问题，结尾标〔方法〕，复盘时抄一份到 `self-harness/FRICTION.md`。这是收工清单的一步。
- **什么时候复盘**：摩擦攒到 5 条（`pnpm workflow` 会提醒），或一个里程碑结束，或人说「复盘工作流」。
- **怎么复盘**：先 `pnpm harness metrics --record`。把摩擦归类，每类出一个改进项进 BACKLOG「工作流」（W-xx），先问能不能升档（脚本、lint、hook 优先于文字），能做的当场做。做完在「改进记录」加一行，对应的摩擦勾掉并注明 W 编号；`.harness/rules.json` 补违反记录、改档位。最后 `pnpm harness audit`。
- **看什么**：一轮里人要介入几次、交接等了多久、同一件事返工几轮。
- **原则**：能写成脚本或 CI 的，不写成要人记住的规则。规则变了，先改这份文档，再改 `AGENTS.md` 里的指针。

### 改进记录

| 日期 | 编号 | 改了什么 | 解决哪条摩擦 |
| --- | --- | --- | --- |
| 2026-11-14 | W-01 | 建立本文档、口令表、复盘机制 | 流程只存在于人的脑子里 |
| 2026-11-14 | W-02 | 云端同步收尾必须开 PR，带描述模板 | 云端推了分支没开 PR |
| 2026-11-14 | W-03 | BACKLOG 加「原型待改」「待人处理」两节 | 设计改完要人去云端复述；待人看的事散在各处 |
| 2026-11-14 | W-04 | STATUS 限长，「接手须知」挪进 ARCHITECTURE；LOG 每会话一条 | 文档开销大、重复 |
| 2026-11-14 | W-05 | `pnpm screens --compare` | 截图对比靠人眼 |
| 2026-11-14 | W-06 | `pnpm window-shot` | 窗口外壳只能靠操控桌面或人截图 |
| 2026-11-14 | W-07 | `pnpm workflow` 与 CI 的示例数据警告 | 示例数据总比原型落后一拍、只靠 STATUS 记着 |
| 2026-11-19 | W-12 | `pnpm workflow find`；交接规则第 5 条、质量关「定没定过」 | 重复问已定的事；实现违背 7.2 的选型 |
| 2026-11-19 | W-15 | 交接规则第 6 条：依赖的 PR 都以 main 为基 | 叠 PR 时下层合并删了分支，上层被关 |
| 2026-11-22 | W-16 | `pnpm workflow`：`find` 按文件报处数、没列出的报章节；`accept --fixture` 登记新画板；列开着的 PR、标出 base 不是 main；报占着 1420 的进程 | `find` 结果被截断漏看；accept 不认新画板；叠 PR；旧 `pnpm dev` 占端口 |
| 2026-11-22 | W-17 | `check.js --only`、`--src` | 全部重渲让没改的截图也变；草稿画板没法渲染 |
| 2026-11-22 | W-18 | 截图场景 `within`，重名时提醒 | 按文字点到了侧栏里同名的标签 |
| 2026-11-22 | W-19 | 「同步原型」写明发布前的两遍读法，子代理不发布画布 | 画布发布四次被拒「没看过最新版」，一次被 auto mode 拦下 |
| 2026-11-22 | W-20 | 「任务书」一节；`AGENTS.md` 的 Codex 命令接 `< /dev/null` | Codex 越界改文档、卡在 stdin；子代理写不了报告、中断后要传话 |
| 2026-11-22 | W-21 | 「改画板时的写法」 | 悬停死循环、弹层自己打开、气泡被裁、键盘没法在原型里验 |
| 2026-11-22 | W-22 | 交接规则第 7 条：`gh pr update-branch` | 重跑 CI 带不上 main 的修复 |
| 2026-11-22 | W-23 | 交接规则第 8、9 条：先实测再问人；自主优化先出大方向；「调研」一节 | 原型搬本地用了三个会话；整体重做的任务先做了修补 |
| 2026-11-22 | W-27 | 停写 LOG；STATUS 只留判断，事实由 `pnpm workflow` 算 | 手写的状态过期（STATUS 写 #45 待合并时已合）；LOG 与 PR 重复 |
| 2026-11-22 | W-28 | 规则、判官盘成数据：`.harness/rules.json` 32 条、`oracles.json` 26 个维度 | 规则散在几份文档，不知道哪条有人守、哪条被违反过 |
| 2026-11-22 | W-29 | self-harness 孵化：skill、`pnpm harness`（status、audit、metrics、find、check、init），`pnpm workflow` 改用它 | harness 的方法只活在本项目的文档里，换个项目要从头来 |
| 2026-12-18 | W-43 | `Cargo.toml` 设 `split-debuginfo = "packed"`；`clean-stale.mjs` 增清活哈希旧 `.rcgu.o`、多余/中断增量会话与 `--release`，`--check` 增单仓 6 GB / 多 worktree 10 GB 提醒 | macOS `unpacked` 在活哈希下无限堆 `.rcgu.o`、`incremental/` 旧会话累积、多 worktree 合计占满磁盘未被及时感知 |

### 摩擦记录

- [x] 2026-11-14 云端推了 `claude/nifty-rubin-jc7pvh` 没开 PR，本地要人提醒才去看。→ W-02、W-07
- [x] 2026-11-14 每次同步原型都多出一条「示例数据跟上」（M0-22），没有机器提醒。→ W-07
- [x] 2026-11-14 应用截图和原型截图分两个目录，要人眼对着看。→ W-05
- [x] 2026-11-14 M0-12 窗口按钮来回三轮：Codex 被自动审批拦下、操控浮层挡住角落、人截图后 Agent 量像素。→ W-06
- [x] 2026-11-14 待人看的事散在 STATUS「下一步」、DECISIONS「待人看」、BACKLOG「要人定」。→ W-03
- [x] 2026-11-14 LOG 一天 10 条，和 STATUS、PR 描述重复；STATUS 的「接手须知」是长期规则，却每次跟着整份改写。→ W-04
- [x] 2026-11-14 11-13 的云端分支 `claude/zen-dirac-3ba2zc` 一直没合并也没删，没人知道。→ W-07（`pnpm workflow --fetch` 会列出来）
- [x] 2026-11-19 `pnpm screens --compare` 只截默认状态，改动在检查器里（选中 frontend-design、Codex 切换）时看不到；拼图缩到 2000 宽，字认不出，要手动 `sips` 裁图放大。M0-23 又为看检查器状态临时写了一段 Playwright。→ W-14（待做）
- [x] 2026-11-19 PR #12 叠在 #11 的分支上，#11 合并时 `--delete-branch` 删了 base，GitHub 直接关掉 #12（不会自动改到 main），只能用同一分支重开 #13。叠 PR 时先合下层、不删分支，改完上层的 base 再删。→ W-15
- [x] 2026-11-19 问 M1-pre-07 时 Agent 没先查 9.3，把 11-14 已定的快照保留期又问了一遍，人选了相反的答案，只好再问一次才收回。拆条目时应先在 9.3 和 DECISIONS 里查「已定」，问题清单只留真没定的。→ W-12
- [x] 2026-11-19 M1-03 要拿 `skills` CLI 的真实哈希做样例，运行从 npm 包抽出的 JS 被自动权限拦下，只能另写 Python 参考实现，证据弱一档。要和外部工具逐字节对齐的条目，可以让人在本机跑一次 CLI 生成样例，或在 CI 里装 CLI 跑对照。→ W-13（待做）
- [x] 2026-11-19 M1-05 的索引用了 TOML，和设计文档 7.2「索引用 SQLite」相反，Agent 只记成「Agent 定」就合并了，人在下一轮选改回 SQLite，返工一遍。实现前应对照 7.1、7.2 的技术选型，和文档不一致的取舍先问人。→ W-12
- [x] 2026-11-19 资产库的并发 bug（暂存目录名被重用）本机 `pnpm check` 一直通过，合进 main 后才在 #24 的 CI 上偶发失败，挡住了不相干的 PR。并发相关的测试只跑一次抓不到偶发问题。→ W-24（待做）
- [x] 2026-11-19 GitHub 上「重跑」PR 的 CI 用的是当初的合并提交，带不上 main 后来的修复；要用 `gh pr update-branch` 把 main 合进分支，触发新的 CI。→ W-22
- [x] 2026-11-19 M1-09 开工前跑了 `pnpm workflow find 登记`，34 处结果被 Agent 用 `tail -30` 截掉，漏看 9.2「登记项目时询问一次」物化方式；写完 STATUS 才发现，回头补做。`find` 结果多时要按文件分组或给 `--limit`，别靠截断。→ W-16
- [x] 2026-11-20 想把原型搬到本地，三个会话才有结论：第一次只试了 `--settings` 覆盖成 `0`，没读到文档里「设成 `0` 也照样关」；删掉后能读不能改，又查出要 feature flag，牵出遥测与隐私的取舍，中途一度定成退回 web 端又改回来。查环境变量先读官方 env-vars 页那一行；能不能用某个功能，先用一次性会话实测到底再问人取舍。→ W-23
- [x] 2026-11-20 本地跑 `check.js` 会重生成全部画板的截图，没改的 5 张也因为本机字体和云端不同而变了，要手动 `git checkout` 还原；看登记流程这种非默认状态，又临时写了一段 Playwright 点按钮截图（同 W-14）。`check.js` 可以只截内容变了的画板，或加 `--only <画板>`。→ W-17
- [x] 2026-11-21 设计参考站（Nicelydone、Refero、Mobbin、Curated、60fps）的 MCP 都没接，公开页面要登录或超时；Apple HIG、Emil 的页面靠 JS 渲染，网页抓取只拿到标题，改写无头 Playwright 取正文和截图。要常做设计参考，可以接这些 MCP，或在 `tools/` 里放一个取正文、截图的脚本。→ W-23、W-25（待做）
- [x] 2026-11-21 预览器和 `check.js` 只认 `prototype/project/`，要在不碰 `prototype/` 的前提下渲染画布上的草稿画板，得在草稿目录里用软链搭一份仓库结构，再另写一段 Playwright 按步骤点击截图（同 W-14）。`check.js` 可以加 `--src <目录>` 和 `--only <画板>`。→ W-17
- [x] 2026-11-21 第一版只在现行画板上修了七处，人要的是整体重做；任务书说「自主优化、允许调整结构」时，应先拿一页出大方向给人看，而不是先做最稳妥的修补。→ W-23
- [x] 2026-11-21 预览器每次 setState 都整块重建 DOM，悬停联动（onMouseEnter 里 setState）会在鼠标下反复触发、死循环；画板里要先判断值没变就不 set。→ W-21、W-26（待做）
- [x] 2026-11-21 画布发布被拒「没看过最新版」：只读了 `canvas.json` 不够，要按 `paths` 读一遍要改的画板文件才能发，哪怕本地副本和线上一样。→ W-19
- [x] 2026-11-21 画板不许挂全局 keydown，`autofocus` 对动态插入的弹层也不生效，⌘K、Esc、↑↓ 在原型里只能挂到画板根元素上，焦点在 body 时收不到。键盘交互只能靠文字说明，没法在原型里验证。→ W-21
- [x] 2026-11-21 子代理不让写报告文件，任务书要的 `review/report.md` 没写成，细节只能塞进交接消息。→ W-20
- [x] 2026-11-21 画布发布又被拒「没看过最新版」：用 `paths` 读过全部要改的文件、再读过 `canvas.json` 仍被拒，要不带 `path` 的 `read` 一次才放行。发布前的读法写进任务书模板。→ W-19
- [x] 2026-11-21 子代理改完画布发布时，先被拒「没看过最新版」（又要不带 `path` 的 `read`），重发时被 auto mode 分类器以「Unsanctioned Communication」拦下，本轮改动只能留在草稿目录等人放行。任务书让子代理发布画布前，要先确认这个会话放行了 Artifact 发布。→ W-19
- [x] 2026-11-21 预览器重建 DOM 后，Chrome 会对指针下的新元素补发 mouseenter，悬停型弹层关掉又自己打开；Esc、再点关闭时要记一个「静音」状态，等指针离开再清。→ W-21、W-26（待做）
- [x] 2026-11-21 画板里的弹层只能 absolute 定位，检查器和左栏是滚动容器，气泡会被裁；只能逐个量位置、写死偏移，真实应用要用不受 overflow 限制的弹层（D-34 一并做）。→ W-21
- [x] 2026-11-21 走查脚本 `btn:` 按名字子串匹配再取最后一个，「同步」点到了别的按钮，「从未使用」点到了行里的状态字，换成 CSS 选择器才走通。走查脚本可以默认精确匹配，并在匹配到多个时报出来。→ W-18
- [x] 2026-11-21 发布画布时，只读 canvas.json 或整份读一次都不够：本会话还要用 read 的 paths 读过每个要覆盖的画板文件（读到另一个目录，免得盖掉本地改动），否则被拒为「没看过最新版」。子代理改完、主会话发布时尤其容易踩。→ W-19
- [x] 2026-11-21 走查脚本 `click:漂移` 按文字精确匹配，先点到了侧栏里项目旁的「漂移」标签，跳去了项目页，截图白拍；同一页面上重名的文字多时要按区域（`[aria-label=…] button`）限定。→ W-18
- [x] 2026-11-21 openai.com/codex 和介绍页被 Cloudflare 人机验证挡住，只截到空白页；官方图标要从 VS Code 扩展页、GitHub 仓库头像、文档站 favicon 这类不设验证的页面取。→ W-23
- [x] 2026-11-22 H-09 交给 Codex 走了三次都没成：`-s workspace-write` 沙箱看不到进程和窗口；开发版没有应用标识，Codex 的桌面工具接不上；从 Claude Code 会话起的进程没有辅助功能、屏幕录制权限。AGENTS.md「Computer use」的固定命令在本机走不通，要先给权限或换做法。→ W-20，权限要人给（R-06）
- [x] 2026-11-22 Codex 越界改了 STATUS、DECISIONS、LOG、WORKFLOW、BACKLOG，把 Agent 写的任务书记成「人说」；任务书要写明「不许改文件」。→ W-20
- [x] 2026-11-22 后台跑 `codex exec` 没接 `< /dev/null`，卡在「Reading additional input from stdin」半小时，人问了才发现。→ W-20
- [x] 2026-11-22 批 6 子代理撞上 5 小时用量上限中断，要主会话传话续上；新命令要写进第 5 节，但子代理不许碰设计文档，只能先记成 D-41 再由主会话补。→ W-20
- [x] 2026-11-22 一个跑了 22 小时、用真实 `~/.fangcun` 的 `pnpm dev` 占着 1420 端口，隔离启动先失败一次，要问人才能关。→ W-16
- [x] 2026-11-22 截图场景按看得见的文字点，原型两张画板的同一个控件读屏名不一样（全局写「谁在用 1 / 6」、资产库写「谁在用 5/6」），应用照全局写，资产库场景要改成点「5/6」才走得通；原型里不能点的文字（全局页末尾「另有 2 项只被 Codex 加载」）也没法写场景。→ W-21、P-14
- [x] 2026-11-22 `pnpm workflow accept` 只认 `prototype-sync.json` 里登记过的画板，Library 第一次有示例数据时要先手加一项再 accept。→ W-16
- [x] 2026-11-22 批 11 的 PR 没合并就接着做批 12，只能把分支叠在批 11 上；人合并 #45 后批 12 要变基，PR 的对比基准也要改。→ W-15、W-16
- [ ] 2026-11-22 命令行冒烟测试靠临时手写：macOS 没有 `timeout`、zsh 不按空格拆变量，前两次白跑；这次冒烟抓到了记录编号撞号的 bug，说明它是个有用的判官，却没进 CI。可以做成 `pnpm smoke`，在隔离的 HOME 里跑第 5 节的每条命令，进 CI（W-37）
- [ ] 2026-11-22 菜单栏、Dock 里的名字、中文应用菜单这类只有打开应用才看得见的东西，Agent 没有判官：桌面操作按规矩交给 Codex，而那条路在本机不通，只能攒到 R-06 让人看
- [ ] 2026-12-13 `apps/desktop/scripts/scenes.mjs` 对按钮按可见文字宽松子串匹配：弹窗提交按钮加 `⌘↩` 键帽或侧栏加「待同步」徽标时，分别撞车工具栏「登记…」和侧栏链接，直到跑 `pnpm screens --compare` 才暴露；`W-38` 升级真断言场景时应改用明确语义定位器并避免跨区宽松匹配
- [ ] 2026-12-24 多个工作目录各自编译，六个 `target` 加主目录共占 37 GB，把磁盘写满，命令起不来、合并后的检查白跑：`clean:stale` 只管主目录。应在合并工作目录后自动清它的 `target`，或让只读检查共用一份
- [ ] 2026-12-24 任务书把 MCP 收录写成会改工具配置，和内核行为相反，子代理核对内核后才纠正：任务书里写内核行为时要附代码位置。〔方法〕
