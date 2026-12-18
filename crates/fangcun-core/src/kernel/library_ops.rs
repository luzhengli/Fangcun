//! 资产库与收编一批的用例（批 6）：收编（含 MCP 入库，M1-20）、从全局移除（M1-34、M1-02）、
//! `fangcun add` 与搜索（M1-22）、体检的处理进度（M1-28）。

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::Kernel;
use crate::global::{GlobalItemRef, GlobalOverview, GlobalStatus};
use crate::journal::RecordKind;
use crate::library::Library;
use crate::library::mcp::McpSpec;
use crate::library::source::Source;
use crate::manifest::{McpDecl, SkillDecl};
use crate::materializer::secret_migrate::{SecretFindingItem, SecretRefOverride};
use crate::materializer::{ChangePlan, PlanBuilder, SnapshotScope};
use crate::model::{AssetKind, ContentHash, PlanNote, Scope, SourceRef, ToolId};
use crate::scanner::fsutil::display_path;
use crate::scanner::{CheckupReport, McpEntry, SkillCopy};
use crate::{Error, Result};

/// 搜索结果从哪来。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "kebab-case")]
#[ts(export)]
pub enum HitOrigin {
    /// 本机资产库。
    Library,
    /// 公开市场 skills.sh（F2）。
    Market,
}

/// 命令面板 `⌘K`、`fangcun add` 的一条搜索结果（6.9、M1-22）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct AssetHit {
    pub name: String,
    pub kind: AssetKind,
    /// 清单里的来源写法。资产库里来源未知的为空，这样的项加不进清单（F1）。
    pub source: Option<String>,
    pub origin: HitOrigin,
    /// 交给 `plan_add` 的写法，例如 `tdd` 或 `mattpocock/skills@tdd`。来源未知的为空。
    pub add: Option<String>,
    /// skills.sh 统计的安装次数。资产库里的为空。
    pub installs: Option<u32>,
}

/// 全局备份并移出的作用范围（§6.1 #9）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "kebab-case", tag = "type")]
#[ts(export)]
pub enum GlobalRemoveScope {
    SingleTool { tool: ToolId },
    AllFullTools,
}

/// 本机已登记的本地来源条目（§6.1 #11）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct LocalSourceInfo {
    pub name: String,
    /// 展示路径（`~/` 缩写）。
    pub path: String,
    pub exists: bool,
}

/// 新增自定义 MCP 的参数（§6.1 #15，严守规则 9：绝不接受明文密钥）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct CustomMcpInput {
    pub name: String,
    pub command: String,
    #[serde(default)]
    pub args: Vec<String>,
    /// 仅允许非敏感值或 `secret:<name>` 引用；任何疑似明文密钥一律拒绝。
    #[serde(default)]
    pub env: BTreeMap<String, String>,
}

/// `fangcun add` 解析出来要加的一项。
enum Addition {
    Skill(String, SkillDecl),
    Mcp(String, McpDecl),
}

impl Kernel {
    // ───────────── 收编（F1、M1-12、M1-20） ─────────────

    /// `fangcun adopt <资产>`：收编进资产库（默认扫描全局层与全部项目）。
    pub fn plan_adopt(&self, asset: &str) -> Result<ChangePlan> {
        self.plan_adopt_with_scope(asset, false)
    }

    /// 收编进资产库。`global_only = true` 时只备份并替换全局层单份副本，绝不动其他项目（R2-1）。
    pub fn plan_adopt_with_scope(&self, asset: &str, global_only: bool) -> Result<ChangePlan> {
        let builder = self.adopt_builder(asset, global_only)?;
        Ok(self.issue(builder))
    }

    fn adopt_builder(&self, asset: &str, global_only: bool) -> Result<PlanBuilder> {
        self.require_write("adopt")?;
        let scan = self.scan();
        let (copies, entries) = named_copies(&scan, asset, global_only);
        let library = Library::open(&self.home)?;
        let mut builder = PlanBuilder::new(String::new(), RecordKind::Adopt, SnapshotScope::Global)
            .command(format!("fangcun adopt {asset}"));
        if copies.is_empty() && !entries.is_empty() {
            crate::materializer::adopt::plan_mcp(
                &crate::materializer::adopt::McpAdoptInput {
                    name: asset,
                    entries,
                    user_home: &self.user_home,
                    library: &library,
                    secrets: self.secrets.as_ref(),
                    global_only,
                },
                &mut builder,
            )?;
            return Ok(builder);
        }
        let scope = self.write_scope()?;
        crate::materializer::adopt::plan(
            &crate::materializer::adopt::AdoptInput {
                name: asset,
                copies,
                home: &self.home,
                user_home: &self.user_home,
                scope: &scope,
                library: &library,
                global_only,
            },
            &mut builder,
        )?;
        if !entries.is_empty() {
            builder.note(PlanNote::info(format!(
                "还有叫 {asset} 的 MCP 服务，这次只收录 skill"
            )));
        }
        Ok(builder)
    }

    // ───────────── 体检与明文密钥迁移（6.2、M1-26、§6.1 #13） ─────────────

    /// 「重复」体检项只在至少有一份能收录时才亮一键按钮：全是指向本地目录的软链、
    /// 或都在未登记项目里的，收录必然失败，改为说明原因并导到资产库查看。
    pub(super) fn settle_duplicates(
        &self,
        scan: &crate::scanner::Scan,
        report: &mut CheckupReport,
    ) {
        let Ok(scope) = self.write_scope() else {
            return;
        };
        let Ok(library) = Library::open(&self.home) else {
            return;
        };
        let objects = library.objects_dir();
        for finding in &mut report.findings {
            let Some(asset) = finding.id.strip_prefix("duplicate:") else {
                continue;
            };
            if asset == "repos" || !finding.ready {
                continue;
            }
            let (copies, _) = named_copies(scan, asset, false);
            let Ok(triage) = crate::materializer::adopt::triage(
                &copies,
                &objects,
                &scope,
                &self.user_home,
                false,
            ) else {
                continue;
            };
            if !triage.places.is_empty() {
                continue;
            }
            finding.ready = false;
            finding.intro = triage.why_nothing_brief();
            finding.action = "去资产库查看 →".to_owned();
            finding.foot = "不写文件。".to_owned();
        }
    }

    /// 体检报告的一键动作（6.2、M1-26、§6.1 #13）：支持 `duplicate:*` 与 `secret:*`。
    pub fn plan_finding(&self, finding_id: &str) -> Result<ChangePlan> {
        self.require_write("finding")?;
        if !crate::scanner::finding_ready(finding_id) && !finding_id.starts_with("secret:") {
            return Err(Error::NotImplemented("kernel::plan_finding"));
        }
        let mut builder = match finding_id.split_once(':') {
            Some(("duplicate", asset)) if asset != "repos" => self.adopt_builder(asset, false)?,
            Some(("secret", _)) => self.secret_migrate_builder(finding_id, &[])?,
            _ => return Err(Error::NotImplemented("kernel::plan_finding")),
        };
        builder.finding(finding_id);
        Ok(self.issue(builder))
    }

    /// 只读查询明文密钥体检项的元数据与钥匙串碰撞状态（§6.1 #13，绝不返回明文值！）。
    pub fn secret_finding_status(&self, finding_id: &str) -> Result<Vec<SecretFindingItem>> {
        let scan = self.scan();
        let registered = crate::registry::load(&self.home)?;
        crate::materializer::secret_migrate::inspect_status(
            &scan,
            &self.adapters,
            &registered,
            self.secrets.as_ref(),
            &self.user_home,
            finding_id,
        )
    }

    /// 明文密钥一键迁移（支持自定义引用名解决钥匙串碰撞 + 未接入项目原子接入，§6.1 #13）。
    pub fn plan_secret_migrate(
        &self,
        finding_id: &str,
        overrides: &[SecretRefOverride],
    ) -> Result<ChangePlan> {
        self.require_write("secret_migrate")?;
        let mut builder = self.secret_migrate_builder(finding_id, overrides)?;
        builder.finding(finding_id);
        Ok(self.issue(builder))
    }

    fn secret_migrate_builder(
        &self,
        finding_id: &str,
        overrides: &[SecretRefOverride],
    ) -> Result<PlanBuilder> {
        self.require_write("secret_migrate")?;
        let scan = self.scan();
        let registered = crate::registry::load(&self.home)?;
        let mut builder = PlanBuilder::new(String::new(), RecordKind::Sync, SnapshotScope::Global)
            .command("fangcun secret migrate");
        crate::materializer::secret_migrate::plan(
            &crate::materializer::secret_migrate::MigrateInput {
                finding_id,
                overrides,
                scan: &scan,
                adapters: &self.adapters,
                registered: &registered,
                home: &self.home,
                user_home: &self.user_home,
                secrets: self.secrets.as_ref(),
            },
            &mut builder,
        )?;
        Ok(builder)
    }

    /// 给报告标上处理进度：这次扫描之后体检一键动作留下、没回滚的记录（M1-28）。
    pub(super) fn with_progress(&self, mut report: CheckupReport) -> CheckupReport {
        // 读不了活动记录时照常给报告，只是没有进度。
        if let Ok(snapshot) = self.journal.read_snapshot() {
            crate::scanner::mark_handled(&mut report, &snapshot.records);
        }
        report
    }

    // ───────────── 全局（6.6、M1-34、§6.1 #9/#10） ─────────────

    /// 全局页每一行标上「已收编」：从全局移除只对这样的行开放（7.5）。
    /// QA-05 #5：已收录的未知来源行不再误显「未收录 · 先收录到资产库」。
    pub(super) fn mark_in_library(&self, overview: &mut GlobalOverview) {
        let Ok(library) = Library::open(&self.home) else {
            return;
        };
        let scan = self.scan();
        let Some(global) = scan.global.get(&overview.tool) else {
            return;
        };
        let total = usize::try_from(overview.project_total).unwrap_or(0);
        for row in &mut overview.rows {
            row.in_library = match row.kind {
                AssetKind::Skill => {
                    let copies: Vec<&SkillCopy> = global
                        .skills
                        .iter()
                        .filter(|s| s.scope == Scope::Global && row.members.contains(&s.name))
                        .collect();
                    !copies.is_empty()
                        && copies
                            .iter()
                            .all(|c| library.locate(&c.hash).ok().flatten().is_some())
                }
                AssetKind::Mcp => {
                    let matching: Vec<&McpEntry> = global
                        .mcp
                        .iter()
                        .filter(|m| m.scope == Scope::Global && row.members.contains(&m.name))
                        .collect();
                    !matching.is_empty() && matching.iter().all(|m| mcp_in_library(&library, m))
                }
                AssetKind::Instruction => false,
            };
            if row.in_library && row.status == GlobalStatus::UnknownSource {
                let used = usize::try_from(row.used_by.unwrap_or(0)).unwrap_or(0);
                row.status = crate::global::status_for(used, total);
                row.advice = match row.status {
                    GlobalStatus::NeverUsed => {
                        "已纳入本机技能库，近 30 天没有项目触发。可安全从全局移除。".to_owned()
                    }
                    GlobalStatus::SuggestBundle => {
                        "已纳入本机技能库，仅有少数项目用到，可考虑下沉到在用项目。".to_owned()
                    }
                    _ => format!("已纳入本机技能库，{used} / {total} 个项目用到，可留在全局。"),
                };
                row.actions = match row.status {
                    GlobalStatus::NeverUsed => vec!["从全局移除…".to_owned()],
                    _ => Vec::new(),
                };
            }
        }
        // 重新汇总受状态更新影响的筛选计数。
        let mut rarely_used = 0u32;
        let mut never_used = 0u32;
        for row in &overview.rows {
            match row.status {
                GlobalStatus::SuggestBundle => rarely_used += row.count,
                GlobalStatus::NeverUsed
                | GlobalStatus::Overridden
                | GlobalStatus::SameNameConflict => never_used += row.count,
                _ => {}
            }
        }
        overview.rarely_used = rarely_used;
        overview.never_used = never_used;
    }

    /// 全局页、检查器被覆盖块与同名冲突的「从全局移除…」，`fangcun remove <资产> --global`
    /// （6.6、6.3、M1-34、M1-02）。
    pub fn plan_remove_global(
        &self,
        tool: Option<&ToolId>,
        items: &[GlobalItemRef],
    ) -> Result<ChangePlan> {
        self.require_write("remove")?;
        let scan = self.scan();
        let tools = match tool {
            Some(tool) => vec![self.adapter(tool)?],
            None => scan
                .tools
                .iter()
                .filter_map(|t| self.adapters.get(t))
                .collect(),
        };
        let library = Library::open(&self.home)?;
        let scope = self.write_scope()?;
        let names: Vec<&str> = items.iter().map(|i| i.name.as_str()).collect();
        let mut command = format!("fangcun remove {} --global", names.join(" "));
        if let Some(tool) = tool {
            command.push_str(&format!(" --tool {}", tool.as_str()));
        }
        let mut builder = PlanBuilder::new(String::new(), RecordKind::Sync, SnapshotScope::Global)
            .command(command);
        let empty_pending = BTreeSet::new();
        crate::materializer::global_remove::plan(
            &crate::materializer::global_remove::RemoveInput {
                tools,
                adapters: &self.adapters,
                items,
                scan: &scan,
                home: &self.home,
                user_home: &self.user_home,
                scope: &scope,
                library: &library,
                secrets: self.secrets.as_ref(),
                moved_to: &[],
                pending_adopted: &empty_pending,
            },
            &mut builder,
        )?;
        Ok(self.issue(builder))
    }

    /// 原子组合命令：先仅备份全局单份进技能库（不动任何其他项目），再同笔从全局移除（§6.1 #9）。
    /// 自动携带护栏 D 共享目录（`~/.agents/skills/`）跨工具警告与外部软链断链提示，拒绝内置技能与远程 URL MCP。
    pub fn plan_adopt_and_remove_global(
        &self,
        remove_scope: GlobalRemoveScope,
        items: &[GlobalItemRef],
    ) -> Result<ChangePlan> {
        self.require_write("adopt_and_remove_global")?;
        if items.is_empty() {
            return Err(Error::NotFound("要备份并移出全局的项".to_owned()));
        }
        let scan = self.scan();
        let tools: Vec<&crate::adapter::Adapter> = match &remove_scope {
            GlobalRemoveScope::SingleTool { tool } => vec![self.adapter(tool)?],
            GlobalRemoveScope::AllFullTools => scan
                .tools
                .iter()
                .filter_map(|t| self.adapters.get(t))
                .collect(),
        };
        let library = Library::open(&self.home)?;
        let write_scope = self.write_scope()?;
        let names_cmd: Vec<&str> = items.iter().map(|i| i.name.as_str()).collect();
        let mut builder = PlanBuilder::new(String::new(), RecordKind::Sync, SnapshotScope::Global)
            .command(format!("fangcun remove {} --global", names_cmd.join(" ")));

        let mut pending_adopted: BTreeSet<ContentHash> = BTreeSet::new();
        let mut backed_up_names: BTreeSet<String> = BTreeSet::new();

        for item in items {
            let mut skill_copies: BTreeMap<String, Vec<&SkillCopy>> = BTreeMap::new();
            let mut mcp_entries: BTreeMap<String, Vec<&McpEntry>> = BTreeMap::new();
            for adapter in &tools {
                let Some(global) = scan.global.get(&adapter.tool.id) else {
                    continue;
                };
                if item.kind.is_none_or(|k| k == AssetKind::Skill) {
                    for copy in global
                        .skills
                        .iter()
                        .filter(|s| s.scope == Scope::Global)
                        .filter(|s| crate::manifest::glob(&item.name, &s.name))
                    {
                        if copy
                            .source
                            .as_deref()
                            .is_some_and(|s| s.starts_with("builtin:"))
                        {
                            continue;
                        }
                        skill_copies
                            .entry(copy.name.clone())
                            .or_default()
                            .push(copy);
                    }
                }
                if item.kind.is_none_or(|k| k == AssetKind::Mcp) {
                    for entry in global
                        .mcp
                        .iter()
                        .filter(|m| m.scope == Scope::Global)
                        .filter(|m| crate::manifest::glob(&item.name, &m.name))
                    {
                        mcp_entries
                            .entry(entry.name.clone())
                            .or_default()
                            .push(entry);
                    }
                }
            }
            for (name, copies) in skill_copies {
                let hashes = crate::materializer::adopt::defer_global_skill_backup(
                    &name,
                    &copies,
                    &library,
                    &mut builder,
                )?;
                if !hashes.is_empty() {
                    backed_up_names.insert(name);
                    pending_adopted.extend(hashes);
                }
            }
            for (name, entries) in mcp_entries {
                if entries.iter().all(|e| e.command.is_none()) {
                    return Err(Error::Blocked(format!(
                        "{name} 是远程地址型 MCP，暂不支持备份进本机技能库，请直接管理其全局配置"
                    )));
                }
                let needs_backup = entries.iter().any(|e| !mcp_in_library(&library, e));
                if needs_backup {
                    for entry in &entries {
                        if let Some(cmd) = &entry.command {
                            let (spec, _) =
                                McpSpec::from_config(&name, cmd, &entry.args, &entry.env);
                            pending_adopted.insert(spec.hash()?);
                        }
                    }
                    crate::materializer::adopt::plan_mcp(
                        &crate::materializer::adopt::McpAdoptInput {
                            name: &name,
                            entries,
                            user_home: &self.user_home,
                            library: &library,
                            secrets: self.secrets.as_ref(),
                            global_only: true,
                        },
                        &mut builder,
                    )?;
                    backed_up_names.insert(name);
                }
            }
        }

        crate::materializer::global_remove::plan(
            &crate::materializer::global_remove::RemoveInput {
                tools,
                adapters: &self.adapters,
                items,
                scan: &scan,
                home: &self.home,
                user_home: &self.user_home,
                scope: &write_scope,
                library: &library,
                secrets: self.secrets.as_ref(),
                moved_to: &[],
                pending_adopted: &pending_adopted,
            },
            &mut builder,
        )?;
        if !backed_up_names.is_empty() {
            let count = backed_up_names.len();
            builder.set_title(if count == 1 {
                format!(
                    "备份并移出全局 {}",
                    backed_up_names.iter().next().cloned().unwrap_or_default()
                )
            } else {
                format!("备份并移出全局 {count} 项")
            });
        }
        Ok(self.issue(builder))
    }

    /// 全局页「下沉到在用项目…」（D-43、QA-16）：
    /// 接受资产数组 `assets`，保证加进目标项目的集合与移出全局层的集合严格 1:1 原子一致！
    pub fn plan_demote_global(&self, assets: &[String], targets: &[PathBuf]) -> Result<ChangePlan> {
        self.require_write("demote")?;
        let mut clean_assets: Vec<String> = Vec::new();
        for raw in assets {
            let trimmed = raw.trim();
            if !trimmed.is_empty() && !clean_assets.iter().any(|a| a == trimmed) {
                clean_assets.push(trimmed.to_owned());
            }
        }
        if clean_assets.is_empty() {
            return Err(Error::NotFound("要下沉的全局资产".to_owned()));
        }
        if targets.is_empty() {
            return Err(Error::NotFound(
                "要下沉到的目标项目（至少选择一个已登记项目）".to_owned(),
            ));
        }

        // 前置校验所有目标项目均已登记且具备清单与锁（结构化报错，明确列出未接入项目）。
        let registered = crate::registry::load(&self.home)?;
        let mut seen_targets = BTreeSet::new();
        let mut target_roots = Vec::new();
        let mut unregistered = Vec::new();
        for root in targets {
            let canon = crate::scanner::fsutil::canonical(root);
            if !seen_targets.insert(canon) {
                continue;
            }
            if !crate::registry::contains(&registered, root) {
                unregistered.push(display_path(root, &self.user_home));
            } else {
                target_roots.push(root.clone());
            }
        }
        if !unregistered.is_empty() {
            return Err(Error::Blocked(format!(
                "目标项目尚未接入管理，请先接入后再下沉：{}",
                unregistered.join("、")
            )));
        }
        let mut loaded_targets = Vec::with_capacity(target_roots.len());
        for root in &target_roots {
            loaded_targets.push(self.manifest_and_lock(root)?);
        }

        let scan = self.scan();
        let tools: Vec<&crate::adapter::Adapter> = scan
            .tools
            .iter()
            .filter_map(|t| self.adapters.get(t))
            .collect();
        let library = Library::open(&self.home)?;
        let scope = self.write_scope()?;

        // 展开通配并逐项校验每项资产在全局层的类型与来源，保证入项目 == 移出全局 1:1 严格一致。
        let mut expanded: Vec<(String, Option<AssetKind>, Option<SourceRef>)> = Vec::new();
        let mut seen_names = BTreeSet::new();
        for pattern in &clean_assets {
            let mut matched_any = false;
            for adapter in &tools {
                let Some(global) = scan.global.get(&adapter.tool.id) else {
                    continue;
                };
                for copy in global
                    .skills
                    .iter()
                    .filter(|s| s.scope == Scope::Global && crate::manifest::glob(pattern, &s.name))
                {
                    if copy
                        .source
                        .as_deref()
                        .is_some_and(|s| s.starts_with("builtin:"))
                    {
                        continue;
                    }
                    matched_any = true;
                    let fallback = copy.source.as_deref().and_then(|src| {
                        let candidate = if src.contains(':') {
                            SourceRef(src.to_owned())
                        } else if src.split('/').count() == 2 {
                            SourceRef(format!("github:{src}"))
                        } else {
                            SourceRef(src.to_owned())
                        };
                        Source::parse(&candidate).ok().map(|_| candidate)
                    });
                    if seen_names.insert((AssetKind::Skill, copy.name.clone())) {
                        expanded.push((copy.name.clone(), Some(AssetKind::Skill), fallback));
                    }
                }
                for entry in global
                    .mcp
                    .iter()
                    .filter(|m| m.scope == Scope::Global && crate::manifest::glob(pattern, &m.name))
                {
                    matched_any = true;
                    if seen_names.insert((AssetKind::Mcp, entry.name.clone())) {
                        expanded.push((entry.name.clone(), Some(AssetKind::Mcp), None));
                    }
                }
            }
            if !matched_any {
                return Err(Error::NotFound(format!("全局层里的 {pattern}")));
            }
        }

        let remove_items: Vec<GlobalItemRef> = expanded
            .iter()
            .map(|(name, kind, _)| GlobalItemRef {
                kind: *kind,
                name: name.clone(),
            })
            .collect();

        let mut command = format!("fangcun remove {} --global", clean_assets.join(" "));
        for root in &target_roots {
            command.push_str(&format!(" --move-to {}", root.display()));
        }
        let mut builder = PlanBuilder::new(String::new(), RecordKind::Sync, SnapshotScope::Global)
            .command(command);
        if let [(one, _, _)] = expanded.as_slice() {
            builder.subject(one.clone(), None);
        }

        // 1. 先规划全局移除：校验全部资产已收录（NotAdopted）、处理 MCP 明文密钥脱敏，并写入全局变更。
        let empty_pending = BTreeSet::new();
        crate::materializer::global_remove::plan(
            &crate::materializer::global_remove::RemoveInput {
                tools,
                adapters: &self.adapters,
                items: &remove_items,
                scan: &scan,
                home: &self.home,
                user_home: &self.user_home,
                scope: &scope,
                library: &library,
                secrets: self.secrets.as_ref(),
                moved_to: &target_roots,
                pending_adopted: &empty_pending,
            },
            &mut builder,
        )?;

        // 2. 前置解析全部资产对应的项目清单声明（若有未知来源的 skill，汇总报结构化错误）。
        let mut additions = Vec::with_capacity(expanded.len());
        let mut unknown_sources = Vec::new();
        for (name, kind, fallback) in &expanded {
            match self.resolve_demote_addition(&library, name, *kind, fallback.as_ref()) {
                Ok(add) => additions.push(add),
                Err(Error::Source(_)) => unknown_sources.push(name.clone()),
                Err(other) => return Err(other),
            }
        }
        if !unknown_sources.is_empty() {
            return Err(Error::Source(format!(
                "以下资产在技能库中尚未绑定来源，请先绑定来源后再下沉到项目：{}",
                unknown_sources.join("、")
            )));
        }

        // 3. 逐个目标项目一次性写入全部资产的清单、更新锁并同步（QA-02 干跑延迟入库）。
        let sources = self.sources_preview();
        let mut target_names = Vec::with_capacity(loaded_targets.len());
        for (mut project, lock) in loaded_targets {
            let project_name = crate::scanner::project_name(&project.root);
            target_names.push(project_name);
            self.add_many_into_project(
                &mut builder,
                &mut project,
                &lock,
                &additions,
                &library,
                &sources,
                true,
            )?;
        }
        builder.defer_ingests(sources.take_deferred());

        let asset_label = match expanded.as_slice() {
            [(one, _, _)] => one.clone(),
            [(first, _, _), ..] => format!("{first} 等 {} 项", expanded.len()),
            [] => String::new(),
        };
        let title = match target_names.as_slice() {
            [one] => format!("将 {asset_label} 从全局下沉到 {one}"),
            [a, b] => format!("将 {asset_label} 从全局下沉到 {a}、{b}"),
            [first, ..] => format!(
                "将 {asset_label} 从全局下沉到 {first} 等 {} 个项目",
                target_names.len()
            ),
            [] => format!("从全局下沉 {asset_label}"),
        };
        builder.set_title(title);
        builder.note(PlanNote::info(format!(
            "将 {} 项资产严格 1:1 写入 {} 的清单并同步，同时从全局层移除；每个范围各留一份快照，可一键整笔回滚",
            expanded.len(),
            target_names.join("、")
        )));
        Ok(self.issue(builder))
    }

    // ───────────── 本地来源与绑定来源（§6.1 #11） ─────────────

    /// 列出本机 `~/.fangcun/sources.toml` 里登记的本地来源。
    pub fn local_sources(&self) -> Result<Vec<LocalSourceInfo>> {
        let sources = self.sources();
        Ok(sources
            .list_local()?
            .into_iter()
            .map(|(name, dir)| LocalSourceInfo {
                name,
                exists: dir.is_dir(),
                path: display_path(&dir, &self.user_home),
            })
            .collect())
    }

    /// 登记一个本地技能仓库来源（§6.1 #11）：校验不是 `/`、`$HOME` 或系统/凭据敏感目录。
    pub fn add_local_source(&self, name: &str, dir: &Path) -> Result<LocalSourceInfo> {
        self.require_write("add_local_source")?;
        let name = name.trim();
        let canon = crate::library::source::Sources::validate_local_dir(dir, &self.user_home)?;
        let sources = self.sources();
        sources.remember_local(name, &canon)?;
        Ok(LocalSourceInfo {
            name: name.to_owned(),
            path: display_path(&canon, &self.user_home),
            exists: true,
        })
    }

    /// 为本机技能库中来源未知的资产绑定来源（`github:<owner>/<repo>` 或 `local:<name>`，§6.1 #11）。
    pub fn bind_asset_source(&self, asset: &str, kind: AssetKind, source: &str) -> Result<()> {
        self.require_write("bind_asset_source")?;
        let source_str = source.trim();
        let normalized = if source_str.contains(':') {
            source_str.to_owned()
        } else if source_str.split('/').count() == 2 {
            format!("github:{source_str}")
        } else {
            source_str.to_owned()
        };
        let source_ref = SourceRef(normalized);
        match Source::parse(&source_ref)? {
            Source::Local { name } => {
                // 确认该本地来源已登记在 sources.toml 中。
                let _ = self.sources().local_dir(&name)?;
            }
            Source::Github { .. } => {}
        }
        let library = Library::open(&self.home)?;
        library.bind_source(asset.trim(), kind, &source_ref)?;
        Ok(())
    }

    // ───────────── 加入清单与新增自定义 MCP（6.9、M1-22、§6.1 #15） ─────────────

    /// 命令面板 `⌘K` 的搜索：资产库里名字包含这个词的，`market` 为真时再搜 skills.sh（联网，
    /// 只发搜索词，F2）。资产库的在前。
    pub fn search_assets(&self, query: &str, market: bool) -> Result<Vec<AssetHit>> {
        let query = query.trim();
        let needle = query.to_lowercase();
        let mut hits: Vec<AssetHit> = Library::open(&self.home)?
            .entries()?
            .into_iter()
            .filter(|e| e.kind != AssetKind::Instruction)
            .filter(|e| needle.is_empty() || e.name.to_lowercase().contains(&needle))
            .map(|e| {
                let add = (e.source.is_some() || e.kind == AssetKind::Mcp).then(|| e.name.clone());
                AssetHit {
                    name: e.name,
                    kind: e.kind,
                    source: e.source.map(|s| s.0),
                    origin: HitOrigin::Library,
                    add,
                    installs: None,
                }
            })
            .collect();
        if market && !query.is_empty() {
            // B17：只读模式禁止发起联网市场搜索。
            self.require_write("search_assets(market)")?;
            for hit in crate::library::market::search(query)? {
                let short = hit.source.0.trim_start_matches("github:").to_owned();
                hits.push(AssetHit {
                    add: Some(format!("{short}@{}", hit.name)),
                    name: hit.name,
                    kind: AssetKind::Skill,
                    source: Some(hit.source.0),
                    origin: HitOrigin::Market,
                    installs: Some(u32::try_from(hit.installs).unwrap_or(u32::MAX)),
                });
            }
        }
        Ok(hits)
    }

    /// `fangcun add <资产>`、命令面板回车（6.9、M1-22、QA-02）：加进项目清单，更新锁并同步。
    /// 干跑只读/拉取 git 裸仓库缓存，绝不提前写入 `index.sqlite` 或 `library/objects`。
    pub fn plan_add(&self, project_root: &Path, asset: &str) -> Result<ChangePlan> {
        self.require_write("add")?;
        let (mut project, lock) = self.manifest_and_lock(project_root)?;
        let library = Library::open(&self.home)?;
        let addition = self.resolve_addition(&library, asset.trim())?;
        let name = match &addition {
            Addition::Skill(name, _) | Addition::Mcp(name, _) => name.clone(),
        };
        let project_name = crate::scanner::project_name(project_root);
        let mut builder = PlanBuilder::new(
            format!("把 {name} 加进 {project_name}"),
            RecordKind::Sync,
            SnapshotScope::Project(project_root.to_path_buf()),
        )
        .command(format!("fangcun add {asset}"));
        builder.subject(name.clone(), None);
        let declared = match &addition {
            Addition::Skill(..) => project.manifest.skills.contains_key(&name),
            Addition::Mcp(..) => project.manifest.mcp.contains_key(&name),
        };
        if declared {
            builder.set_title(format!("{name} 已在 {project_name} 的清单里"));
            return Ok(self.issue(builder));
        }

        let sources = self.sources_preview();
        self.add_many_into_project(
            &mut builder,
            &mut project,
            &lock,
            &[addition],
            &library,
            &sources,
            false,
        )?;
        builder.defer_ingests(sources.take_deferred());
        // 同步会把标题改成「同步 N 处变更」，这里改回来。
        builder.set_title(format!("把 {name} 加进 {project_name}"));
        Ok(self.issue(builder))
    }

    /// 新增自定义 MCP（§6.1 #15，严守规则 9 零明文）：
    /// 仅允许 `secret:<name>` 钥匙串引用或非敏感普通环境变量，任何疑似明文密钥直接报错拦截。
    pub fn plan_add_custom_mcp(
        &self,
        project_root: &Path,
        mcp: &CustomMcpInput,
    ) -> Result<ChangePlan> {
        self.require_write("add_custom_mcp")?;
        let name = mcp.name.trim();
        let command = mcp.command.trim();
        if name.is_empty() {
            return Err(Error::Parse {
                origin: "自定义 MCP".to_owned(),
                message: "MCP 服务名称不能为空".to_owned(),
            });
        }
        if !name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
            || name.starts_with(['.', '-'])
        {
            // B08：报错信息绝不回显原始输入，防止误贴入的明文凭据经错误消息泄露。
            return Err(Error::Parse {
                origin: "自定义 MCP".to_owned(),
                message: "MCP 服务名称不合规：只能包含字母、数字、-、_、.，且不能以 . 或 - 开头"
                    .to_owned(),
            });
        }
        if crate::secrets::looks_like_secret("name", name) {
            return Err(Error::Secret(
                "名称中不能包含明文密钥，请填写普通服务名称".to_owned(),
            ));
        }
        if command.is_empty() {
            return Err(Error::Parse {
                origin: "自定义 MCP".to_owned(),
                message: "启动命令不能为空".to_owned(),
            });
        }
        if crate::secrets::looks_like_secret("command", command)
            || crate::secrets::looks_like_arg_secret(command)
        {
            return Err(Error::Secret(
                "启动命令中检测到疑似明文密钥，已拦截。请改用 secret:<名称> 引用".to_owned(),
            ));
        }
        // B08：检查全部参数（含 `--token=...`、成对 `--token val`、`-H "Authorization: ..."` 与 URL 凭据）。
        if crate::secrets::args_contain_secret(&mcp.args) {
            return Err(Error::Secret(
                "启动参数中检测到疑似明文密钥，已拦截。请改用环境变量与 secret:<名称> 引用"
                    .to_owned(),
            ));
        }
        let mut clean_env = BTreeMap::new();
        for (var, val) in &mcp.env {
            let var = var.trim();
            let val = val.trim();
            if var.is_empty() {
                continue;
            }
            if let Some(secret_name) = crate::secrets::reference(val) {
                crate::secrets::check_name(secret_name)?;
                if crate::secrets::looks_like_secret("ref", secret_name) {
                    return Err(Error::Secret(
                        "密钥引用名不能填写密钥明文，请使用可读名称（如 github-token）".to_owned(),
                    ));
                }
                clean_env.insert(var.to_owned(), val.to_owned());
            } else if crate::secrets::is_secret_key_name(var)
                || crate::secrets::looks_like_secret(var, val)
                || crate::secrets::looks_like_arg_secret(val)
            {
                return Err(Error::Secret(format!(
                    "环境变量 {var} 疑似包含明文密钥或属于敏感键，严禁通过界面直接录入值。请填写 secret:<名称> 并在终端存入本机钥匙串"
                )));
            } else {
                clean_env.insert(var.to_owned(), val.to_owned());
            }
        }

        let (mut project, lock) = self.manifest_and_lock(project_root)?;
        let project_name = crate::scanner::project_name(project_root);
        let mut builder = PlanBuilder::new(
            format!("把自定义 MCP {name} 加进 {project_name}"),
            RecordKind::Sync,
            SnapshotScope::Project(project_root.to_path_buf()),
        )
        .command(format!("fangcun add mcp {name}"));
        builder.subject(name.to_owned(), None);
        if project.manifest.mcp.contains_key(name) {
            builder.set_title(format!("{name} 已在 {project_name} 的清单里"));
            return Ok(self.issue(builder));
        }

        let decl = McpDecl {
            command: command.to_owned(),
            args: mcp.args.clone(),
            env: clean_env,
        };
        let library = Library::open(&self.home)?;
        let sources = self.sources_preview();
        self.add_many_into_project(
            &mut builder,
            &mut project,
            &lock,
            &[Addition::Mcp(name.to_owned(), decl)],
            &library,
            &sources,
            false,
        )?;
        builder.defer_ingests(sources.take_deferred());
        builder.set_title(format!("把自定义 MCP {name} 加进 {project_name}"));
        Ok(self.issue(builder))
    }

    #[allow(clippy::too_many_arguments)]
    fn add_many_into_project(
        &self,
        builder: &mut PlanBuilder,
        project: &mut crate::manifest::Project,
        lock: &crate::manifest::Lock,
        additions: &[Addition],
        library: &Library,
        sources: &crate::library::source::Sources,
        skip_if_declared: bool,
    ) -> Result<()> {
        let project_root = project.root.clone();
        let file = project_root.join(crate::paths::MANIFEST_FILE);
        let original_text = builder
            .planned_bytes(&file)
            .and_then(|b| std::str::from_utf8(b).ok().map(str::to_owned))
            .map(Ok)
            .unwrap_or_else(|| {
                std::fs::read_to_string(&file).map_err(|source| Error::Io {
                    path: file.clone(),
                    source,
                })
            })?;
        let origin = crate::paths::MANIFEST_FILE;
        let mut edited = original_text.clone();
        let mut details = Vec::new();

        for addition in additions {
            let name = match addition {
                Addition::Skill(name, _) | Addition::Mcp(name, _) => name.as_str(),
            };
            let declared = match addition {
                Addition::Skill(..) => project.manifest.skills.contains_key(name),
                Addition::Mcp(..) => project.manifest.mcp.contains_key(name),
            };
            if declared && skip_if_declared {
                builder.note(PlanNote::info(format!(
                    "{} 的清单里已有 {name}，保留原声明并同步",
                    crate::scanner::project_name(&project_root)
                )));
                continue;
            }
            let (next_text, detail) = match addition {
                Addition::Skill(name, decl) => (
                    crate::manifest::add_skill(origin, &edited, name, decl)?,
                    format!("[skills] 加入 {name}（{}）", decl.source),
                ),
                Addition::Mcp(name, decl) => (
                    crate::manifest::add_mcp(origin, &edited, name, decl)?,
                    format!("加入 [mcp.{name}]"),
                ),
            };
            edited = next_text;
            details.push(detail);
            project.manifest = crate::manifest::parse_manifest(origin, &edited)?;

            if let Addition::Mcp(_, decl) = addition {
                for (var, value) in &decl.env {
                    let Some(secret) = crate::secrets::reference(value) else {
                        continue;
                    };
                    if !matches!(self.secrets.get(secret), Ok(Some(_)))
                        && builder.planned_secret(secret).is_none()
                    {
                        builder.note(PlanNote::warning(format!(
                            "{var} 引用的密钥 {secret} 不在钥匙串里，请先存入本机钥匙串后再同步"
                        )));
                    }
                }
            }
        }

        if edited != original_text {
            let detail = if details.len() <= 2 {
                details.join("；")
            } else {
                format!("加入 {} 项资产声明", details.len())
            };
            builder.write_file(&file, edited.into_bytes(), detail)?;
        }

        let next = crate::resolver::resolve_lock(project, Some(lock), sources, library)?;
        let lock_text = next.to_toml()?;
        let lock_file = project_root.join(crate::paths::LOCK_FILE);
        if std::fs::read(&lock_file).ok().as_deref() != Some(lock_text.as_bytes()) {
            builder.write_file(
                &lock_file,
                lock_text.into_bytes(),
                super::lock_summary(Some(lock), &next),
            )?;
        }
        self.sync_into(builder, project, &next, library, sources, &[])?;
        Ok(())
    }

    fn resolve_demote_addition(
        &self,
        library: &Library,
        asset: &str,
        kind: Option<AssetKind>,
        fallback_source: Option<&SourceRef>,
    ) -> Result<Addition> {
        let entries: Vec<_> = library
            .entries()?
            .into_iter()
            .filter(|e| e.name == asset && e.kind != AssetKind::Instruction)
            .collect();
        if kind != Some(AssetKind::Mcp)
            && let Some(skill) = entries.iter().find(|e| e.kind == AssetKind::Skill)
        {
            let source = skill.source.as_ref().or(fallback_source).ok_or_else(|| {
                Error::Source(format!(
                    "{asset} 在资产库里来源未知，无法写入项目清单。先在资产库补上来源后再下沉（F1）"
                ))
            })?;
            return Ok(Addition::Skill(asset.to_owned(), skill_decl(source)));
        }
        if kind != Some(AssetKind::Skill)
            && let Some(mcp) = entries.iter().find(|e| e.kind == AssetKind::Mcp)
        {
            let latest = mcp
                .versions
                .last()
                .ok_or_else(|| Error::NotFound(format!("资产库里 {asset} 的版本")))?;
            let spec: McpSpec = library
                .read_mcp(&latest.hash)?
                .ok_or_else(|| Error::NotFound(format!("资产库里 {asset} 的正本")))?;
            return Ok(Addition::Mcp(
                asset.to_owned(),
                McpDecl {
                    command: spec.command,
                    args: spec.args,
                    env: spec.env,
                },
            ));
        }
        if let Some(source) = fallback_source {
            return Ok(Addition::Skill(asset.to_owned(), skill_decl(source)));
        }
        Err(Error::NotAdopted(asset.to_owned()))
    }

    fn resolve_addition(&self, library: &Library, asset: &str) -> Result<Addition> {
        if asset.is_empty() {
            return Err(Error::NotFound("要加的资产".to_owned()));
        }
        if let Some((source, name)) = asset.rsplit_once('@') {
            let source = if source.contains(':') {
                source.to_owned()
            } else {
                format!("github:{source}")
            };
            let source = SourceRef(source);
            Source::parse(&source)?;
            return Ok(Addition::Skill(name.to_owned(), skill_decl(&source)));
        }
        let entries: Vec<_> = library
            .entries()?
            .into_iter()
            .filter(|e| e.name == asset && e.kind != AssetKind::Instruction)
            .collect();
        if let Some(skill) = entries.iter().find(|e| e.kind == AssetKind::Skill) {
            let Some(source) = &skill.source else {
                return Err(Error::Source(format!(
                    "{asset} 在资产库里来源未知，加不进清单。在资产库补上来源后再加（F1）"
                )));
            };
            return Ok(Addition::Skill(asset.to_owned(), skill_decl(source)));
        }
        if let Some(mcp) = entries.iter().find(|e| e.kind == AssetKind::Mcp) {
            let latest = mcp
                .versions
                .last()
                .ok_or_else(|| Error::NotFound(format!("资产库里 {asset} 的版本")))?;
            let spec: McpSpec = library
                .read_mcp(&latest.hash)?
                .ok_or_else(|| Error::NotFound(format!("资产库里 {asset} 的正本")))?;
            return Ok(Addition::Mcp(
                asset.to_owned(),
                McpDecl {
                    command: spec.command,
                    args: spec.args,
                    env: spec.env,
                },
            ));
        }
        let hits = crate::library::market::search(asset)?;
        let exact: Vec<_> = hits.iter().filter(|h| h.name == asset).collect();
        match exact.as_slice() {
            [one] => Ok(Addition::Skill(asset.to_owned(), skill_decl(&one.source))),
            [] => {
                let near: Vec<String> = hits
                    .iter()
                    .take(5)
                    .map(|h| format!("{}@{}", h.source.0.trim_start_matches("github:"), h.name))
                    .collect();
                Err(Error::NotFound(if near.is_empty() {
                    format!("资产库和 skills.sh 里叫 {asset} 的资产")
                } else {
                    format!(
                        "叫 {asset} 的资产。skills.sh 上相近的有：{}",
                        near.join("、")
                    )
                }))
            }
            many => {
                let list: Vec<String> = many
                    .iter()
                    .map(|h| format!("{}@{}", h.source.0.trim_start_matches("github:"), h.name))
                    .collect();
                Err(Error::Source(format!(
                    "skills.sh 上有 {} 个叫 {asset} 的 skill，写成 <来源>@<名字> 指定一个：{}",
                    many.len(),
                    list.join("、")
                )))
            }
        }
    }
}

fn skill_decl(source: &SourceRef) -> SkillDecl {
    SkillDecl {
        source: source.0.clone(),
        pin: None,
        track: None,
        path: None,
    }
}

/// 全局层的这条 MCP 换成 `secret:` 引用后的那一版在不在资产库里。
fn mcp_in_library(library: &Library, entry: &McpEntry) -> bool {
    let Some(command) = &entry.command else {
        return false;
    };
    let (spec, _) = McpSpec::from_config(&entry.name, command, &entry.args, &entry.env);
    spec.hash()
        .ok()
        .and_then(|h| library.locate(&h).ok().flatten())
        .is_some()
}

/// 扫描里叫这个名字的 skill 副本与 MCP 条目。`global_only` 时只取全局层。
fn named_copies<'a>(
    scan: &'a crate::scanner::Scan,
    asset: &str,
    global_only: bool,
) -> (Vec<&'a SkillCopy>, Vec<&'a McpEntry>) {
    let mut copies: Vec<&SkillCopy> = Vec::new();
    let mut entries: Vec<&McpEntry> = Vec::new();
    if global_only {
        for collected in scan.global.values() {
            copies.extend(
                collected
                    .skills
                    .iter()
                    .filter(|s| s.scope == Scope::Global && s.name == asset),
            );
            entries.extend(
                collected
                    .mcp
                    .iter()
                    .filter(|m| m.scope == Scope::Global && m.name == asset),
            );
        }
    } else {
        let all = scan
            .global
            .values()
            .chain(scan.project_items.values().flat_map(|p| p.values()));
        for collected in all {
            copies.extend(collected.skills.iter().filter(|s| s.name == asset));
            entries.extend(collected.mcp.iter().filter(|m| m.name == asset));
        }
    }
    (copies, entries)
}
