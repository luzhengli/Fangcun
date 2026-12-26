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
use crate::library::source::{Source, Sources};
use crate::manifest::{McpDecl, SkillDecl};
use crate::materializer::ledger::{Adopted, Ledger};
use crate::materializer::secret_migrate::{SecretFindingItem, SecretRefOverride};
use crate::materializer::{ChangePlan, PlanBuilder, SnapshotScope};
use crate::model::{AssetKind, ContentHash, PlanNote, Scope, SourceRef, ToolId};
use crate::scanner::fsutil::{canonical, display_path};
use crate::scanner::{
    CheckupReport, Finding, FindingCategory, FindingStatus, McpEntry, Scan, SkillCopy,
};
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

/// 本机目录里的一个技能（6.1「添加 → 本机目录」）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct LocalDirSkill {
    pub name: String,
    pub description: Option<String>,
    /// 相对所选目录的路径，加入时按它认；技能就在所选目录里时为空字符串。
    pub path: String,
    /// 不能加入的原因；能加入时为空。
    pub blocked: Option<String>,
}

/// 选中的本机目录和里面的技能。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct LocalDirScan {
    /// 展示路径（`~/` 缩写），也可以原样传回来。
    pub dir: String,
    /// 清单里写的来源名（`local:<名字>`）：登记过的用原名，没登记过的按目录名给一个。
    pub source: String,
    /// 这个目录已经登记过，来源名不能改。
    pub registered: bool,
    pub skills: Vec<LocalDirSkill>,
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
        self.plan_adopt_in(asset, None, global_only)
    }

    /// 收录，可以只收一个项目里的那一份：`project` 给定时只处理那个项目里叫这个名字的副本，
    /// 全局层和别的项目不动；`global_only` 只处理全局层。两个不能同时给。
    pub fn plan_adopt_in(
        &self,
        asset: &str,
        project: Option<&Path>,
        global_only: bool,
    ) -> Result<ChangePlan> {
        let builder = self.adopt_builder(asset, project, global_only)?;
        Ok(self.issue(builder))
    }

    fn adopt_builder(
        &self,
        asset: &str,
        project: Option<&Path>,
        global_only: bool,
    ) -> Result<PlanBuilder> {
        self.require_write("adopt")?;
        if project.is_some() && global_only {
            return Err(Error::Blocked(
                "只收全局层和只收某个项目不能同时指定".to_owned(),
            ));
        }
        let scan = self.scan();
        let (mut copies, mut entries) = named_copies(&scan, asset, global_only);
        let mut repo_copies = repo_copies(&scan, asset);
        if let Some(root) = project {
            let wanted = canonical(root);
            let inside =
                |owner: Option<&Path>| owner.is_some_and(|owner| canonical(owner) == wanted);
            copies.retain(|c| c.scope != Scope::Global && inside(c.project.as_deref()));
            entries.retain(|e| e.scope != Scope::Global && inside(e.project.as_deref()));
            repo_copies.retain(|c| inside(c.project.as_deref()));
        }
        let library = Library::open(&self.home)?;
        let mut builder = PlanBuilder::new(String::new(), RecordKind::Adopt, SnapshotScope::Global);
        // 命令行还不能只收一个项目里的那份，这时不给「命令行同款」。
        if project.is_none() {
            builder = builder.command(format!("fangcun adopt {asset}"));
        }
        if copies.is_empty() && !entries.is_empty() {
            crate::materializer::adopt::plan_mcp(
                &crate::materializer::adopt::McpAdoptInput {
                    name: asset,
                    entries,
                    user_home: &self.user_home,
                    library: &library,
                    secrets: self.secrets.as_ref(),
                    global_only,
                    keeps_config: true,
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
                repo_copies,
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
    /// 副本全部已收录的不给任何动作，[`Kernel::with_progress`] 不再把它列为待处理。
    pub(super) fn settle_duplicates(&self, scan: &Scan, report: &mut CheckupReport) {
        let Ok(scope) = self.write_scope() else {
            return;
        };
        let Ok(library) = Library::open(&self.home) else {
            return;
        };
        let Ok(ledger) = Adopted::load(&self.home) else {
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
            let repo_copies = repo_copies(scan, asset);
            let Ok(triage) =
                crate::materializer::adopt::triage(&crate::materializer::adopt::TriageInput {
                    copies: &copies,
                    repo_copies: &repo_copies,
                    objects: &objects,
                    ledger: &ledger,
                    scope: &scope,
                    user_home: &self.user_home,
                    global_only: false,
                })
            else {
                continue;
            };
            if !triage.places.is_empty() {
                let keeps = triage
                    .places
                    .values()
                    .any(|c| crate::materializer::adopt::keeps_files(c).unwrap_or(false));
                if keeps {
                    finding.say_files_are_kept();
                    finding.foot =
                        "拷入仓库的项目保留实体文件，其余位置换为受管软链，事前自动备份。"
                            .to_owned();
                }
                continue;
            }
            finding.ready = false;
            if triage.all_managed() {
                finding.intro = "扫到的副本都已收录。".to_owned();
                finding.action = String::new();
                finding.foot = String::new();
            } else {
                finding.intro = triage.why_nothing_brief();
                finding.action = "去技能库查看 →".to_owned();
                finding.foot = "不写文件。".to_owned();
            }
        }
    }

    /// 体检报告的一键动作（6.2、M1-26、§6.1 #13）：支持 `duplicate:*` 与 `secret:*`。
    pub fn plan_finding(&self, finding_id: &str) -> Result<ChangePlan> {
        self.require_write("finding")?;
        if !crate::scanner::finding_ready(finding_id) && !finding_id.starts_with("secret:") {
            return Err(Error::NotImplemented("kernel::plan_finding"));
        }
        let mut builder = match finding_id.split_once(':') {
            Some(("duplicate", asset)) if asset != "repos" => {
                self.adopt_builder(asset, None, false)?
            }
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
        // 副本都已收录的「重复」不再算待处理；这次扫描里刚处理过的照旧留着，带撤销入口。
        let before = report.findings.len();
        report.findings.retain(|f| !is_settled_duplicate(f));
        let dropped = u32::try_from(before - report.findings.len()).unwrap_or(u32::MAX);
        report.progress.total = report.progress.total.saturating_sub(dropped);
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
                let has_usage = crate::global::has_usage(&scan, &overview.tool);
                row.status = crate::global::status_with_usage(used, total, has_usage);
                row.advice = match row.status {
                    GlobalStatus::NoUsageData => {
                        "已收录进本机资产库。没有近 30 天的会话记录，说不出有没有项目用到。"
                            .to_owned()
                    }
                    GlobalStatus::NeverUsed => {
                        "已收录进本机资产库，近 30 天没有项目触发。可从全局移除。".to_owned()
                    }
                    GlobalStatus::SuggestBundle => {
                        "已收录进本机资产库，仅有少数项目用到，可考虑下沉到在用项目。".to_owned()
                    }
                    _ => format!("已收录进本机资产库，{used} / {total} 个项目用到，可留在全局。"),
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
            return Err(Error::NotFound("要收录并移出全局的项".to_owned()));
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
                if self.backup_global_mcp(
                    &name,
                    entries,
                    &library,
                    &mut pending_adopted,
                    &mut builder,
                )? {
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
                    "收录并移出全局 {}",
                    backed_up_names.iter().next().cloned().unwrap_or_default()
                )
            } else {
                format!("收录并移出全局 {count} 项")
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
                "要下沉到的目标项目（至少选择一个已接入项目）".to_owned(),
            ));
        }

        // 前置校验所有目标项目均已登记且具备清单与锁（结构化报错，明确列出未接入项目）。
        let unregistered: Vec<String> = self
            .unregistered_targets(targets)?
            .iter()
            .map(|root| display_path(root, &self.user_home))
            .collect();
        if !unregistered.is_empty() {
            return Err(Error::Blocked(format!(
                "目标项目尚未接入管理，请先接入后再下沉：{}",
                unregistered.join("、")
            )));
        }
        let mut seen_targets = BTreeSet::new();
        let target_roots: Vec<PathBuf> = targets
            .iter()
            .filter(|root| seen_targets.insert(canonical(root)))
            .cloned()
            .collect();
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

        // 1. 还没收录的先在同一份计划里收录（K-04），再规划全局移除。
        let mut pending_adopted: BTreeSet<ContentHash> = BTreeSet::new();
        let mut pending_specs: BTreeMap<String, McpSpec> = BTreeMap::new();
        for (name, kind, _) in &expanded {
            let global = tools.iter().filter_map(|a| scan.global.get(&a.tool.id));
            if *kind == Some(AssetKind::Mcp) {
                let entries: Vec<&McpEntry> = global
                    .flat_map(|g| g.mcp.iter())
                    .filter(|m| m.scope == Scope::Global && m.name == *name)
                    .collect();
                if let Some((entry, cmd)) = entries
                    .iter()
                    .find_map(|e| e.command.as_ref().map(|c| (e, c)))
                {
                    let (spec, _) = McpSpec::from_config(name, cmd, &entry.args, &entry.env);
                    pending_specs.insert(name.clone(), spec);
                }
                self.backup_global_mcp(
                    name,
                    entries,
                    &library,
                    &mut pending_adopted,
                    &mut builder,
                )?;
            } else {
                let copies: Vec<&SkillCopy> = global
                    .flat_map(|g| g.skills.iter())
                    .filter(|s| s.scope == Scope::Global && s.name == *name)
                    .collect();
                pending_adopted.extend(crate::materializer::adopt::defer_global_skill_backup(
                    name,
                    &copies,
                    &library,
                    &mut builder,
                )?);
            }
        }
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
                pending_adopted: &pending_adopted,
            },
            &mut builder,
        )?;

        // 2. 前置解析全部资产对应的项目清单声明（若有未知来源的 skill，汇总报结构化错误）。
        let mut additions = Vec::with_capacity(expanded.len());
        let mut unknown_sources = Vec::new();
        for (name, kind, fallback) in &expanded {
            match self.resolve_demote_addition(
                &library,
                name,
                *kind,
                fallback.as_ref(),
                pending_specs.get(name),
            ) {
                Ok(add) => additions.push(add),
                Err(Error::Source(_)) => unknown_sources.push(name.clone()),
                Err(other) => return Err(other),
            }
        }
        if !unknown_sources.is_empty() {
            return Err(Error::Source(format!(
                "以下资产尚未绑定来源，写不进项目清单：{}。未收录的先收录，再在技能库绑定来源后下沉",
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
            "将 {} 项资产写入 {} 的清单并同步，同时从全局层移除；每个范围各留一份快照，可整体回滚",
            expanded.len(),
            target_names.join("、")
        )));
        Ok(self.issue(builder))
    }

    /// 这些下沉目标里还没接入方寸的。界面据此给「先接入」入口。
    pub fn unregistered_targets(&self, targets: &[PathBuf]) -> Result<Vec<PathBuf>> {
        let registered = crate::registry::load(&self.home)?;
        let mut seen = BTreeSet::new();
        Ok(targets
            .iter()
            .filter(|root| seen.insert(canonical(root)))
            .filter(|root| !crate::registry::contains(&registered, root))
            .cloned()
            .collect())
    }

    /// 全局层的一个 MCP 服务还没收录时，在这份计划里先备份进资产库。返回是否排了备份。
    fn backup_global_mcp(
        &self,
        name: &str,
        entries: Vec<&McpEntry>,
        library: &Library,
        pending_adopted: &mut BTreeSet<ContentHash>,
        builder: &mut PlanBuilder,
    ) -> Result<bool> {
        if entries.iter().all(|e| e.command.is_none()) {
            return Err(Error::Blocked(format!(
                "{name} 是远程地址型 MCP，暂不支持收录进本机资产库，请直接管理其全局配置"
            )));
        }
        if entries.iter().all(|e| mcp_in_library(library, e)) {
            return Ok(false);
        }
        for entry in &entries {
            if let Some(cmd) = &entry.command {
                let (spec, _) = McpSpec::from_config(name, cmd, &entry.args, &entry.env);
                pending_adopted.insert(spec.hash()?);
            }
        }
        crate::materializer::adopt::plan_mcp(
            &crate::materializer::adopt::McpAdoptInput {
                name,
                entries,
                user_home: &self.user_home,
                library,
                secrets: self.secrets.as_ref(),
                global_only: true,
                keeps_config: false,
            },
            builder,
        )?;
        Ok(true)
    }

    // ───────────── 释放受管软链 ─────────────

    /// 把全局层和已登记项目里指向资产库的软链换回实体文件，卸载方寸后这些位置照常可读。
    /// `asset` 给定时只处理这一项。几个范围（全局层、各项目）合成一份计划：全部换回或全部还原，
    /// 每个范围各留一个快照，回滚撤销整份。没有要换的时返回空。
    pub fn plan_release(&self, asset: Option<&str>) -> Result<Vec<ChangePlan>> {
        self.require_write("release")?;
        let scan = self.scan();
        let registered = crate::registry::load(&self.home)?;
        let library_dir = canonical(&self.home.library_dir());
        let mut adopted = Adopted::load(&self.home)?;

        // 可能是受管软链的位置和资产名。扫到的排在前面：同一处有几种写法时用它。
        let mut candidates: Vec<(PathBuf, String)> = Vec::new();
        let scanned = scan
            .global
            .values()
            .chain(scan.project_items.values().flat_map(|p| p.values()))
            .flat_map(|c| c.skills.iter())
            .filter(|s| s.link_target.is_some());
        for copy in scanned {
            candidates.push((copy.dir.clone(), copy.name.clone()));
        }
        for link in adopted.links.iter().filter(|l| !l.kept) {
            candidates.push((link.path.clone(), link.asset.clone()));
        }
        let mut ledgers: BTreeMap<PathBuf, Ledger> = BTreeMap::new();
        for project in &registered {
            let ledger = Ledger::load(&self.home, &project.path)?;
            for owned in &ledger.paths {
                let path = project.path.join(&owned.path);
                if let Some(name) = path.file_name() {
                    candidates.push((path.clone(), name.to_string_lossy().into_owned()));
                }
            }
            ledgers.insert(project.path.clone(), ledger);
        }
        // 移出管理列表的项目不在写入范围里，换不回，但它的软链可能还指着资产库：要列出来。
        let ignored = crate::registry::load_ignored(&self.home)?;
        for project in &ignored {
            for owned in &Ledger::load(&self.home, &project.path)?.paths {
                let path = project.path.join(&owned.path);
                if let Some(name) = path.file_name() {
                    candidates.push((path.clone(), name.to_string_lossy().into_owned()));
                }
            }
        }

        // 按实际位置归并：同一处可能有几种写法（经别名目录读到的），只换一次。
        let mut places: BTreeMap<PathBuf, Vec<PathBuf>> = BTreeMap::new();
        for (path, name) in candidates {
            if asset.is_some_and(|wanted| wanted != name) {
                continue;
            }
            if library_target(&path, &library_dir).is_none() {
                continue;
            }
            if let Some(real) = real_location(&path) {
                places.entry(real).or_default().push(path);
            }
        }

        // 按范围分组：`None` 是全局层。
        let scope = self.write_scope()?;
        let mut groups: BTreeMap<Option<PathBuf>, Vec<(PathBuf, PathBuf)>> = BTreeMap::new();
        let mut skipped = Vec::new();
        for (real, mut spellings) in places {
            let project = registered
                .iter()
                .filter(|p| real.starts_with(canonical(&p.path)))
                .max_by_key(|p| canonical(&p.path).components().count())
                .map(|p| p.path.clone());
            let left =
                project.is_none() && ignored.iter().any(|p| real.starts_with(canonical(&p.path)));
            // 有一种写法写得了就用它；全都写不了才算没换回。
            spellings.push(real);
            let chosen = spellings.iter().find(|path| {
                if project.is_some() {
                    scope.check(path).is_ok()
                } else {
                    scope.check_global(path).is_ok()
                }
            });
            let shown = display_path(chosen.unwrap_or(&spellings[0]), &self.user_home);
            let object = chosen.and_then(|path| library_target(path, &library_dir));
            match (chosen, object) {
                (Some(path), Some(object)) if object.is_dir() => {
                    groups
                        .entry(project)
                        .or_default()
                        .push((path.clone(), object));
                }
                (Some(_), _) => skipped.push(format!("{shown}（资产库里的正本不在了）")),
                (None, _) if left => {
                    skipped.push(format!("{shown}（项目已移出管理列表，重新接入后再换回）"))
                }
                (None, _) => skipped.push(format!("{shown}（不在写入范围里）")),
            }
        }
        if groups.is_empty() {
            if skipped.is_empty() {
                return Ok(Vec::new());
            }
            return Err(Error::Blocked(format!(
                "没有能换回的软链：{}",
                skipped.join("、")
            )));
        }

        for links in groups.values_mut() {
            links.sort();
        }
        let released: BTreeSet<PathBuf> = groups
            .values()
            .flatten()
            .filter_map(|(p, _)| real_location(p))
            .collect();
        let gone = |path: &Path| real_location(path).is_some_and(|p| released.contains(&p));
        let parts: Vec<String> = groups
            .iter()
            .map(|(project, links)| {
                let label = project
                    .as_ref()
                    .map_or_else(|| "全局层".to_owned(), |r| crate::scanner::project_name(r));
                format!("{label} {} 处", links.len())
            })
            .collect();
        // 带全局层时记在全局名下：撤销命令在哪个目录都能跑。
        let snapshot = match groups.keys().next() {
            Some(Some(root)) => SnapshotScope::Project(root.clone()),
            _ => SnapshotScope::Global,
        };
        let mut builder = PlanBuilder::new(
            format!("换回实体文件：{}", parts.join("、")),
            RecordKind::Sync,
            snapshot,
        );
        for (project, links) in &groups {
            for (path, object) in links {
                let files = crate::library::content::hashed_files(object);
                builder.set_require_global(project.is_none());
                let dir = builder.dir(
                    path,
                    format!(
                        "删掉指向资产库的软链，换回实体目录（{} 个文件）",
                        files.len()
                    ),
                );
                builder.set_require_global(false);
                dir?;
                for file in files {
                    builder.write_file_mode(
                        &path.join(&file.rel),
                        file.bytes,
                        released_mode(&file.source),
                        "从资产库拷出",
                    )?;
                }
            }
        }
        for (root, ledger) in &mut ledgers {
            let before = ledger.paths.len();
            ledger.paths.retain(|owned| !gone(&root.join(&owned.path)));
            if ledger.paths.len() != before {
                builder.write_file(
                    &Ledger::file(&self.home, root),
                    ledger.to_toml()?.into_bytes(),
                    "同步记录：去掉换回实体文件的位置",
                )?;
            }
        }
        let before = adopted.links.len();
        adopted.links.retain(|l| l.kept || !gone(&l.path));
        if adopted.links.len() != before {
            builder.write_file(
                &Adopted::file(&self.home),
                adopted.to_toml()?.into_bytes(),
                "收录记录：去掉换回实体文件的位置",
            )?;
        }
        if !skipped.is_empty() {
            builder.note(PlanNote::warning(format!(
                "以下软链没有换回：{}",
                skipped.join("、")
            )));
        }
        Ok(vec![self.issue(builder)])
    }

    /// 桌面设置里的「换回实体文件」（6.1）：全部软链一份计划；没有要换的时返回空计划。
    pub fn plan_release_all(&self) -> Result<ChangePlan> {
        if let Some(plan) = self.plan_release(None)?.pop() {
            return Ok(plan);
        }
        Ok(self.issue(PlanBuilder::new(
            "换回实体文件".to_owned(),
            RecordKind::Sync,
            SnapshotScope::Global,
        )))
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
        let canon = Sources::validate_local_dir(dir, &self.user_home)?;
        let sources = self.sources();
        sources.remember_local(name, &canon)?;
        Ok(LocalSourceInfo {
            name: name.to_owned(),
            path: display_path(&canon, &self.user_home),
            exists: true,
        })
    }

    /// 列出一个本机目录里的技能（6.1「添加 → 本机目录」）。只读，不登记来源。
    pub fn scan_local_dir(&self, dir: &Path) -> Result<LocalDirScan> {
        let canon = self.checked_local_dir(dir)?;
        let (source, registered) = self.sources().name_for_dir(&canon)?;
        let skills = Sources::skills_in_dir(&canon)
            .into_iter()
            .map(|s| LocalDirSkill {
                blocked: skill_name_problem(&s.name),
                name: s.name,
                description: s.description,
                path: s.path,
            })
            .collect();
        Ok(LocalDirScan {
            dir: display_path(&canon, &self.user_home),
            source,
            registered,
            skills,
        })
    }

    /// 把一个本机目录里选中的技能加进项目清单，更新锁并同步，一份计划。`paths` 是
    /// [`LocalDirSkill::path`]。目录没登记过时，登记它也在这份计划里，应用之前什么都不写。
    pub fn plan_add_from_dir(
        &self,
        project_root: &Path,
        dir: &Path,
        source: &str,
        paths: &[String],
    ) -> Result<ChangePlan> {
        self.require_write("add_from_dir")?;
        let canon = self.checked_local_dir(dir)?;
        let source = source.trim();
        let sources = self.sources_preview();
        let (listed, registered) = sources.name_for_dir(&canon)?;
        if registered && listed != source {
            return Err(Error::Source(format!(
                "这个目录已经登记为来源 {listed}，不能换名字"
            )));
        }
        let previous = sources
            .list_local()?
            .into_iter()
            .find_map(|(name, old)| (name == source).then_some(old));
        if !registered && let Some(old) = previous.as_ref().filter(|old| old.is_dir()) {
            return Err(Error::Source(format!(
                "来源名 {source} 已经用于 {}，换一个名字",
                display_path(old, &self.user_home)
            )));
        }

        let found = Sources::skills_in_dir(&canon);
        let mut picked: BTreeMap<String, String> = BTreeMap::new();
        for path in paths {
            let Some(skill) = found.iter().find(|s| s.path == *path) else {
                return Err(Error::NotFound(format!(
                    "{} 里的技能 {path}",
                    display_path(&canon, &self.user_home)
                )));
            };
            if let Some(problem) = skill_name_problem(&skill.name) {
                return Err(Error::Source(problem));
            }
            if let Some(other) = picked.insert(skill.name.clone(), skill.path.clone())
                && other != skill.path
            {
                return Err(Error::Source(format!(
                    "选中了两个叫 {} 的技能，一个项目里只能有一个",
                    skill.name
                )));
            }
        }
        if picked.is_empty() {
            return Err(Error::NotFound("要加的技能".to_owned()));
        }

        let (mut project, lock) = self.manifest_and_lock(project_root)?;
        let library = Library::open(&self.home)?;
        let project_name = crate::scanner::project_name(project_root);
        let names = picked.keys().cloned().collect::<Vec<_>>().join("、");
        let title = format!("把 {names} 加进 {project_name}");
        let mut builder = PlanBuilder::new(
            title.clone(),
            RecordKind::Sync,
            SnapshotScope::Project(project_root.to_path_buf()),
        );
        let source_ref = SourceRef(format!("local:{source}"));
        let mut additions = Vec::new();
        for (name, path) in &picked {
            if let Some(existing) = project.manifest.skills.get(name) {
                builder.note(PlanNote::info(format!(
                    "{name} 已在 {project_name} 的清单里（来源 {}），保持不变",
                    existing.source
                )));
                continue;
            }
            // 目录里有同名的几份时，清单要写明是哪一份（F2）。
            let same_name = found.iter().filter(|s| s.name == *name).count();
            additions.push(Addition::Skill(
                name.clone(),
                SkillDecl {
                    path: (same_name > 1).then(|| path.clone()),
                    ..skill_decl(&source_ref)
                },
            ));
        }
        if additions.is_empty() && registered {
            builder.set_title(format!("{names} 已在 {project_name} 的清单里"));
            return Ok(self.issue(builder));
        }
        // 命令行只认登记过的来源，一次加一项。
        if registered
            && let ([Addition::Skill(name, decl)], 1) = (additions.as_slice(), picked.len())
            && decl.path.is_none()
        {
            builder = builder.command(format!("fangcun add {}@{name}", source_ref.0));
        }
        if let [Addition::Skill(name, _)] = additions.as_slice() {
            builder.subject(name.clone(), None);
        }
        if !registered {
            // 先取来源表现在的样子：应用前对不上就作废，不盖掉别处刚登记的来源。
            let _ = builder.planned_bytes(&self.home.sources_file());
            sources.remember_local(source, &canon)?;
            sources.keep_bound(source);
        }
        self.add_many_into_project(
            &mut builder,
            &mut project,
            &lock,
            &additions,
            &library,
            &sources,
            false,
        )?;
        if let Some((_, text)) = sources.take_bound()? {
            let shown = display_path(&canon, &self.user_home);
            builder.write_file(
                &self.home.sources_file(),
                text.into_bytes(),
                if previous.is_some() {
                    format!("本机来源 {source} 改为 {shown}")
                } else {
                    format!("记下本机来源 {source}（{shown}）")
                },
            )?;
        }
        builder.defer_ingests(sources.take_deferred());
        builder.set_title(if additions.is_empty() {
            format!("登记本机来源 {source}")
        } else {
            title
        });
        Ok(self.issue(builder))
    }

    /// 用户给的目录：展开 `~/`，要写完整路径，再过来源目录的安全检查。返回真实路径。
    fn checked_local_dir(&self, dir: &Path) -> Result<PathBuf> {
        let dir = match dir.strip_prefix("~") {
            Ok(rest) => self.user_home.join(rest),
            Err(_) => dir.to_path_buf(),
        };
        if !dir.is_absolute() {
            return Err(Error::Source(
                "填完整路径（以 / 或 ~/ 开头），或点「选择目录…」".to_owned(),
            ));
        }
        Sources::validate_local_dir(&dir, &self.user_home)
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
        // 像本机路径的搜索词不联网。
        if market && !query.is_empty() && !crate::library::market::looks_like_path(query) {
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
        self.plan_add_kind(project_root, asset, None)
    }

    /// 同 [`Kernel::plan_add`]，`kind` 指定要加的是 Skill 还是 MCP 服务：资产库里两者可以同名，
    /// 不指定时取 Skill。
    pub fn plan_add_kind(
        &self,
        project_root: &Path,
        asset: &str,
        kind: Option<AssetKind>,
    ) -> Result<ChangePlan> {
        self.require_write("add")?;
        if kind == Some(AssetKind::Instruction) {
            return Err(Error::Source("指令文件不能按名称加入项目".to_owned()));
        }
        let (mut project, lock) = self.manifest_and_lock(project_root)?;
        let library = Library::open(&self.home)?;
        let addition = self.resolve_addition(&library, asset.trim(), kind)?;
        let name = match &addition {
            Addition::Skill(name, _) | Addition::Mcp(name, _) => name.clone(),
        };
        let project_name = crate::scanner::project_name(project_root);
        let mut builder = PlanBuilder::new(
            format!("把 {name} 加进 {project_name}"),
            RecordKind::Sync,
            SnapshotScope::Project(project_root.to_path_buf()),
        );
        // 命令行的 `fangcun add` 只收名称、同名时取 Skill（设计文档第 5 节）：要加的是被挡住的
        // MCP 时给不出同样的命令。
        let shadowed = matches!(addition, Addition::Mcp(..))
            && library
                .entries()?
                .iter()
                .any(|e| e.kind == AssetKind::Skill && e.name == name);
        if !shadowed {
            builder = builder.command(format!("fangcun add {asset}"));
        }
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
        sources: &Sources,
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
        pending_spec: Option<&McpSpec>,
    ) -> Result<Addition> {
        // MCP 写进清单的是现在全局层在用的那份配置；资产库里可能还是旧版本。
        if kind == Some(AssetKind::Mcp)
            && let Some(spec) = pending_spec
        {
            return Ok(Addition::Mcp(
                asset.to_owned(),
                McpDecl {
                    command: spec.command.clone(),
                    args: spec.args.clone(),
                    env: spec.env.clone(),
                },
            ));
        }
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
                    "{asset} 在资产库里来源未知，无法写入项目清单。先在技能库补上来源后再下沉"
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
                .ok_or_else(|| Error::NotFound(format!("资产库里 {asset} 的文件")))?;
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
        Err(Error::Source(format!("{asset} 来源未知")))
    }

    fn resolve_addition(
        &self,
        library: &Library,
        asset: &str,
        kind: Option<AssetKind>,
    ) -> Result<Addition> {
        if asset.is_empty() {
            return Err(Error::NotFound("要加的资产".to_owned()));
        }
        // 像密钥的输入不往下走：后面会发给 skills.sh，或者把输入写进报错。
        // 资产库里正好有这个名字的照常处理。
        if crate::library::market::looks_like_secret_input(asset)
            && !library.entries()?.iter().any(|e| e.name == asset)
        {
            return Err(Error::Source(format!(
                "这个输入像密钥，不会发给 skills.sh。{ADD_FORMS}"
            )));
        }
        // C-15：像路径的输入不当名字处理，更不发给 skills.sh。
        if crate::library::market::looks_like_path(asset) {
            return Err(Error::Source(format!(
                "{} 是本机路径，不会拿去搜索。{ADD_FORMS}",
                echo(asset)
            )));
        }
        if let Some((source, name)) = asset.rsplit_once('@') {
            if kind == Some(AssetKind::Mcp) {
                return Err(Error::Source(format!(
                    "{} 是 Skill 的写法。MCP 服务按资产库里的名称添加",
                    echo(asset)
                )));
            }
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
            .filter(|e| kind.is_none_or(|k| e.kind == k))
            .collect();
        if let Some(skill) = entries.iter().find(|e| e.kind == AssetKind::Skill) {
            let Some(source) = &skill.source else {
                return Err(Error::Source(format!(
                    "{} 在资产库里来源未知，不能加入清单。先在技能库绑定来源后再加",
                    echo(asset)
                )));
            };
            return Ok(Addition::Skill(asset.to_owned(), skill_decl(source)));
        }
        if let Some(mcp) = entries.iter().find(|e| e.kind == AssetKind::Mcp) {
            let latest = mcp
                .versions
                .last()
                .ok_or_else(|| Error::NotFound(format!("资产库里 {} 的版本", echo(asset))))?;
            let spec: McpSpec = library
                .read_mcp(&latest.hash)?
                .ok_or_else(|| Error::NotFound(format!("资产库里 {} 的文件", echo(asset))))?;
            return Ok(Addition::Mcp(
                asset.to_owned(),
                McpDecl {
                    command: spec.command,
                    args: spec.args,
                    env: spec.env,
                },
            ));
        }
        // skills.sh 上只有 skill；要的是 MCP 时到这里就是没有。
        if kind == Some(AssetKind::Mcp) {
            return Err(Error::NotFound(format!(
                "资产库里叫 {} 的 MCP 服务",
                echo(asset)
            )));
        }
        // 只有 skill 名字写法的输入才发给 skills.sh。
        if !crate::library::market::looks_like_name(asset) {
            return Err(Error::Source(format!(
                "资产库里没有 {}，它也不是能去 skills.sh 搜的 skill 名称。{ADD_FORMS}",
                echo(asset)
            )));
        }
        // 当前目录里真有这个名字的也不发：那多半是本机的目录名。
        if Path::new(asset).exists() {
            let shown = echo(asset);
            return Err(Error::Source(format!(
                "当前目录里有同名的 {shown}，不会去 skills.sh 搜索；要从 skills.sh 安装，请写 <owner>/<repo>@{shown}。"
            )));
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
                    format!("资产库和 skills.sh 里叫 {} 的资产", echo(asset))
                } else {
                    format!(
                        "叫 {} 的资产。skills.sh 上相近的有：{}",
                        echo(asset),
                        near.join("、")
                    )
                }))
            }
            many => {
                let list: Vec<String> = many
                    .iter()
                    .take(5)
                    .map(|h| format!("{}@{}", h.source.0.trim_start_matches("github:"), h.name))
                    .collect();
                Err(Error::Source(format!(
                    "skills.sh 上有 {} 个叫 {} 的 skill，写成 <来源>@<名称> 指定一个：{}{}",
                    many.len(),
                    echo(asset),
                    list.join("、"),
                    if many.len() > list.len() { " 等" } else { "" }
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

/// 技能名要当目录名用，不能是空的，也不能带路径。
fn skill_name_problem(name: &str) -> Option<String> {
    if name.trim().is_empty() {
        Some("SKILL.md 里没有写 name，不能加入".to_owned())
    } else if name.starts_with('.') || name.contains(['/', '\\']) || name.contains(char::is_control)
    {
        Some("SKILL.md 里的 name 不能当目录名用，不能加入".to_owned())
    } else {
        None
    }
}

/// 全局层的这条 MCP 换成 `secret:` 引用后的那一版在不在资产库里。
pub(super) fn mcp_in_library(library: &Library, entry: &McpEntry) -> bool {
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
/// `fangcun add` 认的几种写法，写在错误里。
const ADD_FORMS: &str = "可以写 skill 名称（如 tdd）、<owner>/<repo>@<名称> 或 local:<来源名>@<名称>；本机目录在桌面应用里点「添加」，选「本机目录」";

/// 报错里回显用户输入：像密钥的不回显。
fn echo(input: &str) -> &str {
    if crate::library::market::looks_like_secret_input(input) {
        "这个输入"
    } else {
        input
    }
}

/// 本地仓库 `skills/` 下叫这个名字的源目录。
fn repo_copies<'a>(scan: &'a Scan, asset: &str) -> Vec<&'a SkillCopy> {
    scan.repo_skills
        .iter()
        .filter(|s| s.name == asset)
        .collect()
}

/// [`Kernel::settle_duplicates`] 判为「都已收录」、且这次扫描里没有处理记录的发现。
fn is_settled_duplicate(finding: &Finding) -> bool {
    finding.category == FindingCategory::Duplicate
        && finding.status == FindingStatus::Pending
        && !finding.ready
        && finding.action.is_empty()
}

/// 同一处的几种写法归成一种：上级目录取真实路径，最后一段（可能是软链本身）不跟进。
fn real_location(path: &Path) -> Option<PathBuf> {
    Some(canonical(path.parent()?).join(path.file_name()?))
}

/// `path` 是软链且直接指向资产库里时，返回指向的位置。经别的软链间接指过去的不算。
fn library_target(path: &Path, library_dir: &Path) -> Option<PathBuf> {
    let link = std::fs::read_link(path).ok()?;
    let joined = path.parent()?.join(link);
    let parent = canonical(joined.parent()?);
    let target = parent.join(joined.file_name()?);
    target.starts_with(library_dir).then_some(target)
}

/// 换回的文件保留可执行位，并保证属主可写。
fn released_mode(source: &Path) -> u32 {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::metadata(source).map_or(0o644, |m| (m.permissions().mode() & 0o777) | 0o200)
    }
    #[cfg(not(unix))]
    {
        let _ = source;
        0o644
    }
}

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
