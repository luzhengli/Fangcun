//! 适配器 TOML 的结构。格式说明在 `adapters/README.md`，两处一起改。
//!
//! 路径写法：
//! - 以 `~/` 开头的是主目录下的绝对位置，全局层用。
//! - 以 `/` 开头的是绝对路径。
//! - 其余是相对项目根目录的位置，项目层和个人层用。

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::model::{ObservedKind, Scope, ToolId};

/// 当前内核能读的描述格式版本。
pub const SCHEMA_VERSION: u32 = 1;

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
pub struct Adapter {
    pub schema: u32,
    pub tool: ToolInfo,
    /// 没写表示还没核实。
    pub capabilities: Option<Capabilities>,
    /// 读 skill 的位置。每个位置是一个目录，下面每个子目录是一个 skill。
    #[serde(default)]
    pub skills: Vec<SkillLocation>,
    /// 读指令文件的位置。
    #[serde(default)]
    pub instructions: Vec<InstructionLocation>,
    /// 规则目录：目录下的 `.md` 全部加载，带 `paths` 的按需加载。
    #[serde(default)]
    pub rules: Vec<RulesLocation>,
    /// 读 MCP 配置的位置。
    #[serde(default)]
    pub mcp: Vec<McpLocation>,
    /// MCP 配置里的字段名。
    pub mcp_fields: Option<McpFields>,
    /// 同名时的优先级规则。
    #[serde(default)]
    pub precedence: Precedence,
    /// 「其他加载项」：插件、Hook、斜杠命令、子代理。只看不管。
    #[serde(default)]
    pub observed: Vec<ObservedLocation>,
    /// 会话记录，用来统计触发次数和发现项目。支持 `[sessions]` 单对象或 `[[sessions]]` 多目录。
    #[serde(default, deserialize_with = "deserialize_sessions")]
    pub sessions: Vec<SessionSource>,
    /// 路径里的变量：`$名称/…` 先取同名环境变量，没有就用这里的默认值。例如 `CODEX_HOME`。
    #[serde(default)]
    pub path_vars: std::collections::BTreeMap<String, String>,
    /// 配置里按名称或路径停用 skill 的开关，例如 Codex 的 `[[skills.config]]`、
    /// Claude Code 的 `skillOverrides`。按项目停用（7.4）写的也是这里。
    #[serde(default)]
    pub skill_switches: Vec<SkillSwitches>,
    /// 配置里按名字停用 MCP 服务的列表，例如 Claude Code `~/.claude.json` 按项目的
    /// `disabledMcpServers`。没有这种列表、但服务表里有停用字段的工具（Codex），按项目停用写那个字段。
    #[serde(default)]
    pub mcp_switches: Vec<McpSwitches>,
    /// 这台机器装没装这个工具怎么判断。没写表示判断不了，按没检测到处理。
    pub detect: Option<Detect>,
}

/// 任一目录存在、或任一命令能找到且可执行，就算检测到。
#[derive(Debug, Clone, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "kebab-case", deny_unknown_fields)]
pub struct Detect {
    /// 只写这个工具自己生成、别的工具和方寸都不会建的目录。
    #[serde(default)]
    pub dirs: Vec<String>,
    /// 命令名。只看文件在不在、能不能执行，绝不运行。
    #[serde(default)]
    pub commands: Vec<String>,
}

impl Adapter {
    /// 工具是否声明了 `follows-symlinks = false`（不支持或未放行仓外软链，同步应默认 `vendor` 模式，B18）。
    pub fn disallows_symlinks(&self) -> bool {
        self.capabilities.as_ref().and_then(|c| c.follows_symlinks) == Some(false)
    }
}

/// 一份配置里的 skill 开关。多项匹配时后面的赢。
///
/// - `list`：键下是数组，每一项按 `path-field`（SKILL.md 的绝对路径）或 `name-field` 匹配，
///   `enabled-field` 为 `false` 时停用。例如 Codex 的 `[[skills.config]]`。
/// - `map`：键下是对象，名字到值；值是 `off-values` 之一时停用，第一个是写入时用的值。
///   例如 Claude Code 的 `skillOverrides`。
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case", deny_unknown_fields)]
pub struct SkillSwitches {
    pub scope: Scope,
    pub file: String,
    pub format: FileFormat,
    pub key: Vec<String>,
    #[serde(default)]
    pub shape: SwitchShape,
    pub path_field: Option<String>,
    pub name_field: Option<String>,
    pub enabled_field: Option<String>,
    #[serde(default)]
    pub off_values: Vec<String>,
    pub requires: Option<Requirement>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SwitchShape {
    #[default]
    List,
    Map,
    /// 字符串数组，例如 Antigravity `.agents/skills.json` 的 `exclude`。
    StringList,
}

/// 一份配置里按名字停用 MCP 服务的字符串数组。键路径里的 `{project}` 换成项目根目录。
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case", deny_unknown_fields)]
pub struct McpSwitches {
    pub scope: Scope,
    pub file: String,
    pub format: FileFormat,
    pub key: Vec<String>,
    /// 管哪几层的服务。例如 Claude Code 的这张表不管项目 `.mcp.json` 里的。
    pub applies_to: Vec<Scope>,
}

/// 另一份配置里的一个字符串数组，例如 Codex 的 `project_doc_fallback_filenames`。
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case", deny_unknown_fields)]
pub struct ConfigList {
    pub file: String,
    pub format: FileFormat,
    pub key: Vec<String>,
}

/// 插件的安装清单：键路径下的对象，每个插件一项，项里（或项的数组首个元素里）有安装目录。
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case", deny_unknown_fields)]
pub struct InstallIndex {
    pub file: String,
    pub format: FileFormat,
    pub key: Vec<String>,
    pub path_field: String,
    /// 安装目录下放 skill 的子目录。
    pub skills_dir: String,
    /// 安装目录下的 MCP 配置文件，服务可以直接放在顶层，也可以包在 `mcpServers` 里。
    pub mcp_file: Option<String>,
    /// 安装目录下的插件清单，读它的 `mcpServers`：内联的服务表、指向 JSON 文件的路径，或两者的数组。
    pub manifest: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct ToolInfo {
    pub id: ToolId,
    pub name: String,
    pub support: SupportLevel,
    /// 这台机器上检测到了这个工具（`[detect]`）。适配器文件里不写，由内核在查询时填。
    #[serde(default)]
    #[ts(optional, as = "Option<bool>")]
    pub detected: bool,
}

/// 首批完整支持 Claude Code 与 Codex，其余工具在 M0 只读扫描（9.2）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "kebab-case")]
#[ts(export)]
pub enum SupportLevel {
    Full,
    ScanOnly,
}

/// 能力标记。没写的一项表示还没核实，界面按「未知」处理，不静默失败。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "kebab-case", deny_unknown_fields)]
pub struct Capabilities {
    /// 是否跟随软链。不跟随时物化退回「复制加哈希跟踪」（9.1）。
    pub follows_symlinks: Option<bool>,
    /// 是否支持项目级 MCP。
    pub project_mcp: Option<bool>,
    /// 是否支持按项目停用。
    pub per_project_disable: Option<bool>,
    /// 是否遵循 `SKILL.md` 的 `disable-model-invocation: true`（仅手动触发、常驻为 0）。
    pub disable_model_invocation: Option<bool>,
}

/// 项目层的位置从哪些目录找。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Walk {
    /// 只看项目根目录。
    #[default]
    Root,
    /// 项目根目录和它上面的每一层，直到文件系统根。从上往下排。
    Ancestors,
    /// 从 git 根目录往下走到项目根目录。项目根就是 git 根时只有一层。
    GitRootDown,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case", deny_unknown_fields)]
pub struct SkillLocation {
    pub scope: Scope,
    pub path: String,
    #[serde(default)]
    pub walk: Walk,
    /// 这个目录配套的锁文件，用来查来源、发现「脱节」。
    pub lock: Option<LockRef>,
    /// 目录里的 skill 一律算这个来源，例如工具自带的系统 skill 写 `builtin:codex`。锁里查得到时以锁为准。
    pub source: Option<String>,
    /// 只读发现目录（例如工具内置目录或向后兼容旧目录 `.agent/skills`）：不纳入写入范围，同步不往里写。
    #[serde(default)]
    pub read_only: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case", deny_unknown_fields)]
pub struct LockRef {
    pub path: String,
    pub format: LockFormat,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum LockFormat {
    /// `skills` 命令行的锁：`{ "skills": { 名称: { "source": … } } }`。
    SkillsCli,
}

/// 每个目录里取哪些文件。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Pick {
    /// 列出的文件都读。
    #[default]
    All,
    /// 按顺序取第一个非空的。
    First,
}

/// 指令与规则文件里引用其他文件的语法。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum IncludeSyntax {
    /// 裸 `@路径`（Claude Code）。
    #[default]
    BareAt,
    /// Markdown `@[label](path)`（Antigravity）；裸 `@路径` 不内联。
    MarkdownAtLink,
}

/// 规则目录里 frontmatter 触发模式的解析方式。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum RuleTriggerMode {
    /// 默认（Claude Code / Cursor）：有 `paths` frontmatter 算按需，否则常驻。
    #[default]
    Paths,
    /// Antigravity 规则四态：`always_on` | `model_decision` | `glob` | `manual`；缺或非法则静默不加载。
    Antigravity,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case", deny_unknown_fields)]
pub struct InstructionLocation {
    pub scope: Scope,
    /// 文件名。全局层写完整位置。
    pub names: Vec<String>,
    #[serde(default)]
    pub walk: Walk,
    #[serde(default)]
    pub pick: Pick,
    /// 所有目录里都没找到 `names` 时，改读这些文件名。
    #[serde(default)]
    pub fallback: Vec<String>,
    /// 写在这里的文件名属于个人层，例如不提交的 `CLAUDE.local.md`。
    #[serde(default)]
    pub personal: Vec<String>,
    /// 合并后的上限，超出的部分工具不加载。
    pub max_bytes: Option<u64>,
    /// 单个文件的上限（展开引用后），超出的部分按行截断，例如 Antigravity 的 24,000 B。
    pub max_file_bytes: Option<u64>,
    /// 追加到 `names` 后面的文件名，从另一份配置里读。
    pub extra_names: Option<ConfigList>,
    /// 文件里的引用语法把目标文件一起带进来，最多跟几层。0 表示不展开。
    #[serde(default)]
    pub import_depth: u32,
    /// 引用展开语法：默认裸 `@路径`，Antigravity 是 `@[label](path)`。
    #[serde(default)]
    pub include_syntax: IncludeSyntax,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case", deny_unknown_fields)]
pub struct RulesLocation {
    pub scope: Scope,
    pub dir: String,
    /// 规则文件的扩展名，默认 `md`。Cursor 是 `mdc`。
    #[serde(default = "default_rule_extension")]
    pub extension: String,
    /// 项目层规则从哪些目录找。默认只看项目根。
    #[serde(default)]
    pub walk: Walk,
    /// 最大递归层数。`Some(1)` 表示严格平铺 1 层，忽略子目录（Antigravity）。
    pub max_depth: Option<u32>,
    /// frontmatter 触发模式。
    #[serde(default)]
    pub trigger_mode: RuleTriggerMode,
    /// 单文件字节上限（展开引用后）。
    pub max_file_bytes: Option<u64>,
    /// 引用展开语法。
    #[serde(default)]
    pub include_syntax: IncludeSyntax,
    /// 引用展开深度。
    #[serde(default)]
    pub import_depth: u32,
}

fn default_rule_extension() -> String {
    "md".to_owned()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum FileFormat {
    Json,
    Toml,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case", deny_unknown_fields)]
pub struct McpLocation {
    pub scope: Scope,
    pub file: String,
    pub format: FileFormat,
    /// 服务表所在的键路径。`{project}` 换成项目根目录的绝对路径。
    pub key: Vec<String>,
    /// 工具只在满足这个条件时才读这份配置，例如 Codex 只读受信任项目的配置。
    pub requires: Option<Requirement>,
}

/// 另一份配置里某个键等于某个值。键路径里的 `{project}` 换成项目根目录。
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case", deny_unknown_fields)]
pub struct Requirement {
    pub file: String,
    pub format: FileFormat,
    pub key: Vec<String>,
    pub equals: String,
    /// 不满足时界面上的说明。
    pub unmet: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case", deny_unknown_fields)]
pub struct McpFields {
    pub command: String,
    pub args: String,
    pub env: String,
    pub url: String,
    /// `url` 的兼容别名，例如 Antigravity 首选 `serverUrl`、兼容 `url`。
    #[serde(default)]
    pub url_aliases: Vec<String>,
    /// 正向停用开关的字段名，值为 `false` 时不加载（例如 Codex 的 `enabled`）。
    pub enabled: Option<String>,
    /// 反向停用开关的字段名，值为 `true` 时不加载（例如 Antigravity 的 `disabled`）。
    pub disabled: Option<String>,
    /// 提交进仓库的配置怎么在 `env` 里引用环境变量（M1-17），例如 Claude Code 的 `${NAME}`。
    pub env_reference: Option<EnvReference>,
    /// 哪些字段里能写 `env-reference` 的引用：`env`、`headers`、`http_headers`、`oauth.clientSecret`。
    /// 没列出的一律当作不支持，方寸不改（K-22）。
    #[serde(default)]
    pub reference_containers: Vec<String>,
    /// 没有 `env-reference` 的工具：按名字从启动它的环境里转发变量的列表字段，例如 Codex 的 `env_vars`。
    pub env_forward: Option<String>,
    /// 工具是否默认懒加载 MCP 工具定义（Antigravity 默认只注入名称清单，仅 eager 工具注入完整 schema）。
    #[serde(default)]
    pub lazy_by_default: bool,
    /// 可能存放明文密钥的容器字段，例如 `["env", "headers", "oauth.clientSecret"]`。
    #[serde(default)]
    pub secret_containers: Vec<String>,
}

/// `env` 的值写成「前缀 + 变量名 + 后缀」，例如 `${` `GITHUB_TOKEN` `}`。
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case", deny_unknown_fields)]
pub struct EnvReference {
    pub prefix: String,
    pub suffix: String,
}

impl EnvReference {
    pub fn render(&self, var: &str) -> String {
        format!("{}{var}{}", self.prefix, self.suffix)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "kebab-case", deny_unknown_fields)]
pub struct Precedence {
    /// skill 同名时谁生效，排在前面的层赢。空表示都加载。
    #[serde(default)]
    pub skills: Vec<Scope>,
    /// MCP 服务同名时谁生效，排在前面的层赢。空表示都加载。
    #[serde(default)]
    pub mcp: Vec<Scope>,
    /// MCP 同名时整条取用，还是按字段合并（赢的那层有的字段盖过输的那层）。
    #[serde(default)]
    pub mcp_merge: MergeMode,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum MergeMode {
    /// 整条取用，字段不跨层合并。
    #[default]
    Replace,
    /// 按字段合并。
    Fields,
}

/// 目录型插件的启停状态表，例如 Antigravity `~/.gemini/config/config.json` 下的 `plugins.<dir>.enabled`。
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case", deny_unknown_fields)]
pub struct PluginStateIndex {
    pub file: String,
    pub format: FileFormat,
    pub key: Vec<String>,
    pub enabled_field: String,
}

/// 「其他加载项」的一处来源。
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case", deny_unknown_fields)]
pub struct ObservedLocation {
    pub kind: ObservedKind,
    pub scope: Scope,
    /// 目录：每个 `.md` 文件一项；插件目录为每个含插件清单的子目录一项；子代理同时识别 `<name>/agent.md`。
    pub dir: Option<String>,
    /// 配置文件：键路径下的对象，每个键一项。
    pub file: Option<String>,
    pub format: Option<FileFormat>,
    #[serde(default)]
    pub key: Vec<String>,
    /// 插件：从安装清单里找每个插件带的 skill，写进说明。
    pub install_index: Option<InstallIndex>,
    /// 目录型插件的启停状态配置文件（只读查询，绝不纳入写入范围）。
    pub plugin_state: Option<PluginStateIndex>,
    /// 固定附注，例如旧版工作流的迁移提示。
    pub note: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case", deny_unknown_fields)]
pub struct SessionSource {
    pub dir: String,
    pub format: SessionFormat,
}

/// 会话记录的格式。解析写在 `scanner::usage` 里，每种格式一个函数。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SessionFormat {
    /// `~/.claude/projects/<目录>/<会话>.jsonl`：每行带 `cwd`；
    /// skill 触发是 `tool_use` 的 `Skill`，MCP 调用是 `mcp__<服务>__<工具>`。
    ClaudeCodeJsonl,
    /// `~/.codex/sessions/<年>/<月>/<日>/rollout-*.jsonl`：`session_meta` 带 `cwd`；
    /// skill 触发是命令里读了 `<名称>/SKILL.md`，MCP 调用是 `mcp__<服务>__<工具>`。
    CodexRolloutJsonl,
    /// `~/.gemini/{antigravity,antigravity-cli,antigravity-ide}`：只读 SQLite `conversation_summaries.db`
    /// 加 `brain/<id>/.system_generated/logs/transcript.jsonl`。
    AntigravitySqliteJsonl,
}

fn deserialize_sessions<'de, D>(deserializer: D) -> Result<Vec<SessionSource>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum OneOrMany {
        One(SessionSource),
        Many(Vec<SessionSource>),
    }
    match Option::<OneOrMany>::deserialize(deserializer)? {
        None => Ok(Vec::new()),
        Some(OneOrMany::One(s)) => Ok(vec![s]),
        Some(OneOrMany::Many(list)) => Ok(list),
    }
}
