# 方寸 Fangcun

方寸是 Agent 上下文的「包管理器 + 环境管理器」：管理 Skills、MCP、指令文件三类资产，让每个项目声明自己需要什么、锁定到哪个版本，并能随时看见 Agent 实际加载了什么。形态是 Mac 桌面应用加命令行 `fangcun`。完整设计见 [docs/product-design.md](docs/product-design.md)。

本文件是每次工作的入口，只放长期不变的东西。进展和待办在 `docs/` 里，按下面的顺序读，够用就停。

## 按需阅读的顺序

| 层 | 文件 | 什么时候读 |
| --- | --- | --- |
| 0 | `AGENTS.md`（本文件） | 每次，自动加载 |
| 1 | `docs/STATUS.md` | 每次开工先读：下一步、卡在哪（只有判断）。事实跑 `pnpm workflow --fetch` 看：开着的 PR、待人处理、没合并的分支、落后的示例数据 |
| 2 | `docs/BACKLOG.md` | 要挑活或查某件事的状态时 |
| 3 | `docs/product-design.md` 的对应章节 | 要设计或实现某个功能时，按下面的章节索引只读那一节。全文约 890 行，不要通读 |
| 4 | `docs/ARCHITECTURE.md` | 要写代码时：代码怎么组织、不能破的规则、照着原型实现一个页面的步骤 |
| 5 | `docs/WORKFLOW.md` | 要交接、同步原型、复盘工作流时：一轮迭代怎么走、口令、质量关 |
| 6 | `docs/DECISIONS.md`；git log 与 PR | 要查某个决定的来由、某天做了什么时。`docs/LOG.md` 2026-11-22 起停写，只作历史 |

## 目录

| 路径 | 内容 |
| --- | --- |
| `AGENTS.md` | 本文件，指令文件的正本 |
| `CLAUDE.md` | 指向 `AGENTS.md` 的软链。不要单独编辑 |
| `docs/product-design.md` | 产品设计方案（中文） |
| `docs/STATUS.md` | 下一步和卡在哪，只写判断，每次收工整份改写 |
| `docs/BACKLOG.md` | 待办，按期分节，带状态标记 |
| `docs/DECISIONS.md` | 决定记录，只追加 |
| `docs/LOG.md` | 旧的工作日志，2026-11-22 起停写 |
| `docs/ARCHITECTURE.md` | 工程架构：模块、规则、IPC 约定、命令、实现要点 |
| `docs/WORKFLOW.md` | 工作流：角色、一轮迭代、口令、交接规则、同步原型、质量关、复盘 |
| `tools/workflow/` | `pnpm workflow`：工作流现在卡在哪。通用部分来自 `self-harness` |
| `self-harness/` | 在本仓库孵化的通用 skill：harness 的生命周期（开工、收工、审计、度量、复盘）。不写本项目专有的词，`pnpm lint` 守着 |
| `.harness/` | 本项目给 self-harness 的数据：配置、规则清单、判官清单 |
| `crates/fangcun-core/` | 内核（Rust）。全部业务逻辑在这里，桌面应用与命令行共用 |
| `crates/fangcun-cli/` | 命令行 `fangcun` |
| `apps/desktop/` | 桌面应用。`src-tauri/` 是 Tauri 外壳，`src/` 是 React 界面 |
| `adapters/` | 各 Agent 工具的声明式适配器，每个工具一份 TOML |
| `prototype/` | 网页版原型画布的源文件镜像，实现界面时参考。只同步，不手改。同步记录在 `prototype/README.md` |
| `tools/prototype-preview/` | 原型的本地预览器和同步检查脚本 `check.js`。用法见 `prototype/README.md`「本地看」 |

## 开发命令

都在仓库根目录运行。完整的表和环境要求在 `docs/ARCHITECTURE.md`「命令」。

| 命令 | 作用 |
| --- | --- |
| `pnpm install` | 装前端依赖 |
| `pnpm dev` | 桌面应用，连内核 |
| `pnpm dev:fixtures` | 浏览器里看界面，用照抄原型的示例数据 |
| `pnpm cli -- <命令>` | 运行命令行 |
| `pnpm bindings` | 改了内核里导出给界面的类型后运行 |
| `pnpm screens [画板…]` | 给应用截图，和 `prototype/screens/` 里同名的原型截图对比。加 `--compare` 出差异拼图 |
| `pnpm window-shot` | 给真实的桌面窗口截图，量窗口按钮对齐 |
| `pnpm workflow` | 看工作流卡在哪：开着的 PR、待人处理、没合并的分支、原型待改、落后的示例数据 |
| `pnpm harness audit` | harness 体检：常驻长度、规则档位、判官缺口。`metrics` 出度量 |
| `pnpm check` | 提交前跑：格式、lint、类型检查、全部测试、前端构建 |

写代码时守 `docs/ARCHITECTURE.md`「不能破的规则」。最要紧的三条：业务逻辑只在内核；写用户的文件只经变更计划和 `Kernel::apply`，只写 7.5 的写入范围、写前留快照；界面只经 `ipc/` 取数据，颜色只用「墨格」token。

## 设计文档章节索引

用标题检索，不要靠行号。

| 要了解 | 读这一节 |
| --- | --- |
| 定位、三个核心主张、命名 | 1. 结论先行 |
| 痛点、本机扫描到的事实、五个根因 | 2. 痛点深挖 |
| 竞品 | 3. 现状与竞品 |
| 七个概念、四层作用域、版本、六条设计原则 | 4. 核心理念与概念模型 |
| MVP 六项能力与验收、命令行、明确不做 | 5. MVP 核心功能 |
| 窗口骨架、检查器统一结构 | 6.1 形态 |
| 某个页面 | 6.2 体检报告、6.3 项目页、6.4 资产库、6.5 套装、6.6 全局、6.7 活动 |
| 变更计划、关键流程 | 6.8、6.9 |
| 视觉规范要点 | 6.10 视觉与交互基调 |
| 技术选型、模块、适配器、清单示例、安全 | 7. 技术架构 |
| 分期与指标 | 8. 路线图 |
| 人已拍板的事、界面遗留项的结论 | 9.2、9.3 |

## 谁说了算

顺序是 **设计 → 原型 → 实现**，原型跟着产品设计走（2026-11-14 人定）。

- **需求**：产品设计文档是唯一来源，界面也一样。第 6 节写的就是界面的要求，原型和设计系统「墨格」按它画。
- **两者不一致**：以设计文档为准，改原型，不改文档。原型里有、文档里没有的东西，算一条设计提议：问人要不要写进文档，写进去之前不实现。
- **文档没写到的设计**：先跑 `pnpm workflow find <关键词>` 确认没定过，再问人，一件一件问，每件至少三个选项并标出推荐项。实现时和第 7 节技术选型不一致的取舍也算，先问人。结论写进正文和 9.3，原话记进 `docs/DECISIONS.md`。
- **示例数据**：线框图与原型用同一套数据（6 个项目、全局 31 项、资产库 38 项等）。新画线框图时不要另编一套。

### 每轮迭代

1. **设计**：改 `docs/product-design.md`，人确认。没确认的不往下走。要改原型的地方逐条写进 BACKLOG「原型待改」。
2. **原型**：人在网页版画布里改，或者让 Agent 按「原型待改」改画布（在终端的本地会话里，用 Artifact 工具）。改完同步到 `prototype/`，逐条对照文档，列出不符合的地方，直到原型符合文档。
3. **实现**：只实现文档已确认、原型也已符合的部分。看样子、文案、示例数据时读 `prototype/`，判断该不该做时读文档。

每一步谁做、人说什么口令、交给下一步什么、靠什么把关，见 `docs/WORKFLOW.md`。交接物只有 PR 和 BACKLOG 条目；要人定、要人看的事一律进 BACKLOG「待人处理」。

## 原型怎么读

人在网页版画布里改原型，再把源文件同步到 `prototype/`。实现时读 `prototype/`，不读网页（2026-11-14 人定）。

- 画布：https://claude.ai/artifact/WAK5PGWGuUmNNAYS8hFcXq 。旧画布 CJ7tjMr5uEiXFFCcVcBEpp 是按 9.3 补改之前的版本，不再更新。
- 当前同步到哪个版本、哪个文件对应哪一节，看 `prototype/README.md`。
- `prototype/` 只同步，不手改。要改原型，先问人；人让 Agent 改时，用 Artifact 工具改画布再同步回来。

### 文件结构

- `prototype/screens/<名称>.png`：每张画板默认状态的截图，同步时由 `check.js` 生成。先看截图了解布局，再读源文件。
- `prototype/project/canvas.json`：画板索引。`boards` 里每张画板的位置、尺寸、标题，`notes` 是画布上的标题和便签。
- `prototype/project/<名称>.dc.html`：每张画板一个文件，是完整的 HTML，分三段：
  1. `<helmet><style>`：页面基础样式。`.fc{--bg:…}` 和 `.fc.dark{…}` 是「墨格」的颜色 token，浅色与深色各一套。实现时颜色从这里和 `DesignSystem.dc.html` 取，不要另调。
  2. `<x-dc>` 里的标记：界面本身。样式写在行内 `style` 里。`{{name}}` 是绑定到脚本的值；`<sc-for list="{{xs}}" as="x">` 是循环，`<sc-if value="{{cond}}">` 是条件；`onClick="{{fn}}"` 是事件；`<a href="Activity.dc.html">` 是跳到另一张画板。
  3. 末尾的 `<script type="text/x-dc" data-dc-script>`：`class Component extends DCLogic` 的 `renderVals()`。里面有状态的默认值、示例数据（如活动页的 `EV`、全局页的 `ROWS`）和交互逻辑。`data-props` 是画布上的调节项，例如深色模式、密度。
- 画布的运行时 `support.js` 不在仓库里，直接打开文件没有样式。要看样子，看 `prototype/screens/` 的截图，或者用 `tools/prototype-preview/` 的预览器，用法见 `prototype/README.md`「本地看」。
- 预览器是自己写的，支持 `{{}}`、`sc-for`、`sc-if`、事件、`dc-import` 和画板间链接。还不支持 `x-import`（设计系统组件）。同步时由 `check.js` 把关，见「同步」第 4 步。

### 怎么读

- 先看 `prototype/screens/` 里那张画板的截图，再按 `prototype/README.md` 的表找到源文件，用 `grep -n` 找要的文案或数据，只读那一段。单个文件 25–80KB，不要整份读。
- 找脚本段：`grep -n data-dc-script prototype/project/*.dc.html`。
- 看结构时去掉行内样式和图标：`sed -E 's/ style="[^"]*"//g; s/<svg.*<\/svg>//g' 文件`。
- 实现时：文案和示例数据照抄；结构和交互按原型改写成 React 组件，不要搬 `DCLogic` 或 `sc-*` 标签；视觉只用「墨格」token。
- 实现后：`pnpm screens --compare <画板>` 出「原型 · 应用 · 差异」拼图，对着看。示例数据跟上原型后 `pnpm workflow accept <画板>`。完整步骤见 `docs/ARCHITECTURE.md`「照着原型实现一个页面」。

### 同步

人说「同步原型」时，在终端里开的本地 `claude` 会话里做（或 Claude 桌面应用；VS Code 插件和 `-p` 里没有 Artifact 工具），步骤见 `docs/WORKFLOW.md`「同步原型」。最后一步是开 PR，不要只推分支。claude.ai 云端会话仍可作备用。

别的会话只需 `git pull` 拿到最新的 `prototype/`，包括截图。

## 交流

跟人交流和写文档用中文，技术词汇可保持英语。

## 设计的前提

来自设计文档第 1 节和 4.6 节。要改其中任何一条，先问人。

- Agent 读取的目录是构建产物，不是源。以项目为中心，全局层尽量薄。先看见，再管理。
- 不发明运行时，只写各工具的原生位置。卸载方寸后一切照常工作。
- 文件即真相：清单 `fangcun.toml` 与锁 `fangcun.lock` 是纯文本，界面只是它们的编辑器。
- 预览先于写入，一切可撤销，只动自己的东西。
- 本地优先，零遥测，不需要账号。
- MVP 覆盖 Skills、MCP、指令文件，首批完整支持 Claude Code 与 Codex。先做只读的 M0。
- 技术栈是 Rust 内核 + Tauri 2 外壳 + React 界面。桌面应用与命令行共用内核。
- 全部开源。清单格式是自有的 `fangcun.toml`，可导入导出 `skills-lock.json`。产品名是方寸 Fangcun。

后两条是人在 2026-11-14 确认的，完整结论见设计文档 9.2。

## 写文档的约定

- **固定术语**：资产、同步（同步方式：本机软链 / 拷入仓库，界面不出现「物化」）、收录、本地已改、写回源仓库 / 还原锁定版 / 转为项目独立文件（顺序固定）、固定 / 跟随、常驻（永远标「估算」）。
- **语气**：陈述事实，给出数字，按钮写动作。不写安抚性的话。
- **状态**：一律「圆点加短标签」，颜色只用「墨格」的六种语义，不新增。
- **章节编号**：增删小节后检查全文的交叉引用。

## 收工前必须做的事

每次工作结束前按这个顺序更新，缺一项都算没做完。做了什么写在 PR 描述里，不另记日志。

1. `docs/STATUS.md`：整份改写，不超过 40 行，只写判断：下一步、卡在哪、接手须知。分支、PR、计数这类事实 `pnpm workflow` 算得出来，不写。长期有效的实现知识写进 `docs/ARCHITECTURE.md`「实现要点」。
2. `docs/BACKLOG.md`：改对应条目的状态标记。新发现的活加进去，不要只留在对话里。
3. `docs/DECISIONS.md`：人新定了什么，记原话和日期。自己做的取舍也记，标「Agent 定」。之后被人推翻的，在原条目后补「推翻」。
4. `docs/WORKFLOW.md`「摩擦记录」：这次在流程上卡过的地方（等人传话、重复劳动、返工、缺工具），一条一行。是 self-harness 方法本身的问题，结尾标〔方法〕。没有就不写。
5. 动了规则或质量关的，同步改 `.harness/rules.json`、`oracles.json`。

## 多 Agent 协作约定

### Claude Code

| 工作包 | 模型 | `effort` | 升级 |
|---|---|---|---|
| 规则明确的定位、清单/文档检查、结构化提取 | Opus 5.5 | `low` | 需上下文/证据冲突升 `medium` |
| 主要开发实现、代码理解、局部修复 | Opus 5.5 | `medium` | 多组件/复杂状态、视觉或安全审查升 `high` |
| 关键架构、核心决策、复杂设计、事务安全、跨页面一致性 | Opus 5.5 | `high`，必要时 `xhigh` | 先缩小问题、补证据 |

显式传 `model: "opus"` 与 `effort`；首次派发让子代理报告模型 ID（应为 `claude-opus-5-5`）。`fork` 忽略 `model` 且沿用主会话强度，需不同强度时改用 `Explore`/`Plan`/`general-purpose`。

### Computer use（通用）

- 操控桌面/GUI（点击、输入、截图、系统设置、Finder 等）**必须调用本机 Antigravity 命令行 `agy`，型号固定 `gemini-4-neon-high`**（2026-12-23 人定，取代 Codex）；Claude Code 不得用自身 computer-use/浏览器工具代替。
- 要先打开 Antigravity 应用并由人授予桌面权限。只在隔离的测试数据上操作，截图会发给 Google，画面里不能有密钥和真实配置：
  ```sh
  agy --model gemini-4-neon-high --print-timeout 30m -p "<任务书>" < /dev/null
  ```
  任务书写明「只写证据目录，不改仓库文件」，其余见 `docs/WORKFLOW.md`「任务书」。不加 `--dangerously-skip-permissions`。
- 同时仅一个负责人操作桌面；无头脚本（check/Playwright）不算 computer use。`agy` 或该模型不可用时停止并报告。
- 产品文案（界面文字、报错、README）由同一型号起草，主会话按固定术语和事实核对后才落盘。
