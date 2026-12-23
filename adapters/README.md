# 适配器

每个 Agent 工具一份声明式描述。适配器是数据，不是代码（设计文档 7.3）：工具改了目录约定，改这里的 TOML，不改内核。

## 加载顺序

1. 内置：本目录的文件在编译时打进内核（`crates/fangcun-core/src/adapter/registry.rs`）。
2. 热更新：`~/.fangcun/adapters/<id>.toml`，同名时盖过内置的那份。还没实现。

新增一个工具：加一份 `<id>.toml`，在 `registry.rs` 的 `BUILTIN` 里登记，补回归样例。

## 格式

结构体在 `crates/fangcun-core/src/adapter/schema.rs`，开了 `deny_unknown_fields`：文件里出现结构体不认识的字段会直接报错，所以格式和数据必须一起改。

路径写法：`~/` 开头是主目录下的位置（全局层用）；`/` 开头是绝对路径；其余相对项目根目录（项目层、个人层用）。

```toml
schema = 1                     # 描述格式的版本

[tool]
id = "claude-code"             # 与 fangcun.toml 里 targets 的写法一致
name = "Claude Code"           # 界面上显示的名字
support = "full"               # full：完整支持。scan-only：只读扫描

[detect]                       # 可选。任一目录存在或任一命令可执行就算「检测到」；不写按没检测到处理，不参与「分发不齐」
dirs = ["~/.claude/projects"]  # 只写工具自己生成、别的工具和方寸都不会建的目录
commands = ["claude"]          # 在 PATH、/opt/homebrew/bin、/usr/local/bin、~/.local/bin 里找，只看存在且可执行，不运行

[capabilities]                 # 每一项都可省略，省略表示还没核实，界面按「未知」处理
follows-symlinks = true        # 是否跟随软链
project-mcp = true             # 是否支持项目级 MCP
per-project-disable = true     # 是否支持按项目停用
disable-model-invocation = true # 是否遵循 SKILL.md 的 disable-model-invocation: true（常驻为 0）

[[skills]]                     # 一个 skill 目录，下面每个含 SKILL.md 的子目录是一个 skill
scope = "global"               # global | project | personal
path = "~/.claude/skills"
walk = "root"                  # 项目层从哪些目录找：root | ancestors | git-root-down
lock = { path = "~/.agents/.skill-lock.json", format = "skills-cli" }  # 可选，配套的锁文件。项目层写相对项目根目录的路径
source = "builtin:codex"       # 可选，目录里的 skill 一律算这个来源（工具自带的系统 skill），锁里查得到时以锁为准；builtin:* 绝不进写入白名单
read-only = false              # 可选，为 true 时只读发现（不进写入范围、同步不往里写，如旧兼容目录 .agent/skills）

[[instructions]]               # 指令文件
scope = "project"
names = ["CLAUDE.md", ".claude/CLAUDE.md", "CLAUDE.local.md"]
walk = "ancestors"
pick = "all"                   # all：每层列出的都读。first：每层取第一个非空的
fallback = ["AGENTS.md"]       # 所有目录里都没有 names 时改读这些
personal = ["CLAUDE.local.md"] # 属于个人层的文件名
max-bytes = 32768              # 合并后的上限，超出的不加载
max-file-bytes = 24000         # 可选，单个文件（展开引用后）的字节上限，例如 Antigravity
include-syntax = "bare-at"     # bare-at（默认，Claude Code 裸 @路径）| markdown-at-link（Antigravity @[label](path)）

import-depth = 4               # 文件里的引用一起带进来，最多几层。0 或不写表示不展开
extra-names = { file = "$CODEX_HOME/config.toml", format = "toml", key = ["project_doc_fallback_filenames"] }  # 从配置里追加文件名

[[rules]]                      # 规则目录：文件全部加载，frontmatter 带 paths 的按需加载；或按 trigger-mode 解析
scope = "project"
dir = ".claude/rules"
extension = "md"               # 默认 md，Cursor 是 mdc
walk = "root"                  # 可选，默认 root；Antigravity 为 git-root-down
max-depth = 1                  # 可选，1 表示严格平铺 1 层，忽略子目录
trigger-mode = "paths"         # paths（默认）| antigravity（always_on / model_decision / glob / manual，缺错静默不加载）
max-file-bytes = 24000         # 可选，单文件字节上限
include-syntax = "bare-at"     # 可选，同 [[instructions]]
import-depth = 0               # 可选，同 [[instructions]]

[[mcp]]                        # MCP 配置所在的文件与键路径
scope = "personal"
file = "~/.claude.json"
format = "json"                # json | toml
key = ["projects", "{project}", "mcpServers"]   # {project} 换成项目根目录的绝对路径
# 可选：工具只在满足条件时才读这份配置，不满足时界面写 unmet 的说明
requires = { file = "$CODEX_HOME/config.toml", format = "toml", key = ["projects", "{project}", "trust_level"], equals = "trusted", unmet = "项目没有标为受信任" }

[mcp-fields]                   # 服务条目里的字段名
command = "command"
args = "args"
env = "env"
url = "url"
url-aliases = ["url"]          # 可选，url 兼容别名（如 Antigravity 主键 serverUrl、兼容 url）
enabled = "enabled"            # 可选，正向开关，值为 false 时不加载
disabled = "disabled"          # 可选，反向开关，值为 true 时不加载（Antigravity）
env-reference = { prefix = "${", suffix = "}" }   # 可选：提交的配置里 env 怎么引用环境变量（密钥，M1-17）
reference-containers = ["env", "headers"]   # 可选：哪些字段里能写上面的引用。没列出的当作不支持，迁移密钥时不改
env-forward = "env_vars"       # 可选：没有 env-reference 时，按名字转发环境变量的列表字段
lazy-by-default = false        # 可选：工具是否默认懒加载 MCP 工具 schema（Antigravity 为 true）
secret-containers = ["env", "headers", "oauth.clientSecret"] # 可选：明文密钥巡检容器

[precedence]                   # 同名时谁生效，排在前面的层赢；空表示都加载
skills = ["global", "project"]
mcp = ["personal", "project", "global"]
mcp-merge = "replace"          # replace：整条取用。fields：按字段合并，赢的那层写了的字段盖上去

[path-vars]                    # 路径开头的 $名称：先取同名环境变量，没有就用这里的默认值
CODEX_HOME = "~/.codex"

[[skill-switches]]             # 配置里按 path 或 name 停用 skill 的开关表，多项匹配时后面的赢
scope = "global"
file = "$CODEX_HOME/config.toml"
format = "toml"
key = ["skills", "config"]
shape = "list"                 # list（默认）：数组，每项按 path-field 或 name-field 匹配，enabled-field 为 false 时停用
path-field = "path"
name-field = "name"
enabled-field = "enabled"
# requires = { … }             # 可选，同 [[mcp]]
# shape = "map"：对象，名字到值，值是 off-values 之一时停用；按项目停用写第一个值。例如 Claude Code：
# key = ["skillOverrides"]  shape = "map"  off-values = ["off", "user-invocable-only"]
# shape = "string-list"：字符串数组，列出即停用。例如 Antigravity `.agents/skills.json` 的 `key = ["exclude"]`。
# 项目层、个人层的开关也作用于全局层的 skill。按项目停用（7.4）写的是 scope = "project"（个人覆盖写 "personal"）的那份。

[[mcp-switches]]               # 按名字停用 MCP 服务的字符串数组，键路径里的 {project} 换成项目根目录
scope = "personal"
file = "~/.claude.json"
format = "json"
key = ["projects", "{project}", "disabledMcpServers"]
applies-to = ["global", "personal"] # 管哪几层的服务
# 没有这张表时，按项目停用 MCP 写项目层 [[mcp]] 那份配置里服务的停用字段（[mcp-fields] 的 enabled），
# 要求 [precedence] mcp-merge = "fields"，例如 Codex。都没有就不支持。

[[observed]]                   # 「其他加载项」，只看不管
kind = "hook"                  # plugin | hook | slash-command | subagent
scope = "project"
file = ".claude/settings.json" # 配置文件：键路径下的对象，每个键一项
format = "json"
key = ["hooks"]
# 或者 dir = ".claude/commands"：目录里每个 .md 一项
# 插件可以再给安装清单，界面上写「含 N 个 skill、M 个 MCP」。mcp-file、manifest 可选，
# 用来数插件声明的 MCP：安装目录下的 MCP 配置文件，和插件清单里的 mcpServers。
# install-index = { file = "~/.claude/plugins/installed_plugins.json", format = "json", key = ["plugins"], path-field = "installPath", skills-dir = "skills", mcp-file = ".mcp.json", manifest = ".claude-plugin/plugin.json" }

# 目录型插件可以再给启停状态表（只读，不进写入白名单）：
# plugin-state = { file = "~/.gemini/config/config.json", format = "json", key = ["plugins"], enabled-field = "enabled" }
# note = "固定附注"

[sessions]                     # 会话记录，用来统计触发次数、发现项目；支持单个 [sessions] 或多个 [[sessions]]
dir = "~/.claude/projects"
format = "claude-code-jsonl"   # claude-code-jsonl | codex-rollout-jsonl | antigravity-sqlite-jsonl，解析写在 scanner/usage.rs
```

## 现状

2026-11-14 对照各工具的当期文档核实，Claude Code、Codex 在 2026-11-19 补核一次（M1-pre-04）。出处和没读的位置写在各自文件开头。

| 工具 | 支持 | 来源 | 备注 |
| --- | --- | --- | --- |
| Claude Code | 完整 | 官方文档；会话记录、插件安装清单对照本机文件 | skill 同名时全局优先于项目；MCP 个人 > 项目 > 全局，整条取用。按项目停用用 `skillOverrides`；插件的 skill、MCP 只计数；`--add-dir` 是会话级，不读 |
| Codex | 完整 | 官方文档；MCP 合并与受信任规则用隔离的 `CODEX_HOME` 实测 | 同名 skill 都加载；MCP 项目层赢、按字段合并；项目配置只对受信任项目生效。读 `/etc/codex/skills`；自带的系统 skill 在 `~/.codex/skills/.system`，来源记 `builtin:codex`（禁止写入） |
| Antigravity | 完整 | 官方在线文档、changelog 与本机目录核实（2026-12-13） | skill 同名项目优先于全局，同全局层 `~/.gemini/config/skills > ~/.agents/skills`；`rules/*.md` 严格平铺 1 层、4 态 `trigger`（缺/错静默不加载）；MCP JSONC + 默认懒加载 + 无按项目停用全局 MCP；仓外软链门禁未实测放行，默认 `follows-symlinks = false`（引导 `vendor`） |
| Cursor | 只读扫描 | 官方文档 | 规则是 `.mdc`；界面里设的 User rules 不在文件里 |
| Copilot CLI | 只读扫描 | 官方文档 | `COPILOT_HOME` 可换目录 |
| Gemini CLI | 只读扫描 | 官方文档 | 文档写明已在 2026-06-18 被 Antigravity CLI 取代；skill 目录文档没写 |
| opencode | 只读扫描 | 官方文档 | MCP 是 JSONC、`command` 为数组，还没读 |
| Windsurf | 只读扫描 | Devin 文档（Windsurf 文档已跳转） | MCP 没读 |
| Trae | 只读扫描 | **二手来源**（引用官方页的 rulesync），官方页没能读出 | 待核实 |

只读扫描的工具参加体检（重复、分发不齐、资产数），不出现在项目页和全局页的工具切换里，也不统计使用数据。

## 回归样例

`fixtures/<id>/home` 是仿真的主目录，`fixtures/<id>/project` 是仿真的项目目录。测试在 `crates/fangcun-core/tests/adapters.rs`：把样例复制到 `target/` 下，补上要写真实路径的文件（`~/.claude.json`、会话记录），再断言生效上下文和体检结果。工具升级或改了适配器后跑：

```bash
cargo test -p fangcun-core --test adapters
```
