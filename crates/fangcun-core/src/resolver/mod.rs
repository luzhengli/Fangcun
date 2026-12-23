//! 解析器（7.2）：合并四层作用域，解出确定结果。
//!
//! 两个出口：
//! - [`effective_context`]：某个项目在某个工具下实际加载了什么（F5、6.3）。M0 就要，只读。
//! - [`resolve_lock`]：按清单解出确切版本，写锁（F3、7.4），见 `lock.rs`。
//!
//! M0 没有清单，生效上下文直接按磁盘现状和适配器的优先级规则解。
//! 同名时谁生效按工具的真实规则，不按方寸「下层覆盖上层」的设想：
//! 例如 Claude Code 的 skill 是全局层盖过项目层。

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::adapter::{Adapter, MergeMode};
use crate::model::{
    AssetKind, AssetState, ObservedKind, RuleTrigger, Scope, SyncMode, TokenEstimate, ToolId,
};
use crate::scanner::fsutil::display_path;
use crate::scanner::{Collected, InstructionFile, McpEntry, Scan, SkillCopy, short_hash};

mod infer;
mod lock;
pub use infer::{InferInput, Inferred, ModeSuggestion, infer_project, infer_targets, suggest_mode};
pub use lock::{lock_mismatches, resolve_lock};

/// 项目预算的默认值。清单里怎么写预算还没定，先用这个数。
pub const DEFAULT_BUDGET: TokenEstimate = TokenEstimate(20_000);

/// 上下文预算条：常驻成本分三段，对照项目预算。全部是估算值。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Budget {
    pub limit: TokenEstimate,
    pub instructions: TokenEstimate,
    pub skills: TokenEstimate,
    pub mcp: TokenEstimate,
    /// 没有估算的 MCP 服务数。工具定义要启动服务才读得到，M0 不启动进程。
    pub mcp_unestimated: u32,
}

impl Budget {
    pub fn total(&self) -> TokenEstimate {
        TokenEstimate(self.instructions.0 + self.skills.0 + self.mcp.0)
    }
}

/// 「在哪一层声明 · 谁覆盖谁」的一行。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Declaration {
    pub scope: Scope,
    /// 这一层里的位置。没有声明时为空。
    pub location: Option<String>,
    /// 生效的那层。
    pub effective: bool,
}

/// 单工具近 30 天在本项目的触发次数（跨工具聚合防误关，Blocker-6）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ToolUsage {
    pub tool: ToolId,
    pub tool_name: String,
    pub triggers: u32,
}

/// 生效上下文列表里的一行。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct EffectiveItem {
    /// 在这份生效上下文里唯一。
    pub id: String,
    pub name: String,
    pub kind: AssetKind,
    /// 短哈希。
    pub version: Option<String>,
    /// 生效的那一层。
    pub scope: Scope,
    /// 来自套装时是套装名。
    pub bundle: Option<String>,
    /// 六种语义里的一种。为空时圆点用灰色。
    pub state: Option<AssetState>,
    /// 状态列的短标签。
    pub label: String,
    /// 常驻估算。没有估算时为空。
    pub resident: Option<TokenEstimate>,
    /// 计不计入预算：被覆盖、按需加载、超出上限的不计。
    pub counted: bool,
    /// 位置，用 `~` 写。
    pub location: String,
    pub link_target: Option<String>,
    pub source: Option<String>,
    pub has_scripts: bool,
    /// 合成一行的成员，例如「lark-* · 16 项」。
    pub members: Vec<String>,
    /// MCP 的启动命令或地址。
    pub command: Option<String>,
    pub declared: Vec<Declaration>,
    /// 为什么是这个状态，两句白话。
    pub reason: String,
    /// 近 30 天在本项目被触发的次数。指令文件不统计，为空。
    pub triggers: Option<u32>,
    /// 全部完整支持工具近 30 天在本项目的触发次数（防单工具视角误关，Blocker-6）。
    #[serde(default)]
    pub tool_usage: Vec<ToolUsage>,
    /// 写入了哪些文件（6.3 检查器第 5 条）：方寸实际物化的路径与软链指向、按键合并的配置项，
    /// 从台账取。方寸没写过的为空。
    pub files: Vec<String>,
    /// 用到的密钥，例如「GITHUB_TOKEN → 钥匙串 github-token」。只有名称，没有值。
    pub secrets: Vec<String>,
    /// 最近活动（6.3 检查器第 6 条）：这一项的时间线，从活动记录按资产取，新的在前。
    pub recent: Vec<ItemActivity>,
    /// 漂移（6.3 检查器「漂移」块、M1-15）。
    pub drift: Option<DriftInfo>,
    /// 可更新（6.3 检查器「可更新」块、M1-16）。
    pub update: Option<UpdateInfo>,
    /// 被谁覆盖：生效那一项的 `id`。
    pub overridden_by: Option<String>,
    /// 「在本项目停用」（6.3 全局税、7.4）。只有全局层的 skill 与 MCP 有，内核按清单和适配器填。
    pub disable: Option<DisableOption>,
    /// Antigravity 规则四态触发方式；普通指令/技能/MCP 为 `None`。
    #[serde(default)]
    pub rule_trigger: Option<RuleTrigger>,
    /// `trigger: glob` 的匹配模式。
    #[serde(default)]
    pub rule_globs: Option<String>,
    /// 是否触发了大小截断（Codex 32 KiB 合并上限或 Antigravity 24 KB 单文件上限）。
    #[serde(default)]
    pub truncated: bool,
    /// 指令文件来自项目根目录的上层目录（Claude Code `walk = ancestors`）。
    #[serde(default)]
    pub above_root: bool,
    /// `SKILL.md` 声明了 `disable-model-invocation: true`（仅手动触发、常驻为 0）。
    #[serde(default)]
    pub manual_only: bool,
    /// MCP 服务在该工具下默认按需懒加载工具定义（Antigravity）。
    #[serde(default)]
    pub lazy: bool,
    /// MCP 配置中含有疑似明文密钥（覆盖 `env`/`headers`/`oauth.clientSecret`，绝不暴露值）。
    #[serde(default)]
    pub has_plaintext_secret: bool,
    /// 只能手动改的明文凭据在哪些字段（`args[1]`、`url`），不带值。密钥迁移动不了它们，
    /// 所以不计入 `has_plaintext_secret`。
    #[serde(default)]
    #[ts(optional, as = "Option<Vec<String>>")]
    pub manual_secret_fields: Vec<String>,
    /// 这一份由资产库管着：skill 是链到正本的受管软链、收录时保留的实体或同步进项目的实体；
    /// MCP 是资产库里有同样的配置。指令文件恒为否。
    #[serde(default)]
    #[ts(optional, as = "Option<bool>")]
    pub in_library: bool,
    /// `fangcun.lock` 里这一项 skill 锁定的提交号（完整）。没锁、锁里没有提交（本地来源没写版本）
    /// 或全局层时没有。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub locked_commit: Option<String>,
    /// 清单里这一项 skill 固定的版本（原样）。跟随分支或没写时没有。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub pin: Option<String>,
    /// 清单里这一项 skill 跟随的分支。固定版本或没写时没有。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub track: Option<String>,
    /// 有明文密钥但密钥迁移动不了它时的原因。能迁、或没有明文时没有。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub secret_blocked: Option<SecretBlock>,
}

/// 明文密钥迁移动不了这一条的原因。和 `materializer::secret_migrate` 的取舍同一套。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "kebab-case")]
#[ts(export)]
pub enum SecretBlock {
    /// 写在全局层配置里。
    GlobalLayer,
    /// 写在个人层配置里。
    PersonalLayer,
    /// 项目配置文件被 `.gitignore` 忽略。
    GitIgnored,
}

/// 密钥迁移只处理提交进仓库的项目配置（6.1 #13）。
fn secret_block(entry: &McpEntry, project_root: &Path) -> Option<SecretBlock> {
    if !entry.has_plaintext_secret() {
        return None;
    }
    match entry.scope {
        Scope::Global => Some(SecretBlock::GlobalLayer),
        Scope::Personal => Some(SecretBlock::PersonalLayer),
        Scope::Project | Scope::Bundle => {
            crate::scanner::fsutil::is_gitignored(project_root, &entry.file)
                .then_some(SecretBlock::GitIgnored)
        }
    }
}

/// 检查器的漂移块：差异和三种处理能不能用。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct DriftInfo {
    /// 锁定的版本，例如「4d9b1eb」。
    pub locked: String,
    /// 一句话，例如「Agent 在本项目修改了 SKILL.md，相对 4d9b1eb 多 3 行、少 1 行。」
    pub summary: String,
    pub files: Vec<crate::library::diff::FileDiff>,
    /// 链接模式：改的是资产库正本，链到它的项目一起变了。
    pub shared: bool,
    /// 取不回原版时为假（本地来源没有提交）：只能回流或分叉，差异里每个文件都算新增。
    pub original: bool,
    /// 回流用不了时的原因，例如「GitHub 来源的回流还没开放」（9.3）。能用时为空。
    pub promote_blocked: Option<String>,
    /// 同样用这一项的其他已登记项目。
    pub others: Vec<String>,
}

/// 检查器的可更新块：版本差异和受影响的项目。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct UpdateInfo {
    pub from: String,
    pub to: String,
    pub files: Vec<crate::library::diff::FileDiff>,
    /// 差异里有脚本变更（标红）。
    pub scripts: bool,
    /// 也能升到同一版的其他已登记项目，默认不勾（9.3）。
    pub others: Vec<UpdateProject>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct UpdateProject {
    pub project: crate::model::ProjectId,
    pub name: String,
    /// 例如「跟随 main · 链接」。
    pub note: String,
    /// 这个项目这一项升不了时的原因，能升时没有。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub blocked: Option<crate::kernel::UpdateBlock>,
}

/// 检查器「最近活动」的一行，点了跳到活动页那条记录。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ItemActivity {
    pub record: String,
    pub at: crate::model::Timestamp,
    pub kind: crate::journal::RecordKind,
    /// 这条记录里和这一项有关的那一行，没有时是记录的标题。
    pub text: String,
}

/// 一项全局的 skill 或 MCP 能不能在本项目停用、停没停。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct DisableOption {
    /// 写进 `[disable]` 的名字。合成一行的写全部成员。
    pub names: Vec<String>,
    /// 清单的 `[disable]` 已经停用了它们。
    pub active: bool,
    /// 近 30 天在本项目一次没用过：检查器出「全局税」块（6.3）。
    pub idle: bool,
    /// 工具不支持按项目停用时的说明，按钮置灰（9.3）。
    pub unsupported: Option<String>,
    /// 补充说明，例如 Claude Code 的 MCP 只在本机生效。
    pub note: Option<String>,
}

/// 给全局层的 skill 与 MCP 填上「在本项目停用」（7.4）。`disable` 是清单的 `[disable]`。
pub fn attach_disable(
    context: &mut EffectiveContext,
    adapter: &Adapter,
    disable: &crate::manifest::DisableSection,
) {
    let supported = adapter
        .capabilities
        .as_ref()
        .and_then(|c| c.per_project_disable)
        == Some(true);
    let tool_name = adapter.tool.name.as_str();
    // 项目层、个人层也有的同名 skill：开关只按名字匹配，停用全局那份会把它们一起关掉（H-11 实测）。
    let below: Vec<String> = context
        .items
        .iter()
        .filter(|i| i.kind == AssetKind::Skill && i.scope != Scope::Global)
        .map(|i| i.name.clone())
        .collect();
    for item in &mut context.items {
        if item.scope != Scope::Global
            || item.kind == AssetKind::Instruction
            || item.overridden_by.is_some()
        {
            continue;
        }
        let names = if item.members.is_empty() {
            vec![item.name.clone()]
        } else {
            item.members.clone()
        };
        let active = names.iter().all(|n| disable.covers(item.kind, n));
        let mcp_unsupported = item.kind == AssetKind::Mcp
            && adapter.mcp_switches.is_empty()
            && !(adapter.precedence.mcp_merge == MergeMode::Fields
                && adapter
                    .mcp_fields
                    .as_ref()
                    .and_then(|f| f.enabled.as_ref())
                    .is_some());
        let unsupported = if !supported {
            Some(format!("{tool_name} 不支持按项目停用"))
        } else if mcp_unsupported {
            Some(format!(
                "{tool_name} 不支持按项目停用全局 MCP，如需关闭请前往全局层操作"
            ))
        } else {
            None
        };
        let same_name: Vec<&String> = if item.kind == AssetKind::Skill {
            names.iter().filter(|n| below.contains(n)).collect()
        } else {
            Vec::new()
        };
        let note = if !same_name.is_empty() {
            Some(format!(
                "项目里也有同名的 {}。{tool_name} 的开关只按名字匹配，停用会把两份一起关掉，项目那份不会顶上来",
                same_name
                    .iter()
                    .map(|n| n.as_str())
                    .collect::<Vec<_>>()
                    .join("、")
            ))
        } else if item.kind == AssetKind::Skill
            && adapter.skill_switches.iter().any(|s| {
                s.scope == Scope::Project && s.shape == crate::adapter::SwitchShape::StringList
            })
        {
            Some(
                "停用记录会写入项目 .agents/skills.json 并随仓库提交给团队；若项目内有同名技能也会一并隐藏"
                    .to_owned(),
            )
        } else if item.kind == AssetKind::Mcp && !adapter.mcp_switches.is_empty() {
            Some(format!(
                "{tool_name} 没有能提交的按项目开关，停用写在本机，每台机器同步时各自写"
            ))
        } else {
            None
        };
        let idle = item.triggers == Some(0) && item.tool_usage.iter().all(|u| u.triggers == 0);
        item.disable = Some(DisableOption {
            names,
            active,
            idle,
            unsupported,
            note,
        });
    }
}

/// 「其他加载项」里的一行，只看不管。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ObservedItem {
    pub name: String,
    pub kind: ObservedKind,
    pub scope: Scope,
    pub note: Option<String>,
    pub location: String,
}

/// 按「项目 × 工具」解出的生效上下文。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct EffectiveContext {
    pub tool: ToolId,
    pub project_name: String,
    /// 项目路径，用 `~` 写。
    pub project_path: String,
    /// 项目有没有 `fangcun.toml`。
    pub has_manifest: bool,
    /// 清单的物化方式，清单没写时是同步用的默认值「链接」。没有清单时为空。
    pub mode: Option<SyncMode>,
    /// 清单的目标工具。没有清单时为空。
    pub targets: Vec<ToolId>,
    pub budget: Budget,
    pub items: Vec<EffectiveItem>,
    pub observed: Vec<ObservedItem>,
    /// 适配器能读、但这个项目里没发现的「其他加载项」类型。
    pub observed_missing: Vec<ObservedKind>,
}

/// `fangcun why <资产>` 的回答：为什么生效、来自哪一层、谁覆盖谁。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Explanation {
    pub tool: ToolId,
    pub tool_name: String,
    pub name: String,
    pub kind: AssetKind,
    pub state: Option<AssetState>,
    pub label: String,
    /// 生效的那一层。
    pub effective_scope: Scope,
    pub declared: Vec<Declaration>,
    /// 两句白话。
    pub reason: String,
}

pub fn scope_name(scope: Scope) -> &'static str {
    match scope {
        Scope::Global => "全局",
        Scope::Bundle => "套装",
        Scope::Project => "项目",
        Scope::Personal => "个人",
    }
}

fn kind_key(kind: AssetKind) -> &'static str {
    match kind {
        AssetKind::Skill => "skill",
        AssetKind::Mcp => "mcp",
        AssetKind::Instruction => "instruction",
    }
}

fn declarations(present: &BTreeMap<Scope, String>, winner: Option<Scope>) -> Vec<Declaration> {
    Scope::ALL
        .iter()
        .map(|scope| Declaration {
            scope: *scope,
            location: present.get(scope).cloned(),
            effective: Some(*scope) == winner,
        })
        .collect()
}

/// 谁赢：优先级表里排在前面的层。表为空表示都加载，返回 `None`。
fn winner(priority: &[Scope], scopes: &BTreeSet<Scope>) -> Option<Scope> {
    priority.iter().copied().find(|s| scopes.contains(s))
}

fn priority_text(priority: &[Scope]) -> String {
    priority
        .iter()
        .map(|s| format!("{}层", scope_name(*s)))
        .collect::<Vec<_>>()
        .join("优先于")
}

/// 解出某个项目在某个工具下实际加载的全部内容。
pub fn effective_context(
    scan: &Scan,
    adapter: &Adapter,
    project: &Collected,
    project_root: &Path,
) -> EffectiveContext {
    let tool = &adapter.tool.id;
    let tool_name = adapter.tool.name.as_str();
    let empty = Collected::default();
    let global = scan.global.get(tool).unwrap_or(&empty);
    // 项目里按项目停用的全局项（7.4）：全局层这份按项目的开关改过再用。
    let switched;
    let global = if project.project_switches.is_empty() && project.mcp_off.is_empty() {
        global
    } else {
        switched = global.with_project_switches(project);
        &switched
    };
    let home = scan.home.as_path();
    let mut items = Vec::new();

    instructions(global, project, home, tool_name, &mut items);
    skills(scan, adapter, global, project, project_root, &mut items);
    mcp(scan, adapter, global, project, project_root, &mut items);

    let mut budget = Budget {
        limit: DEFAULT_BUDGET,
        ..Budget::default()
    };
    for item in items.iter().filter(|i| i.counted) {
        let Some(tokens) = item.resident else {
            if item.kind == AssetKind::Mcp {
                budget.mcp_unestimated += 1;
            }
            continue;
        };
        let slot = match item.kind {
            AssetKind::Instruction => &mut budget.instructions,
            AssetKind::Skill => &mut budget.skills,
            AssetKind::Mcp => &mut budget.mcp,
        };
        slot.0 += tokens.0;
    }

    let observed: Vec<ObservedItem> = global
        .observed
        .iter()
        .chain(project.observed.iter())
        .map(|o| ObservedItem {
            name: o.name.clone(),
            kind: o.kind,
            scope: o.scope,
            note: o.note.clone(),
            location: display_path(&o.location, home),
        })
        .collect();
    let readable: BTreeSet<ObservedKind> = adapter.observed.iter().map(|o| o.kind).collect();
    let seen: BTreeSet<ObservedKind> = observed.iter().map(|o| o.kind).collect();
    let all_kinds = [
        ObservedKind::Plugin,
        ObservedKind::Hook,
        ObservedKind::SlashCommand,
        ObservedKind::Subagent,
    ];
    let observed_missing = all_kinds
        .into_iter()
        .filter(|k| !seen.contains(k) && (readable.contains(k) || readable.is_empty()))
        .collect();

    EffectiveContext {
        tool: tool.clone(),
        project_name: crate::scanner::project_name(project_root),
        project_path: display_path(project_root, home),
        has_manifest: project_root.join(crate::paths::MANIFEST_FILE).is_file(),
        mode: None,
        targets: Vec::new(),
        budget,
        items,
        observed,
        observed_missing,
    }
}

fn instructions(
    global: &Collected,
    project: &Collected,
    home: &Path,
    tool_name: &str,
    items: &mut Vec<EffectiveItem>,
) {
    for file in global
        .instructions
        .iter()
        .chain(project.instructions.iter())
    {
        items.push(instruction_item(file, home, tool_name));
    }
}

fn instruction_item(file: &InstructionFile, home: &Path, tool_name: &str) -> EffectiveItem {
    let resident = file.resident;
    let (counted, label, reason) = match file.rule_trigger {
        Some(RuleTrigger::Invalid) => (
            false,
            "配置有误 · 未加载".to_owned(),
            format!(
                "{}。{tool_name} 会静默忽略这份规则，不会加载。",
                file.invalid_reason
                    .as_deref()
                    .unwrap_or("缺少或写错了 frontmatter 的 trigger 字段")
            ),
        ),
        Some(RuleTrigger::AlwaysOn) if file.file_truncated => (
            true,
            "始终生效 · 超限截断".to_owned(),
            format!(
                "规则声明了 trigger: always_on，但展开后超过单文件上限（{} 字节），{tool_name} 会按行边界截断尾部。",
                file.max_file_bytes.unwrap_or(24_000)
            ),
        ),
        Some(RuleTrigger::AlwaysOn) => (
            true,
            "始终生效 · 常驻全文".to_owned(),
            format!("规则声明了 trigger: always_on，{tool_name} 每次会话都会加载全文。"),
        ),
        Some(RuleTrigger::ModelDecision) => (
            true,
            "智能按需 · 仅索引常驻".to_owned(),
            format!(
                "规则声明了 trigger: model_decision，{tool_name} 每次会话仅把路径与描述放进上下文索引，正文由模型按需读取。"
            ),
        ),
        Some(RuleTrigger::Glob) => {
            let label = match file.rule_globs.as_deref().map(str::trim) {
                Some(g) if !g.is_empty() => format!("按文件触发 ({g})"),
                _ => "按文件触发".to_owned(),
            };
            (
                false,
                label,
                format!(
                    "规则声明了 trigger: glob，仅在操作匹配 {} 的文件时加载，不占常驻。",
                    file.rule_globs.as_deref().unwrap_or("指定规则")
                ),
            )
        }
        Some(RuleTrigger::Manual) => (
            false,
            "手动引用".to_owned(),
            "规则声明了 trigger: manual，仅在对话中显式 @ 提及时加载，不占常驻。".to_owned(),
        ),
        None => {
            let counted = !file.on_demand && (!file.truncated || file.file_truncated);
            let (label, reason) = if file.file_truncated {
                (
                    "超限截断".to_owned(),
                    format!(
                        "这份指令文件展开后超过 {tool_name} 单文件上限（{} 字节），超出部分会被按行边界截断。",
                        file.max_file_bytes.unwrap_or(24_000)
                    ),
                )
            } else if file.truncated {
                (
                    "超出大小上限".to_owned(),
                    format!(
                        "{tool_name} 合并指令文件有大小上限，到这一份已经超出。超出的部分不会加载。"
                    ),
                )
            } else if file.on_demand {
                (
                    "按需加载".to_owned(),
                    "这条规则声明了 paths，只有碰到匹配的文件时才加载。不计入常驻。".to_owned(),
                )
            } else if let Some(target) = &file.mirror_of {
                (
                    format!("镜像自 {target}"),
                    format!(
                        "这份文件指向 {target}，{tool_name} 读它时读到的是 {target} 的全文。每次会话都加载。"
                    ),
                )
            } else if file.fallback {
                (
                    "代替首选文件".to_owned(),
                    format!(
                        "项目里没有 {tool_name} 首选的指令文件，所以改读这一份。每次会话都加载全文。"
                    ),
                )
            } else if file.above_root {
                (
                    "上层目录".to_owned(),
                    format!(
                        "它在项目根目录上面的目录里，{tool_name} 从工作目录往上逐层读取。每次会话都加载全文。"
                    ),
                )
            } else {
                (
                    "全文加载".to_owned(),
                    format!(
                        "{tool_name} 在{}层读到这份指令文件。每次会话都加载全文。",
                        scope_name(file.scope)
                    ),
                )
            };
            (counted, label, reason)
        }
    };
    let location = display_path(&file.path, home);
    let mut reason = reason;
    if !file.imports.is_empty() {
        let imports: Vec<String> = file.imports.iter().map(|p| display_path(p, home)).collect();
        reason.push_str(&format!("\n经 @ 引用一起带入：{}。", imports.join("、")));
    }
    let mut present = BTreeMap::new();
    present.insert(file.scope, location.clone());
    EffectiveItem {
        id: format!("instruction:{}", file.path.display()),
        name: file.name.clone(),
        kind: AssetKind::Instruction,
        version: file.hash.as_ref().map(|h| short_hash(&h.0)),
        scope: file.scope,
        bundle: None,
        state: None,
        label,
        resident: Some(resident),
        counted,
        location: location.clone(),
        link_target: file.link_target.as_ref().map(|t| t.display().to_string()),
        source: None,
        has_scripts: false,
        members: Vec::new(),
        command: None,
        declared: declarations(&present, Some(file.scope)),
        reason,
        triggers: None,
        tool_usage: Vec::new(),
        files: Vec::new(),
        secrets: Vec::new(),
        recent: Vec::new(),
        drift: None,
        update: None,
        overridden_by: None,
        disable: None,
        rule_trigger: file.rule_trigger,
        rule_globs: file.rule_globs.clone(),
        truncated: file.truncated,
        above_root: file.above_root,
        manual_only: false,
        lazy: false,
        has_plaintext_secret: false,
        manual_secret_fields: Vec::new(),
        in_library: false,
        locked_commit: None,
        pin: None,
        track: None,
        secret_blocked: None,
    }
}

/// 项目层 skill 指向某个来源仓库时，来源写成 `local:<仓库名>`。
fn local_source(scan: &Scan, skill: &SkillCopy) -> Option<String> {
    scan.repo_skills
        .iter()
        .find(|r| r.real_dir == skill.real_dir)
        .and_then(|r| r.project.as_deref())
        .map(|root| format!("local:{}", crate::scanner::project_name(root)))
}

/// 从项目的 `fangcun.lock` 与 `fangcun.toml`（以及 `fangcun.local.toml`）收集受管 skill 的来源，
/// 防止 `vendor` 模式同步后的项目技能误报「来源未知」（QA-14）。
fn managed_skill_sources(project_root: &Path) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    for file in [
        crate::paths::MANIFEST_FILE,
        crate::paths::LOCAL_MANIFEST_FILE,
    ] {
        if let Ok(text) = std::fs::read_to_string(project_root.join(file))
            && let Ok(manifest) = crate::manifest::parse_manifest(file, &text)
        {
            for (name, decl) in manifest.skills {
                if !decl.source.is_empty() {
                    out.insert(name, decl.source);
                }
            }
        }
    }
    if let Ok(Some(lock)) = crate::manifest::Lock::load(project_root) {
        for (name, locked) in lock.skills {
            if !locked.source.is_empty() {
                out.insert(name, locked.source);
            }
        }
    }
    out
}

/// 跨全部完整支持工具聚合某组资产在本项目近 30 天的触发次数（Blocker-6）。
fn cross_tool_usage(
    scan: &Scan,
    project_root: &Path,
    kind: AssetKind,
    names: &[&str],
) -> Vec<ToolUsage> {
    scan.tools
        .iter()
        .map(|tool| {
            let triggers: u32 = names
                .iter()
                .map(|name| {
                    scan.usage
                        .projects_using(tool, kind, name)
                        .get(project_root)
                        .copied()
                        .unwrap_or(0)
                })
                .sum();
            ToolUsage {
                tool: tool.clone(),
                tool_name: scan.tool_name(tool).to_owned(),
                triggers,
            }
        })
        .collect()
}

/// `known`：这个工具近 30 天有没有会话记录。没有时说不出「没用过」。
fn trigger_sentence_with_tools(
    triggers: u32,
    known: bool,
    tool_usage: &[ToolUsage],
    current: &ToolId,
) -> String {
    let base = trigger_sentence(triggers, known);
    let others: Vec<String> = tool_usage
        .iter()
        .filter(|u| u.tool != *current && u.triggers > 0)
        .map(|u| format!("{} {} 次", u.tool_name, u.triggers))
        .collect();
    if others.is_empty() {
        base
    } else {
        format!(
            "{base}其他工具近 30 天在本项目触发过：{}。",
            others.join("、")
        )
    }
}

fn skills(
    scan: &Scan,
    adapter: &Adapter,
    global: &Collected,
    project: &Collected,
    project_root: &Path,
    items: &mut Vec<EffectiveItem>,
) {
    let tool = &adapter.tool.id;
    let tool_name = adapter.tool.name.as_str();
    let home = scan.home.as_path();
    let priority = &adapter.precedence.skills;
    let known = crate::global::has_usage(scan, tool);
    let managed_sources = managed_skill_sources(project_root);
    let usage_for = |name: &str| -> u32 {
        scan.usage
            .projects_using(tool, AssetKind::Skill, name)
            .get(project_root)
            .copied()
            .unwrap_or(0)
    };
    let resolve_source = |copy: &SkillCopy| -> Option<String> {
        copy.source
            .clone()
            .or_else(|| {
                (copy.scope != Scope::Global)
                    .then(|| managed_sources.get(&copy.name).cloned())
                    .flatten()
            })
            .or_else(|| local_source(scan, copy))
    };

    // 同名的各份，按实际目录去重：多处软链指向同一目标只算一份；同层保留适配器声明顺序（G4）。
    let mut by_name: BTreeMap<&str, Vec<&SkillCopy>> = BTreeMap::new();
    let mut rows: Vec<EffectiveItem> = Vec::new();
    for skill in global.skills.iter().chain(project.skills.iter()) {
        if let Some(switch) = &skill.disabled_by {
            let tu = cross_tool_usage(scan, project_root, AssetKind::Skill, &[&skill.name]);
            let mut item = single_global(
                skill,
                usage_for(&skill.name),
                known,
                tu,
                tool,
                tool_name,
                home,
            );
            let mut present = BTreeMap::new();
            present.insert(skill.scope, display_path(&skill.dir, home));
            item.scope = skill.scope;
            item.source = resolve_source(skill);
            item.state = None;
            item.label = "已停用".to_owned();
            item.counted = false;
            item.declared = declarations(&present, None);
            item.reason = format!("{switch} 里的开关把它停用了，{tool_name} 不加载它。");
            rows.push(item);
            continue;
        }
        let list = by_name.entry(skill.name.as_str()).or_default();
        if !list.iter().any(|s| s.real_dir == skill.real_dir) {
            list.push(skill);
        }
    }

    // 只有全局层、没有同名冲突的 skill，逐项独立成行（不再按来源折叠合并，如 lark-*）。
    let mut plain_global: Vec<&SkillCopy> = Vec::new();
    for (name, copies) in &by_name {
        let scopes: BTreeSet<Scope> = copies.iter().map(|c| c.scope).collect();
        if copies.len() == 1 && copies[0].scope == Scope::Global {
            plain_global.push(copies[0]);
            continue;
        }
        let mut present = BTreeMap::new();
        for copy in copies {
            present
                .entry(copy.scope)
                .or_insert_with(|| display_path(&copy.dir, home));
        }
        let win_scope = if copies.len() > 1 {
            winner(priority, &scopes)
        } else {
            copies.first().map(|c| c.scope)
        };
        // 同层多份不同 `real_dir` 时，按适配器目录声明顺序（copies 中先出现者）胜出（G4）。
        let winner_idx = win_scope.and_then(|w| copies.iter().position(|c| c.scope == w));
        let winner_copy = winner_idx.map(|idx| copies[idx]);
        let winner_id = winner_copy.map(skill_id);
        let tu = cross_tool_usage(scan, project_root, AssetKind::Skill, &[name]);
        for (idx, copy) in copies.iter().enumerate() {
            let triggers = usage_for(name);
            let source = resolve_source(copy);
            let overridden = copies.len() > 1 && winner_idx.is_some() && Some(idx) != winner_idx;
            let both = copies.len() > 1 && winner_idx.is_none();
            let same_scope_win = winner_copy.is_some_and(|w| w.scope == copy.scope);
            let (state, label, reason) = if overridden && same_scope_win {
                let win_loc = winner_copy
                    .map(|w| display_path(&w.dir, home))
                    .unwrap_or_default();
                (
                    Some(AssetState::Overridden),
                    format!("被同{}层高优目录覆盖", scope_name(copy.scope)),
                    format!(
                        "{tool_name} 在{}层多个目录里都发现了同名 skill，按查找顺序优先加载 {win_loc}，这一份不加载。",
                        scope_name(copy.scope)
                    ),
                )
            } else if overridden {
                let w = win_scope.unwrap_or(Scope::Global);
                (
                    Some(AssetState::Overridden),
                    format!("被{}层同名项覆盖", scope_name(w)),
                    format!(
                        "{tool_name} 遇到同名 skill 时{}。{}层的那一份生效，这一份不加载。",
                        priority_text(priority),
                        scope_name(w)
                    ),
                )
            } else if both {
                (
                    None,
                    format!("同名 {} 份，都会加载", copies.len()),
                    format!(
                        "{tool_name} 遇到同名 skill 不合并，{} 份都出现在可选列表里。名称与描述各占一份常驻。",
                        copies.len()
                    ),
                )
            } else if copies.len() > 1 {
                let others: Vec<&str> = scopes
                    .iter()
                    .filter(|s| Some(**s) != win_scope)
                    .map(|s| scope_name(*s))
                    .collect();
                if others.is_empty() {
                    let losers: Vec<String> = copies
                        .iter()
                        .enumerate()
                        .filter(|(i, _)| Some(*i) != winner_idx)
                        .map(|(_, c)| display_path(&c.dir, home))
                        .collect();
                    (
                        None,
                        format!("优先于同{}层其他目录", scope_name(copy.scope)),
                        format!(
                            "{tool_name} 在{}层多个目录里都发现了同名 skill，按查找顺序优先加载这一份，覆盖了 {}。{}",
                            scope_name(copy.scope),
                            losers.join("、"),
                            trigger_sentence_with_tools(triggers, known, &tu, tool)
                        ),
                    )
                } else {
                    (
                        None,
                        format!("覆盖{}层同名项", others.join("、")),
                        format!(
                            "{tool_name} 遇到同名 skill 时{}，所以这一份生效。{}",
                            priority_text(priority),
                            trigger_sentence_with_tools(triggers, known, &tu, tool)
                        ),
                    )
                }
            } else if copy.disable_model_invocation {
                (
                    None,
                    "仅手动触发 · 不占常驻".to_owned(),
                    format!(
                        "SKILL.md 声明了 disable-model-invocation: true，仅支持手动 /{} 触发，不注入每轮上下文索引，常驻为 0。{}",
                        copy.name,
                        trigger_sentence_with_tools(triggers, known, &tu, tool)
                    ),
                )
            } else if source.is_none() && is_adopted(copy) {
                (
                    Some(AssetState::UnknownSource),
                    "来源未知".to_owned(),
                    format!(
                        "{tool_name} 在{}层读到它，已收录进资产库，但来源未知。{}",
                        scope_name(copy.scope),
                        trigger_sentence_with_tools(triggers, known, &tu, tool)
                    ),
                )
            } else if source.is_none() {
                (
                    Some(AssetState::UnknownSource),
                    "来源未知".to_owned(),
                    format!(
                        "{tool_name} 在{}层读到它，但内容哈希与任何已知来源都不匹配。{}",
                        scope_name(copy.scope),
                        trigger_sentence_with_tools(triggers, known, &tu, tool)
                    ),
                )
            } else {
                (
                    None,
                    trigger_label_with_tools(triggers, known, copy.scope, &tu, tool),
                    format!(
                        "{tool_name} 在{}层读到它，名称与描述常驻上下文。{}",
                        scope_name(copy.scope),
                        trigger_sentence_with_tools(triggers, known, &tu, tool)
                    ),
                )
            };
            let id = skill_id(copy);
            rows.push(EffectiveItem {
                overridden_by: if overridden { winner_id.clone() } else { None },
                disable: None,
                id,
                name: copy.name.clone(),
                kind: AssetKind::Skill,
                version: Some(short_hash(&copy.hash.0)),
                scope: copy.scope,
                bundle: None,
                state,
                label,
                resident: Some(copy.resident),
                counted: !overridden && !copy.disable_model_invocation,
                location: display_path(&copy.dir, home),
                link_target: copy.link_target.as_ref().map(|t| display_path(t, home)),
                source,
                has_scripts: copy.has_scripts,
                members: Vec::new(),
                command: None,
                declared: declarations(&present, if both { Some(copy.scope) } else { win_scope }),
                reason,
                triggers: Some(triggers),
                tool_usage: tu.clone(),
                files: Vec::new(),
                secrets: Vec::new(),
                recent: Vec::new(),
                drift: None,
                update: None,
                rule_trigger: None,
                rule_globs: None,
                truncated: false,
                above_root: false,
                manual_only: copy.disable_model_invocation,
                lazy: false,
                has_plaintext_secret: false,
                manual_secret_fields: Vec::new(),
                in_library: is_adopted(copy),
                locked_commit: None,
                pin: None,
                track: None,
                secret_blocked: None,
            });
        }
    }

    // 每个全局 skill 独立成行展示，保留各自的 id、常驻、触发统计、跨工具使用与按项目停用选项（Wave 2 Item 1）。
    for skill in plain_global {
        let triggers = usage_for(&skill.name);
        let tu = cross_tool_usage(scan, project_root, AssetKind::Skill, &[&skill.name]);
        let mut item = single_global(skill, triggers, known, tu, tool, tool_name, home);
        let mut present = BTreeMap::new();
        present.insert(Scope::Global, item.location.clone());
        item.declared = declarations(&present, Some(Scope::Global));
        rows.push(item);
    }

    rows.sort_by(|a, b| {
        scope_rank(b.scope)
            .cmp(&scope_rank(a.scope))
            .then(b.resident.cmp(&a.resident))
            .then(a.name.cmp(&b.name))
    });
    items.extend(rows);
}

/// 列表里项目层排在前面，全局层在后。
fn scope_rank(scope: Scope) -> u8 {
    match scope {
        Scope::Personal => 3,
        Scope::Project => 2,
        Scope::Bundle => 1,
        Scope::Global => 0,
    }
}

fn skill_id(copy: &SkillCopy) -> String {
    format!("skill:{}:{}", copy.name, copy.dir.display())
}

fn trigger_label_with_tools(
    triggers: u32,
    known: bool,
    scope: Scope,
    tool_usage: &[ToolUsage],
    current: &ToolId,
) -> String {
    if triggers > 0 {
        return format!("近 30 天触发 {triggers} 次");
    }
    let other_total: u32 = tool_usage
        .iter()
        .filter(|u| u.tool != *current)
        .map(|u| u.triggers)
        .sum();
    if other_total > 0 {
        return format!("其他工具近 30 天触发 {other_total} 次");
    }
    if !known {
        NO_USAGE_DATA.to_owned()
    } else if scope == Scope::Global {
        "本项目从未使用".to_owned()
    } else {
        "近 30 天未触发".to_owned()
    }
}

/// 和全局页同一句话。
const NO_USAGE_DATA: &str = "没有近 30 天的使用数据";

fn trigger_sentence(triggers: u32, known: bool) -> String {
    if triggers > 0 {
        format!("近 30 天本项目触发过 {triggers} 次。")
    } else if !known {
        format!("{NO_USAGE_DATA}。")
    } else {
        "近 30 天本项目没有触发过。".to_owned()
    }
}

/// 这一份是指向资产库正本的受管软链（已收录）。只看路径形状 `library/objects/<哈希>`：
/// 解析器拿不到方寸的数据目录。拷入仓库项目里保留的实体文件这样认不出来。
fn is_adopted(copy: &SkillCopy) -> bool {
    let mut parts = copy.real_dir.iter().rev();
    let hash = parts.next().and_then(|p| p.to_str()).unwrap_or_default();
    copy.link_target.is_some()
        && hash.len() == 64
        && hash.bytes().all(|b| b.is_ascii_hexdigit())
        && parts.next().is_some_and(|p| p == "objects")
        && parts.next().is_some_and(|p| p == "library")
}

fn single_global(
    copy: &SkillCopy,
    triggers: u32,
    known: bool,
    tool_usage: Vec<ToolUsage>,
    tool: &ToolId,
    tool_name: &str,
    home: &Path,
) -> EffectiveItem {
    let (state, label, reason) = if copy.disable_model_invocation {
        (
            None,
            "仅手动触发 · 不占常驻".to_owned(),
            format!(
                "SKILL.md 声明了 disable-model-invocation: true，仅支持手动 /{} 触发，不注入每轮上下文索引，常驻为 0。{}",
                copy.name,
                trigger_sentence_with_tools(triggers, known, &tool_usage, tool)
            ),
        )
    } else if copy.source.is_none() && is_adopted(copy) {
        (
            Some(AssetState::UnknownSource),
            "来源未知".to_owned(),
            format!(
                "{tool_name} 在全局层读到它，已收录进资产库，但来源未知。{}",
                trigger_sentence_with_tools(triggers, known, &tool_usage, tool)
            ),
        )
    } else if copy.source.is_none() {
        (
            Some(AssetState::UnknownSource),
            "未收录".to_owned(),
            format!(
                "{tool_name} 在全局层读到它，但尚未纳入资产库，无法追踪来源与版本。{}",
                trigger_sentence_with_tools(triggers, known, &tool_usage, tool)
            ),
        )
    } else {
        (
            None,
            trigger_label_with_tools(triggers, known, Scope::Global, &tool_usage, tool),
            format!(
                "{tool_name} 在全局层读到它，每个项目都会加载它的名称与描述。{}",
                trigger_sentence_with_tools(triggers, known, &tool_usage, tool)
            ),
        )
    };
    EffectiveItem {
        id: skill_id(copy),
        name: copy.name.clone(),
        kind: AssetKind::Skill,
        version: Some(short_hash(&copy.hash.0)),
        scope: Scope::Global,
        bundle: None,
        state,
        label,
        resident: Some(copy.resident),
        counted: !copy.disable_model_invocation,
        location: display_path(&copy.dir, home),
        link_target: copy.link_target.as_ref().map(|t| display_path(t, home)),
        source: copy.source.clone(),
        has_scripts: copy.has_scripts,
        members: Vec::new(),
        command: None,
        declared: Vec::new(),
        reason,
        triggers: Some(triggers),
        tool_usage,
        files: Vec::new(),
        secrets: Vec::new(),
        recent: Vec::new(),
        drift: None,
        update: None,
        overridden_by: None,
        disable: None,
        rule_trigger: None,
        rule_globs: None,
        truncated: false,
        above_root: false,
        manual_only: copy.disable_model_invocation,
        lazy: false,
        has_plaintext_secret: false,
        manual_secret_fields: Vec::new(),
        in_library: is_adopted(copy),
        locked_commit: None,
        pin: None,
        track: None,
        secret_blocked: None,
    }
}

/// MCP 启动命令或远程地址的展示文本，自动脱敏内嵌凭据（URL userinfo / query 密钥 / CLI 参数，N14）。
pub fn mcp_command(entry: &McpEntry) -> Option<String> {
    match (&entry.command, &entry.url) {
        (Some(command), _) => Some(command_text(command, &entry.args)),
        (None, Some(url)) => Some(redact_command_token(url)),
        _ => None,
    }
}

/// 启动命令加参数的展示文本，凭据换成占位。给界面、命令行看的命令一律经这里。
pub(crate) fn command_text(command: &str, args: &[String]) -> String {
    command_parts(command, args).join(" ")
}

/// 同 [`command_text`]，不拼起来：第一段是命令，其余和 `args` 一一对应。
pub(crate) fn command_parts(command: &str, args: &[String]) -> Vec<String> {
    let mut parts: Vec<String> = Vec::with_capacity(args.len() + 1);
    parts.push(redact_command_token(command));
    let mut redact_next = false;
    for arg in args {
        if redact_next {
            parts.push(crate::secrets::REDACTED_PLACEHOLDER.to_owned());
            redact_next = false;
        } else if is_secret_flag(arg) {
            parts.push(arg.clone());
            redact_next = true;
        } else {
            parts.push(redact_command_token(arg));
        }
    }
    parts
}

fn is_secret_flag(arg: &str) -> bool {
    let stripped = arg.trim_start_matches('-');
    if stripped.len() == arg.len() || stripped.contains('=') {
        return false;
    }
    crate::secrets::is_secret_key_name(stripped)
}

/// 命令、参数、地址里的一段脱敏后的样子。
fn redact_command_token(token: &str) -> String {
    redact_known_prefixes(&redact_assignment(token))
}

/// 按写法认出凭据：`名: 值` 的请求头、`键=值`、地址。
fn redact_assignment(token: &str) -> String {
    let placeholder = crate::secrets::REDACTED_PLACEHOLDER;
    let scheme = token.find("://");
    // 整段以鉴权方案或密钥前缀开头、后面才是地址的，不当地址看。
    if scheme.is_some_and(|at| crate::secrets::looks_like_secret("", &token[..at])) {
        return placeholder.to_owned();
    }
    // 左边带冒号或空白的不是键名（多半是请求头，值里的 `=` 不能拿来切）。
    let pair = token.split_once('=').filter(|(lhs, rhs)| {
        !rhs.trim().is_empty() && !lhs.contains(|c: char| c == ':' || c.is_whitespace())
    });
    if let Some((lhs, _)) = pair
        && is_secret_flag(&format!("--{}", lhs.trim_start_matches('-')))
    {
        return format!("{lhs}={placeholder}");
    }
    // 「名: 值」的请求头，冒号后面整段换掉。`://` 的冒号不算。
    if let Some(colon) = token.find(':')
        && !token[colon..].starts_with("://")
    {
        let (head, value) = (&token[..colon], &token[colon + 1..]);
        let name = head.rsplit('=').next().unwrap_or(head);
        if crate::secrets::looks_like_header_secret(name.trim(), value.trim()) {
            return format!("{head}: {placeholder}");
        }
    }
    if scheme.is_some() {
        return redact_url(token);
    }
    if let Some((lhs, rhs)) = pair
        && (crate::secrets::looks_like_secret(lhs.trim_start_matches('-'), rhs)
            || crate::secrets::looks_like_arg_secret(token))
    {
        return format!("{lhs}={placeholder}");
    }
    if crate::secrets::looks_like_arg_secret(token) {
        return placeholder.to_owned();
    }
    redact_pairs(token)
}

/// 脱掉地址里的用户信息和带凭据的参数。识别口径见体检（`McpEntry::inline_secret_fields`）：
/// 那边认得出的，这里必须脱得掉。
fn redact_url(url: &str) -> String {
    // 一段里可能写了几个地址，每一个的用户信息都脱。
    let mut parts = url.split("://");
    let mut out = parts.next().unwrap_or_default().to_owned();
    for part in parts {
        out.push_str("://");
        match userinfo_end(part) {
            Some(at) => {
                out.push_str(crate::secrets::REDACTED_PLACEHOLDER);
                out.push_str(&part[at..]);
            }
            None => out.push_str(part),
        }
    }
    redact_pairs(&out)
}

/// `://` 后面这一段里，分隔用户信息和主机的 `@` 在哪里。
fn userinfo_end(part: &str) -> Option<usize> {
    let authority = &part[..part.find(['/', '?']).unwrap_or(part.len())];
    if let Some(at) = authority.rfind('@') {
        return Some(at);
    }
    // 口令里有没转义的 `/`、`?` 时，切出来的「主机」冒号后面不是端口号，往后找 `@`。
    let (_, port) = authority.rsplit_once(':')?;
    if authority.starts_with('[') || port.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    part.rfind('@')
}

/// 文本里每一处 `键=值`，值是凭据的换成占位。键往前数到分隔符为止；值到 `&`、`#` 为止，
/// 在地址的路径里到 `/`、`;`、`?`、`#` 为止。逐处查，嵌套的地址、逗号隔开的几段都走得到。
fn redact_pairs(text: &str) -> String {
    let mut out = String::new();
    let (mut copied, mut from) = (0, 0);
    while let Some(found) = text[from..].find('=') {
        let eq = from + found;
        from = eq + 1;
        let head = &text[..eq];
        let start = head
            .rfind(['/', '?', '#', '&', ';', ',', '|', '=', ' '])
            .map_or(0, |i| i + 1);
        let key = &text[start..eq];
        let in_path = head.contains("://") && !head.contains(['?', '#']);
        let ends: &[char] = if in_path {
            &['/', ';', '?', '#']
        } else {
            &['&', '#']
        };
        let end = text[from..].find(ends).map_or(text.len(), |i| from + i);
        let value = &text[from..end];
        if key.is_empty() || value.is_empty() {
            continue;
        }
        if is_secret_flag(&format!("--{key}"))
            || crate::secrets::looks_like_secret(key, value)
            || crate::secrets::looks_like_arg_secret(&text[start..end])
        {
            out.push_str(&text[copied..from]);
            out.push_str(crate::secrets::REDACTED_PLACEHOLDER);
            (copied, from) = (end, end);
        }
    }
    out.push_str(&text[copied..]);
    out
}

/// 带已知前缀的密钥，在哪儿都遮：路径段、片段、逗号后面。不是地址时不按 `/` 切，
/// 免得把本机路径里的目录名当成密钥。
fn redact_known_prefixes(text: &str) -> String {
    let address = text.contains("://");
    let separates =
        |c: char| c.is_whitespace() || "?#&;,=:@|\"'(){}<>".contains(c) || (address && c == '/');
    text.split_inclusive(separates)
        .map(|piece| {
            let body = piece.strip_suffix(separates).unwrap_or(piece);
            if crate::secrets::looks_like_secret("", body) {
                let tail = &piece[body.len()..];
                format!("{}{tail}", crate::secrets::REDACTED_PLACEHOLDER)
            } else {
                piece.to_owned()
            }
        })
        .collect()
}

fn mcp(
    scan: &Scan,
    adapter: &Adapter,
    global: &Collected,
    project: &Collected,
    project_root: &Path,
    items: &mut Vec<EffectiveItem>,
) {
    let tool = &adapter.tool.id;
    let tool_name = adapter.tool.name.as_str();
    let home = scan.home.as_path();
    let priority = &adapter.precedence.mcp;
    let mut by_name: BTreeMap<&str, Vec<&McpEntry>> = BTreeMap::new();
    for entry in project.mcp.iter().chain(global.mcp.iter()) {
        by_name.entry(entry.name.as_str()).or_default().push(entry);
    }
    let fields_merge = adapter.precedence.mcp_merge == MergeMode::Fields;
    let mut folded: Vec<McpEntry> = Vec::new();
    for (name, all) in by_name {
        // 工具不读的那份（例如未受信任项目的配置）单独出一行，不参与谁覆盖谁。
        let (mut entries, inactive): (Vec<&McpEntry>, Vec<&McpEntry>) =
            all.into_iter().partition(|e| e.inactive.is_none());
        // 按字段合并时，只写了停用字段的那条是开关，不是一个服务（按项目停用，7.4）：
        // 折到下面那份上，显示成它被停用，不另出一行。
        if fields_merge
            && entries.len() > 1
            && let Some(at) = entries.iter().position(|e| e.defines == ["enabled"])
        {
            let switch = entries.remove(at);
            folded.clear();
            folded.extend(entries.iter().map(|e| {
                let mut e = (*e).clone();
                if !switch.enabled {
                    e.enabled = false;
                    e.disabled_by = Some(display_path(&switch.file, home));
                }
                e
            }));
            entries = folded.iter().collect();
        }
        for entry in &inactive {
            let mut present = BTreeMap::new();
            present.insert(
                entry.scope,
                format!("{} · {}", display_path(&entry.file, home), entry.key),
            );
            items.push(EffectiveItem {
                id: mcp_id(entry),
                name: entry.name.clone(),
                kind: AssetKind::Mcp,
                version: Some(short_hash(&entry.hash.0)),
                scope: entry.scope,
                bundle: None,
                state: None,
                label: "不加载".to_owned(),
                resident: None,
                counted: false,
                location: format!("{} · {}", display_path(&entry.file, home), entry.key),
                link_target: None,
                source: None,
                has_scripts: entry.command.is_some(),
                members: Vec::new(),
                command: mcp_command(entry),
                declared: declarations(&present, None),
                reason: format!(
                    "{}。这一条不生效。",
                    entry.inactive.clone().unwrap_or_default()
                ),
                triggers: None,
                tool_usage: Vec::new(),
                files: Vec::new(),
                secrets: Vec::new(),
                recent: Vec::new(),
                drift: None,
                update: None,
                overridden_by: None,
                disable: None,
                rule_trigger: None,
                rule_globs: None,
                truncated: false,
                above_root: false,
                manual_only: false,
                lazy: entry.lazy_by_default,
                has_plaintext_secret: entry.has_plaintext_secret(),
                manual_secret_fields: entry.inline_secret_fields(),
                in_library: false,
                locked_commit: None,
                pin: None,
                track: None,
                secret_blocked: secret_block(entry, project_root),
            });
        }
        if entries.is_empty() {
            continue;
        }
        let scopes: BTreeSet<Scope> = entries.iter().map(|e| e.scope).collect();
        let win = if entries.len() > 1 {
            winner(priority, &scopes)
        } else {
            entries.first().map(|e| e.scope)
        };
        let mut present = BTreeMap::new();
        for entry in &entries {
            present
                .entry(entry.scope)
                .or_insert_with(|| format!("{} · {}", display_path(&entry.file, home), entry.key));
        }
        let calls = scan
            .usage
            .projects_using(tool, AssetKind::Mcp, name)
            .get(project_root)
            .copied()
            .unwrap_or(0);
        let tu = cross_tool_usage(scan, project_root, AssetKind::Mcp, &[name]);
        let winner_id = win.and_then(|w| entries.iter().find(|e| e.scope == w).map(|e| mcp_id(e)));
        // 按字段合并：从优先级最低的一层开始，逐层用写了的字段盖上去。
        let merged: Option<McpEntry> =
            (fields_merge && entries.len() > 1 && win.is_some()).then(|| {
                let mut ordered = entries.clone();
                ordered.sort_by_key(|e| {
                    std::cmp::Reverse(
                        priority
                            .iter()
                            .position(|s| *s == e.scope)
                            .unwrap_or(usize::MAX),
                    )
                });
                let mut merged = ordered[0].clone();
                for layer in &ordered[1..] {
                    for field in &layer.defines {
                        match *field {
                            "command" => merged.command.clone_from(&layer.command),
                            "args" => merged.args.clone_from(&layer.args),
                            "env" => merged.env.clone_from(&layer.env),
                            "url" => merged.url.clone_from(&layer.url),
                            "enabled" => merged.enabled = layer.enabled,
                            _ => {}
                        }
                    }
                }
                merged
            });
        for entry in &entries {
            let overridden = entries.len() > 1 && win.is_some() && Some(entry.scope) != win;
            let is_winner = merged.is_some() && Some(entry.scope) == win;
            let effective = match (&merged, is_winner) {
                (Some(m), true) => m,
                _ => *entry,
            };
            let secret = entry.has_plaintext_secret();
            let manual = entry.inline_secret_fields();
            let (state, label, mut reason) = if overridden && fields_merge {
                let w = win.unwrap_or(Scope::Global);
                (
                    Some(AssetState::Overridden),
                    format!("字段被{}层覆盖", scope_name(w)),
                    format!(
                        "{tool_name} 遇到同名 MCP 服务时{}，并按字段合并：{}层写了的字段盖过这一层，没写的沿用这一层。实际启动的是合并后的那一条。",
                        priority_text(priority),
                        scope_name(w)
                    ),
                )
            } else if overridden {
                let w = win.unwrap_or(Scope::Global);
                (
                    Some(AssetState::Overridden),
                    format!("被{}层同名项覆盖", scope_name(w)),
                    format!(
                        "{tool_name} 遇到同名 MCP 服务时{}，整条取用，字段不合并。这一条不生效。",
                        priority_text(priority)
                    ),
                )
            } else if !effective.enabled {
                let reason = match &effective.disabled_by {
                    Some(by) => format!("{by} 里把它在本项目停用了，{tool_name} 不会启动它。"),
                    None => "配置里把它标成了停用，工具不会启动它。".to_owned(),
                };
                (None, "已停用".to_owned(), reason)
            } else {
                let label = if secret {
                    "配置里有明文密钥".to_owned()
                } else if !manual.is_empty() {
                    "参数或地址里有明文凭据".to_owned()
                } else if calls > 0 {
                    format!("近 30 天调用 {calls} 次")
                } else if entry.lazy_by_default {
                    "默认按需加载".to_owned()
                } else if !crate::global::has_usage(scan, tool) {
                    NO_USAGE_DATA.to_owned()
                } else {
                    "本项目从未调用".to_owned()
                };
                let merge_note = if is_winner {
                    "它和同名的其他层按字段合并，下面的命令是合并后的结果。"
                } else {
                    ""
                };
                let lazy_note = if entry.lazy_by_default {
                    if entry.eager_tools.is_empty() {
                        format!(
                            "{tool_name} 默认按需加载 MCP 工具定义，常驻开销较轻；工具数量需连接服务后才知，不估算常驻。"
                        )
                    } else {
                        format!(
                            "{tool_name} 默认按需加载 MCP 工具定义，仅标记提前加载的工具（{}）会每轮占上下文。",
                            entry.eager_tools.join("、")
                        )
                    }
                } else {
                    "工具定义要启动服务才读得到，不估算它的常驻。".to_owned()
                };
                (
                    None,
                    label,
                    format!(
                        "{tool_name} 在{}层的 {} 里读到它。{merge_note}{lazy_note}",
                        scope_name(entry.scope),
                        display_path(&entry.file, home)
                    ),
                )
            };
            if !manual.is_empty() {
                reason.push_str(
                    "启动参数或地址里直接写了凭据，不能自动迁移，请手动改成环境变量引用。",
                );
            }
            items.push(EffectiveItem {
                overridden_by: if overridden { winner_id.clone() } else { None },
                disable: None,
                id: mcp_id(entry),
                name: entry.name.clone(),
                kind: AssetKind::Mcp,
                version: Some(short_hash(&entry.hash.0)),
                scope: entry.scope,
                bundle: None,
                state,
                label,
                resident: None,
                counted: !overridden && effective.enabled,
                location: format!("{} · {}", display_path(&entry.file, home), entry.key),
                link_target: None,
                source: None,
                has_scripts: entry.command.is_some(),
                members: Vec::new(),
                command: mcp_command(effective),
                declared: declarations(&present, win),
                reason,
                triggers: Some(calls),
                tool_usage: tu.clone(),
                files: Vec::new(),
                secrets: Vec::new(),
                recent: Vec::new(),
                drift: None,
                update: None,
                rule_trigger: None,
                rule_globs: None,
                truncated: false,
                above_root: false,
                manual_only: false,
                lazy: entry.lazy_by_default,
                has_plaintext_secret: secret,
                manual_secret_fields: manual,
                in_library: false,
                locked_commit: None,
                pin: None,
                track: None,
                secret_blocked: secret_block(entry, project_root),
            });
        }
    }
}

pub(crate) fn mcp_id(entry: &McpEntry) -> String {
    format!(
        "mcp:{}:{}:{}",
        entry.name,
        entry.file.display(),
        kind_key(AssetKind::Mcp)
    )
}

/// 解释一项资产。在生效上下文里按名称找，组里的成员也算。
pub fn explain(context: &EffectiveContext, tool_name: &str, asset: &str) -> Option<Explanation> {
    let item = context
        .items
        .iter()
        .filter(|i| i.name == asset || i.members.iter().any(|m| m == asset))
        .min_by_key(|i| i.state == Some(AssetState::Overridden))?;
    Some(Explanation {
        tool: context.tool.clone(),
        tool_name: tool_name.to_owned(),
        name: asset.to_owned(),
        kind: item.kind,
        state: item.state,
        label: item.label.clone(),
        effective_scope: item.scope,
        declared: item.declared.clone(),
        reason: item.reason.clone(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::ContentHash;
    use std::path::PathBuf;

    fn sample_mcp(command: Option<&str>, args: &[&str], url: Option<&str>) -> McpEntry {
        McpEntry {
            tool: ToolId::from(ToolId::ANTIGRAVITY),
            scope: Scope::Project,
            name: "demo".to_owned(),
            file: PathBuf::from("/tmp/mcp_config.json"),
            key: "mcpServers.demo".to_owned(),
            command: command.map(str::to_owned),
            args: args.iter().map(|s| (*s).to_owned()).collect(),
            env: Vec::new(),
            headers: Vec::new(),
            oauth_client_secret: None,
            url: url.map(str::to_owned),
            enabled: true,
            disabled_by: None,
            defines: Vec::new(),
            inactive: None,
            eager_tools: Vec::new(),
            lazy_by_default: true,
            hash: ContentHash(String::new()),
            project: None,
        }
    }

    #[test]
    fn n14_mcp_command_redacts_cli_secrets_and_url_credentials() {
        // 正常命令与 URL 原样保留。
        assert_eq!(
            mcp_command(&sample_mcp(
                Some("npx"),
                &["-y", "@playwright/mcp@1.0.0"],
                None
            ))
            .as_deref(),
            Some("npx -y @playwright/mcp@1.0.0")
        );
        assert_eq!(
            mcp_command(&sample_mcp(None, &[], Some("https://api.example.com/mcp/"))).as_deref(),
            Some("https://api.example.com/mcp/")
        );

        // 内嵌 CLI 凭据与 URL 凭据必须打码。
        let cli_secret = mcp_command(&sample_mcp(
            Some("node"),
            &[
                "srv.js",
                "--token=sk-secret-value-123456",
                "--api-key",
                "ghp_abcdef1234567890",
            ],
            None,
        ))
        .unwrap();
        assert!(
            !cli_secret.contains("sk-secret-value-123456"),
            "{cli_secret}"
        );
        assert!(!cli_secret.contains("ghp_abcdef1234567890"), "{cli_secret}");
        assert!(cli_secret.contains("--token=[REDACTED]"), "{cli_secret}");
        assert!(cli_secret.contains("--api-key [REDACTED]"), "{cli_secret}");

        let url_secret = mcp_command(&sample_mcp(
            None,
            &[],
            Some(
                "https://user:supersecret123@api.example.com/mcp?api_key=sk-secret-1234567890&v=1",
            ),
        ))
        .unwrap();
        assert!(!url_secret.contains("supersecret123"), "{url_secret}");
        assert!(!url_secret.contains("sk-secret-1234567890"), "{url_secret}");
        assert_eq!(
            url_secret,
            "https://[REDACTED]@api.example.com/mcp?api_key=[REDACTED]&v=1"
        );
    }

    /// 体检认得出的地址凭据，展示时一定脱得掉：两边用同一组样例互相核对。
    #[test]
    fn every_url_secret_the_checkup_finds_is_redacted() {
        const VALUE: &str = "fake-value-7731";
        let found = [
            format!("postgres://db.internal/app?sslmode=require&password={VALUE}"),
            format!("wss://mcp.example.com/sse?v=1&api_key={VALUE}"),
            format!("--url=https://mcp.example.com/sse?v=1&api_key={VALUE}"),
            format!("--database=postgres://user:{VALUE}@db/app"),
            format!("DATABASE_URL=postgres://user:{VALUE}@db/app"),
            format!("redis://:{VALUE}@host:6379/0"),
            format!("mongodb+srv://user:{VALUE}@cluster/db?retryWrites=true"),
            format!("url=amqp://{VALUE}@host"),
            format!("--webhook-secret=https://hooks.example.com/{VALUE}"),
            format!("https://host#access_token={VALUE}"),
            format!("https://host/app/#/callback?v=1&token={VALUE}"),
            format!("https://host/path;token={VALUE}"),
            format!("https://host/token={VALUE}/x"),
            format!("https://host/p?redirect=Authorization:Bearer {VALUE}"),
            format!("redis://u:{VALUE}@one,redis://u:{VALUE}@two"),
            format!("https://host/p?next=https://u:{VALUE}@other/"),
            format!("Bearer https://{VALUE}"),
        ];
        for arg in &found {
            let entry = sample_mcp(Some("npx"), &["server", arg], None);
            assert!(
                !entry.inline_secret_fields().is_empty(),
                "样例没被认出来：{arg}"
            );
            let shown = mcp_command(&entry).unwrap();
            assert!(!shown.contains(VALUE), "没脱掉：{shown}");
            // 同样的地址写在 `url` 字段里。
            if arg.find("://") < arg.find('=').or(Some(usize::MAX)) && !arg.starts_with("Bearer") {
                let entry = sample_mcp(None, &[], Some(arg));
                let shown = mcp_command(&entry).unwrap();
                assert!(!shown.contains(VALUE), "url 没脱掉：{shown}");
            }
        }
        // 体检认不出、展示时照样脱掉的。
        for arg in [
            format!("--endpoint=ws://host/sse#access_token={VALUE}"),
            format!("Referer: https://u:{VALUE}@host/"),
            format!("X-Api-Key: https://host/{VALUE}"),
            format!("ssh://{VALUE}@host/repo.git"),
        ] {
            let shown = mcp_command(&sample_mcp(Some("npx"), &[&arg], None)).unwrap();
            assert!(!shown.contains(VALUE), "没脱掉：{shown}");
        }
        // 没有凭据的地址原样显示。
        for arg in [
            "postgres://db.internal/app?sslmode=require",
            "--url=https://mcp.example.com/sse?v=1",
            "https://api.example.com:8443/mcp/#section",
            "file:///Users/me/notes?mode=ro",
        ] {
            let shown = mcp_command(&sample_mcp(Some("npx"), &[arg], None)).unwrap();
            assert_eq!(shown, format!("npx {arg}"));
        }
    }

    #[test]
    fn global_same_source_skills_render_independently_never_grouped() {
        let base = std::env::temp_dir().join(format!(
            "fangcun-resolver-lark-independent-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&base);
        let home = base.join("home");
        let proj = home.join("demo");
        std::fs::create_dir_all(&proj).unwrap();

        let lark_names = ["lark-base", "lark-calendar", "lark-doc", "lark-im"];
        let skills_root = home.join(".agents/skills");
        for name in lark_names {
            let dir = skills_root.join(name);
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(
                dir.join("SKILL.md"),
                format!("---\nname: {name}\ndescription: Feishu {name} integration.\n---\nbody\n"),
            )
            .unwrap();
        }
        // 写入同一来源的 skills-lock.json，此前会触发 group_global_skills 折叠成 `lark-*`。
        let lock_skills: BTreeMap<&str, serde_json::Value> = lark_names
            .iter()
            .map(|n| (*n, serde_json::json!({ "source": "larksuite/cli" })))
            .collect();
        std::fs::write(
            home.join(".agents/.skill-lock.json"),
            serde_json::to_string_pretty(&serde_json::json!({
                "version": 3,
                "skills": lock_skills,
            }))
            .unwrap(),
        )
        .unwrap();

        let adapters = crate::adapter::AdapterRegistry::builtin().unwrap();
        let options = crate::scanner::ScanOptions {
            project_roots: vec![proj.clone()],
        };
        let scan = crate::scanner::scan(&adapters, &home, &options);
        let agy = adapters.get(&ToolId::from(ToolId::ANTIGRAVITY)).unwrap();
        let empty = Collected::default();
        let project_collected = scan
            .project_items
            .get(&proj)
            .and_then(|m| m.get(&agy.tool.id))
            .unwrap_or(&empty);
        let mut ctx = effective_context(&scan, agy, project_collected, &proj);
        attach_disable(&mut ctx, agy, &crate::manifest::DisableSection::default());

        let skill_items: Vec<&EffectiveItem> = ctx
            .items
            .iter()
            .filter(|i| i.kind == AssetKind::Skill && i.scope == Scope::Global)
            .collect();
        for expected in lark_names {
            let item = skill_items
                .iter()
                .find(|i| i.name == expected)
                .unwrap_or_else(|| panic!("应独立呈现全局 skill `{expected}`"));
            assert!(
                !item.id.starts_with("skill-group:"),
                "不应生成折叠组 ID：{}",
                item.id
            );
            assert!(
                item.members.is_empty(),
                "独立全局 skill 不应包含折叠成员：{:?}",
                item.members
            );
            assert_eq!(item.source.as_deref(), Some("larksuite/cli"));
            assert!(item.resident.is_some_and(|r| r.0 > 0));
            assert_eq!(item.triggers, Some(0));
            assert!(!item.tool_usage.is_empty());
            let disable = item
                .disable
                .as_ref()
                .expect("全局 skill 应带独立按项目停用选项");
            assert_eq!(disable.names, vec![expected.to_owned()]);
        }
        assert!(
            ctx.items
                .iter()
                .all(|i| !i.id.starts_with("skill-group:") && !i.name.contains("等 ")),
            "工作台不应出现任何折叠合并后的 skill 行：{:?}",
            ctx.items.iter().map(|i| &i.name).collect::<Vec<_>>()
        );

        let _ = std::fs::remove_dir_all(&base);
    }
}
