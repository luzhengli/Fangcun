//! 体检报告（6.2）：从一次扫描里归并出发现。
//!
//! 每条发现的字段对应原型 Checkup 画板的一条：类别、标题、一句说明、涉及的位置、
//! 动作按钮、按钮下的小字。M0 只读，动作按钮的事在 M1 做。

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde::{Deserialize, Serialize};
use ts_rs::TS;

pub(crate) use super::fsutil::is_gitignored;
use super::fsutil::{canonical, display_path};
use super::{InstructionFile, McpEntry, Scan, SkillCopy};
use crate::model::{AssetKind, ProjectId, RuleTrigger, Scope, Timestamp, TokenEstimate, ToolId};

/// 发现的类别。取自 6.2 线框图的「类别」列。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "kebab-case")]
#[ts(export)]
pub enum FindingCategory {
    /// 重复：同一份内容有多份副本。
    Duplicate,
    /// 全局税：全局层的资产进了每个项目。
    GlobalTax,
    /// 不一致：全局资产在各工具间分发不齐。
    Inconsistent,
    /// 脱节：锁文件与目录不一致。
    Detached,
    /// 密钥：已提交文件里有明文密钥。
    Secret,
    /// 规则配置有误：缺 frontmatter 或 `trigger` 非法，工具静默不加载（G1）。
    InvalidRule,
    /// 本地已改：受管副本被修改。实时查，不进扫描缓存。
    Drift,
    /// 可更新：上次上游检查查到的新版本。实时查，不进扫描缓存。
    Update,
    /// 同名冲突：项目里的同名项没能盖过全局那一份，或两份都加载。实时查。
    Conflict,
    /// 指令文件超过工具的大小上限，超出部分不加载。
    Truncated,
    /// 文件在那里，但读不出来。
    Unreadable,
}

/// 界面打开哪个处理入口。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "kebab-case")]
#[ts(export)]
pub enum FindingTarget {
    /// 收录到资产库（`plan_finding`）。
    Adopt,
    /// 资产库页。
    Library,
    /// 全局页。带 `tool` 时切到那个工具。
    Global,
    /// 明文密钥迁移。
    SecretMigrate,
    /// 本地已改三选一。
    Drift,
    /// 审阅更新。
    Upgrade,
    /// 处理同名冲突。
    Conflict,
    /// 项目页。带 `tool` 时切到那个工具。
    Project,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "kebab-case")]
#[ts(export)]
pub enum FindingStatus {
    /// 待处理。
    Pending,
    /// 已处理，已留快照。
    Resolved,
    /// 尚未扫描。
    NotScanned,
}

/// 涉及的位置里一行的语气，决定第三列的颜色。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "kebab-case")]
#[ts(export)]
pub enum LocationTone {
    Warn,
    Info,
    Muted,
    Ok,
}

/// 检查器「涉及的位置」里的一行：位置、细节（哈希、数量）、说明。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct FindingLocation {
    pub path: String,
    pub detail: String,
    pub note: String,
    pub tone: Option<LocationTone>,
}

/// 一条体检发现。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Finding {
    pub id: String,
    pub category: FindingCategory,
    pub title: String,
    pub status: FindingStatus,
    /// 检查器里的一句说明。
    pub intro: String,
    pub locations: Vec<FindingLocation>,
    /// 动作按钮的文字。
    pub action: String,
    /// 按钮下的小字。
    pub foot: String,
    /// 一键动作已经能用（M1-26）：界面据此决定按钮亮不亮，点了调 `Kernel::plan_finding`。
    pub ready: bool,
    /// 已处理时，处理它的那条活动记录（M1-28）。界面的「撤销」凭它出回滚计划
    /// （`Kernel::plan_rollback_record`）；回滚之后这一条回到待处理。
    pub record: Option<String>,
    /// 量化卡片上的大数字（6.2），例如「5 份 → 1 份」「每个项目 −6.4k」。
    pub metric: Option<String>,
    /// 量化卡片上大数字下面的短说明，例如「重复副本」「每个项目都在缴」。
    pub metric_note: Option<String>,
    /// 发现列表右边的影响，例如「5 份 → 1 份」「每个项目 −6.4k」（6.2）。
    #[serde(default)]
    pub impact: Option<String>,
    /// 发现列表标题下面类别后的一句，例如「4 份内容相同」「只有 client-acme 用到」。
    #[serde(default)]
    pub brief: String,
    /// 是哪一项资产。跨多项的发现为空。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub asset: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub kind: Option<AssetKind>,
    /// 只属于一个项目时是那个项目，和 `ProjectSummary.id` 相同；全局或跨项目的为空。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub project: Option<ProjectId>,
    /// 受影响的全部项目（只属于一个的也在里面）；只和全局层有关的为空。项目角标按它数。
    #[serde(default)]
    #[ts(optional, as = "Option<Vec<ProjectId>>")]
    pub projects: Vec<ProjectId>,
    /// 只和一个工具有关时是那个工具。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub tool: Option<ToolId>,
    /// 内核给的每一条都有。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub target: Option<FindingTarget>,
    /// 命令行里处理或查看这一条的命令，照抄能运行（R6.2-02）；给不出完整命令时为空。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub command: Option<String>,
}

impl Finding {
    /// 一条待处理、还没填内容的发现。
    pub(crate) fn new(id: String, category: FindingCategory, target: FindingTarget) -> Self {
        Self {
            id,
            category,
            title: String::new(),
            status: FindingStatus::Pending,
            intro: String::new(),
            locations: Vec::new(),
            action: String::new(),
            foot: String::new(),
            ready: false,
            record: None,
            metric: None,
            metric_note: None,
            impact: None,
            brief: String::new(),
            asset: None,
            kind: None,
            project: None,
            projects: Vec::new(),
            tool: None,
            target: Some(target),
            command: None,
        }
    }

    /// 按涉及的每一项在哪里填 `project` 和 `projects`；全局层的传 `None`。
    pub(crate) fn set_projects<'a>(&mut self, places: impl IntoIterator<Item = Option<&'a Path>>) {
        let places: BTreeSet<Option<&Path>> = places.into_iter().collect();
        self.projects = places
            .iter()
            .flatten()
            .map(|root| ProjectId(root.display().to_string()))
            .collect();
        self.project = (places.len() == 1)
            .then(|| self.projects.first().cloned())
            .flatten();
    }
}

/// 扫描结果之外，归并发现还要知道的事实。
#[derive(Debug, Clone, Default)]
pub struct Facts {
    /// 检测到的工具（适配器 `[detect]`）。
    pub detected: BTreeSet<ToolId>,
    /// 资产库正本目录（规范路径）。链到这里的副本是受管的。
    pub objects: Option<PathBuf>,
    /// 收录时保留实体文件的位置（规范路径）→ 当时的内容哈希（收录台账 `kept`）。
    pub kept: BTreeMap<PathBuf, String>,
    /// 方寸在项目里写的实体 skill 目录（项目台账，规范路径）。
    pub synced: BTreeSet<PathBuf>,
}

/// 页头的「处理进度 N / 总数」（6.2、M1-28）。「尚未扫描」的不算在总数里。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct CheckupProgress {
    pub handled: u32,
    pub total: u32,
}

/// 哪些发现的一键动作已经接上了内核用例。和 `Kernel::plan_finding` 的分派一致。
pub fn finding_ready(id: &str) -> bool {
    matches!(id.split_once(':'), Some(("duplicate", name)) if name != "repos")
        || id.starts_with("secret:")
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct CheckupReport {
    pub scanned_at: Timestamp,
    pub tools_scanned: u32,
    pub project_dirs_scanned: u32,
    /// 读了多少份会话记录（近 30 天）。
    pub sessions_read: u32,
    /// 发现多少项资产：skill 按实际目录去重，加上 MCP 服务和指令文件。
    pub assets_found: u32,
    /// 多出来的副本数：每个有副本的 skill，副本数减一，加起来。
    pub duplicate_copies: u32,
    /// 全局层里找不到来源的 skill 数。
    pub unknown_source: u32,
    pub findings: Vec<Finding>,
    pub progress: CheckupProgress,
    /// 归并这份报告时最近的一条体检记录；比它新的动作才算这份报告上的处理进度。
    #[serde(skip)]
    #[ts(skip)]
    pub since: Option<String>,
}

/// 一个 skill 在全局层，近 30 天被几个项目用到时算「很少用到」。与全局页一致。
const RARELY_USED_MAX: usize = 2;
/// 同一来源至少有这么多项时合并成一组。
pub const GROUP_MIN: usize = 3;

/// 从一次扫描归并出体检发现。
pub fn diagnose(scan: &Scan, facts: &Facts) -> CheckupReport {
    let mut findings = Vec::new();
    let mut duplicate_copies = 0;

    duplicates(scan, facts, &mut findings, &mut duplicate_copies);
    repos(scan, &mut findings);
    global_tax(scan, &mut findings);
    inconsistent(scan, facts, &mut findings);
    detached(scan, &mut findings);
    secrets(scan, &mut findings);
    invalid_rules(scan, &mut findings);
    truncated(scan, facts, &mut findings);
    unreadable(scan, &mut findings);
    for finding in &mut findings {
        // 没有动作的是已经处理完的占位（副本都已收录）。
        finding.ready = !finding.action.is_empty() && finding_ready(&finding.id);
    }

    // 按实体数：全局同名的 skill 算一个；MCP 按配置文件里的那一条、指令按实际文件，
    // 几个工具读到同一份只算一次。
    let mut global_names: BTreeSet<&str> = BTreeSet::new();
    let mut global_dirs: BTreeSet<&PathBuf> = BTreeSet::new();
    let mut unknown: BTreeSet<&str> = BTreeSet::new();
    let mut project_dirs: BTreeSet<&PathBuf> = BTreeSet::new();
    let mut servers: BTreeSet<(PathBuf, &str)> = BTreeSet::new();
    let mut files: BTreeSet<&PathBuf> = BTreeSet::new();
    let global = scan.global.values().map(|c| (true, c));
    let project = scan
        .project_items
        .values()
        .flat_map(|per_tool| per_tool.values())
        .map(|c| (false, c));
    for (is_global, collected) in global.chain(project) {
        for skill in &collected.skills {
            if is_global {
                global_names.insert(&skill.name);
                global_dirs.insert(&skill.real_dir);
                if skill.source.is_none() {
                    unknown.insert(&skill.name);
                }
            } else {
                project_dirs.insert(&skill.real_dir);
            }
        }
        for entry in &collected.mcp {
            servers.insert((canonical(&entry.file), &entry.key));
        }
        files.extend(collected.instructions.iter().map(|f| &f.real_path));
    }
    let assets = global_names.len()
        + project_dirs.difference(&global_dirs).count()
        + servers.len()
        + files.len();

    CheckupReport {
        since: None,
        scanned_at: scan.scanned_at.clone(),
        tools_scanned: count_u32(scan.scanned_tools.len()),
        project_dirs_scanned: count_u32(scan.projects.len()),
        sessions_read: scan.usage.sessions_read,
        assets_found: count_u32(assets),
        duplicate_copies,
        unknown_source: count_u32(unknown.len()),
        progress: CheckupProgress {
            handled: 0,
            total: count_u32(
                findings
                    .iter()
                    .filter(|f| f.status != FindingStatus::NotScanned)
                    .count(),
            ),
        },
        findings,
    }
}

/// 体检的处理进度（M1-28）：按「这条发现还在不在」结算，不比时间。还在的就是待处理；
/// 已经没了（副本都收录了）、且这份报告归并之后（`since`）有一键动作处理过它的，标成「已处理」，
/// 带上那条记录供撤销。回滚了的记录读出来是「已回滚」；重新体检是一份新报告。
///
/// `records` 是 `Journal::read` 的结果（从新到旧，已按回滚记录结算过状态）。
pub fn mark_handled(report: &mut CheckupReport, records: &[crate::journal::Record]) {
    for finding in &mut report.findings {
        if finding.status == FindingStatus::NotScanned {
            continue;
        }
        let gone = finding.action.is_empty();
        let handled = records
            .iter()
            .take_while(|r| Some(&r.id) != report.since.as_ref())
            .find(|r| {
                gone && r.finding.as_deref() == Some(finding.id.as_str())
                    && r.status == crate::journal::RecordStatus::Applied
            });
        match handled {
            Some(record) => {
                finding.status = FindingStatus::Resolved;
                finding.record = Some(record.id.clone());
            }
            None => {
                finding.status = FindingStatus::Pending;
                finding.record = None;
            }
        }
    }
    // 处理完以后新报告里可能整条没了：默认软链模式下副本都指向同一份正本，密钥迁完也没有
    // 可列的位置。按应用过的记录补回来，带撤销入口。没有体检记录时无从划界，不补。
    for record in records
        .iter()
        .take_while(|r| report.since.is_some() && Some(&r.id) != report.since.as_ref())
    {
        let Some(id) = record.finding.as_deref() else {
            continue;
        };
        // 项目页逐个服务迁密钥的记录（`secret:…`）和体检的一键迁移是同一条发现：还有待处理的
        // 就不另列，迁完了只补一条，带最后那次的撤销入口。
        let id = if id.starts_with("secret:") {
            "secret:mcp"
        } else {
            id
        };
        if record.status != crate::journal::RecordStatus::Applied
            || report.findings.iter().any(|f| f.id == id)
        {
            continue;
        }
        if let Some(finding) = handled_finding(id, record) {
            report.findings.push(finding);
            report.progress.total += 1;
        }
    }
    report.progress.handled = count_u32(
        report
            .findings
            .iter()
            .filter(|f| f.status == FindingStatus::Resolved)
            .count(),
    );
}

/// 报告里已经没有的那一条，按处理它的记录还原成「已处理」。
fn handled_finding(id: &str, record: &crate::journal::Record) -> Option<Finding> {
    let mut finding = match id.split_once(':')? {
        ("duplicate", name) if name != "repos" => {
            let mut finding = Finding::new(
                id.to_owned(),
                FindingCategory::Duplicate,
                FindingTarget::Adopt,
            );
            finding.asset = Some(name.to_owned());
            finding.kind = Some(AssetKind::Skill);
            finding.title = format!("{name} 的副本都已收录");
            finding.intro = "扫到的副本都已收录。".to_owned();
            finding
        }
        ("secret", _) => {
            let mut finding = Finding::new(
                id.to_owned(),
                FindingCategory::Secret,
                FindingTarget::SecretMigrate,
            );
            finding.kind = Some(AssetKind::Mcp);
            finding.title = record.title.clone();
            finding
        }
        _ => return None,
    };
    finding.status = FindingStatus::Resolved;
    finding.record = Some(record.id.clone());
    Some(finding)
}

/// 扫描之后目录没了的项目不再算数：去掉它和它的位置。返回这一条还要不要：只和没了的项目
/// 有关的整条去掉，还涉及全局层的留下。留下的按剩下的位置重新数；数下来不成立的（只剩一份
/// 副本、不足两个仓库）也去掉。
pub(crate) fn forget_missing_projects(finding: &mut Finding, home: &Path) -> bool {
    let (alive, gone): (Vec<ProjectId>, Vec<ProjectId>) = std::mem::take(&mut finding.projects)
        .into_iter()
        .partition(|p| Path::new(&p.0).is_dir());
    finding.projects = alive;
    if gone.is_empty() {
        return true;
    }
    let listed = !finding.locations.is_empty();
    if finding.id == "duplicate:repos" {
        // 这一条的位置就是仓库目录本身，按路径认。
        let dropped: Vec<String> = gone
            .iter()
            .map(|p| display_path(Path::new(&p.0), home))
            .collect();
        finding.locations.retain(|l| !dropped.contains(&l.path));
    } else {
        // 项目里的位置写成「项目名/相对路径」；和还在的项目重名的分不清，不动。
        let prefix = |p: &ProjectId| format!("{}/", super::project_name(Path::new(&p.0)));
        let kept: BTreeSet<String> = finding.projects.iter().map(prefix).collect();
        let dropped: Vec<String> = gone
            .iter()
            .map(prefix)
            .filter(|p| !kept.contains(p))
            .collect();
        finding
            .locations
            .retain(|l| !dropped.iter().any(|p| l.path.starts_with(p)));
    }
    if finding.project.as_ref().is_some_and(|p| gone.contains(p)) {
        finding.project = None;
    }
    if finding.projects.is_empty() {
        let global = match finding.category {
            // 这三类的入口不是项目页，就说明里面有全局层的项。
            FindingCategory::InvalidRule
            | FindingCategory::Truncated
            | FindingCategory::Unreadable => finding.target == Some(FindingTarget::Global),
            // 剩下的位置里还有两处以上、且有全局层的（`~`、绝对路径），仍然是重复。
            FindingCategory::Duplicate if finding.id != "duplicate:repos" => {
                finding.locations.len() > 1
                    && finding
                        .locations
                        .iter()
                        .any(|l| l.path.starts_with(['~', '/']))
            }
            _ => false,
        };
        if !global {
            return false;
        }
    }
    // 本来就没列位置的是「已处理」的占位，不用数。
    if !listed {
        return true;
    }
    let count = finding.locations.len();
    match finding.category {
        FindingCategory::InvalidRule => count_invalid_rules(finding, count),
        FindingCategory::Unreadable => count_unreadable(finding, count),
        FindingCategory::Secret if count == 0 => return false,
        FindingCategory::Secret => count_secrets(finding),
        FindingCategory::Duplicate if count < 2 => return false,
        FindingCategory::Duplicate if finding.id == "duplicate:repos" => count_repos(finding),
        FindingCategory::Duplicate => {
            // 剩下的都收录过了或只是仓库源目录：没有要处理的了。
            if finding
                .locations
                .iter()
                .all(|l| l.note == ADOPTED || l.note == REPO_SOURCE)
            {
                return false;
            }
            let Some(name) = finding.asset.clone() else {
                return true;
            };
            describe_duplicate(finding, &name);
            // 收录不了的那种，说明写的是原因，不动。
            if finding.ready {
                let kept = finding.intro.contains(KEPT_IN_PLACE);
                finding.intro = duplicate_intro(finding);
                if kept {
                    finding.say_files_are_kept();
                }
            }
        }
        _ => {}
    }
    true
}

/// 涉及项目、又没有一处在全局层时，入口是项目页（几个项目时让人选一个）。
fn open_in_projects(finding: &mut Finding, any_global: bool) {
    if !finding.projects.is_empty() && !any_global {
        finding.target = Some(FindingTarget::Project);
    }
}

fn count_u32(n: usize) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}

pub fn short_hash(hash: &str) -> String {
    hash.chars().take(7).collect()
}

/// 位置的写法：项目里的写成「项目名/相对路径」，其余用 `~`。
fn location_label(path: &Path, project: Option<&Path>, home: &Path) -> String {
    if let Some(root) = project
        && let Ok(rest) = path.strip_prefix(root)
    {
        let name = super::project_name(root);
        return format!("{name}/{}", rest.display());
    }
    display_path(path, home)
}

/// 都是同一个工具时是那个工具。
pub(crate) fn only_tool<'a>(tools: impl IntoIterator<Item = &'a ToolId>) -> Option<ToolId> {
    let mut all: BTreeSet<&ToolId> = tools.into_iter().collect();
    if all.len() != 1 {
        return None;
    }
    all.pop_first().cloned()
}

/// 全部 skill 副本：全局层、项目层、来源仓库。同一个实际目录只算一份。
fn all_skill_copies(scan: &Scan) -> Vec<&SkillCopy> {
    let mut seen: BTreeSet<&PathBuf> = BTreeSet::new();
    let mut out = Vec::new();
    let global = scan.global.values().flat_map(|c| c.skills.iter());
    let project = scan
        .project_items
        .values()
        .flat_map(|per_tool| per_tool.values())
        .flat_map(|c| c.skills.iter());
    for copy in global.chain(project).chain(scan.repo_skills.iter()) {
        if seen.insert(&copy.real_dir) {
            out.push(copy);
        }
    }
    out
}

/// 这一份是不是方寸在管：链到资产库、项目同步写下的实体目录，或收录时原样保留的实体目录。
fn is_managed(copy: &SkillCopy, facts: &Facts) -> bool {
    facts
        .objects
        .as_ref()
        .is_some_and(|objects| copy.real_dir.starts_with(objects))
        || facts.synced.contains(&copy.real_dir)
        || (facts.kept.get(&copy.real_dir) == Some(&copy.hash.0)
            && crate::materializer::adopt::keeps_files(copy).unwrap_or(false))
}

fn duplicates(scan: &Scan, facts: &Facts, findings: &mut Vec<Finding>, extra: &mut u32) {
    let sources: BTreeSet<&PathBuf> = scan.repo_skills.iter().map(|s| &s.dir).collect();
    let mut by_name: BTreeMap<&str, Vec<&SkillCopy>> = BTreeMap::new();
    for copy in all_skill_copies(scan) {
        by_name.entry(copy.name.as_str()).or_default().push(copy);
    }
    let mut groups: Vec<(&str, Vec<&SkillCopy>)> = by_name
        .into_iter()
        .filter(|(_, copies)| copies.len() > 1)
        .collect();
    groups.sort_by(|a, b| b.1.len().cmp(&a.1.len()).then(a.0.cmp(b.0)));

    for (name, copies) in groups {
        let installed: Vec<&SkillCopy> = copies
            .iter()
            .copied()
            .filter(|c| !sources.contains(&c.dir))
            .collect();
        // 只有仓库源目录、没有安装的副本：不是能处理的重复，多个仓库的情况另有一条。
        if installed.is_empty() {
            continue;
        }
        let unmanaged = installed.iter().filter(|c| !is_managed(c, facts)).count();

        let mut finding = Finding::new(
            format!("duplicate:{name}"),
            FindingCategory::Duplicate,
            FindingTarget::Adopt,
        );
        finding.asset = Some(name.to_owned());
        finding.kind = Some(AssetKind::Skill);
        finding.set_projects(installed.iter().map(|c| c.project.as_deref()));
        // 安装的副本全部受管：收录过了，剩下的仓库源目录不算重复。
        if unmanaged == 0 {
            // 都已收录：不算重复。占位留给「已处理」和撤销，读的时候没处理记录就去掉。
            finding.title = format!("{name} 的副本都已收录");
            finding.intro = "扫到的副本都已收录。".to_owned();
            findings.push(finding);
            continue;
        }

        finding.locations = copies
            .iter()
            .map(|copy| {
                let note = if sources.contains(&copy.dir) {
                    REPO_SOURCE
                } else if is_managed(copy, facts) {
                    ADOPTED
                } else {
                    // 和别的份比出来的说明在 `describe_duplicate` 里填。
                    ""
                };
                FindingLocation {
                    path: location_label(&copy.dir, copy.project.as_deref(), &scan.home),
                    detail: short_hash(&copy.hash.0),
                    note: note.to_owned(),
                    tone: None,
                }
            })
            .collect();
        let mergeable = describe_duplicate(&mut finding, name);
        *extra += count_u32(mergeable.saturating_sub(1));
        finding.intro = duplicate_intro(&finding);
        finding.action = "收录到资产库".to_owned();
        finding.foot = "原位置换为受管软链，Agent 读取不变，事前自动备份。".to_owned();
        findings.push(finding);
    }
}

/// 位置说明里这两种决定份数怎么算。
const REPO_SOURCE: &str = "仓库源目录";
const ADOPTED: &str = "已收录";

/// 安装的副本里（不含仓库源目录）占多数的内容哈希；一样多时取小的。
fn majority_hash(locations: &[FindingLocation]) -> String {
    let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
    for location in locations.iter().filter(|l| l.note != REPO_SOURCE) {
        *counts.entry(location.detail.as_str()).or_default() += 1;
    }
    counts
        .into_iter()
        .max_by(|a, b| a.1.cmp(&b.1).then(b.0.cmp(a.0)))
        .map(|(hash, _)| hash.to_owned())
        .unwrap_or_default()
}

/// 能合并的份数：受管的几份背后是资产库里的正本，合起来只算一份；仓库源目录不会被收录，不算。
fn mergeable_copies(locations: &[FindingLocation]) -> usize {
    let installed = locations.iter().filter(|l| l.note != REPO_SOURCE).count();
    let unmanaged = locations
        .iter()
        .filter(|l| l.note != REPO_SOURCE && l.note != ADOPTED)
        .count();
    unmanaged + usize::from(unmanaged < installed)
}

/// 按列出来的位置写每份的说明、标题和份数，返回能合并的份数。首次归并和项目目录没了以后重算
/// 共用。
fn describe_duplicate(finding: &mut Finding, name: &str) -> usize {
    let majority = majority_hash(&finding.locations);
    let same = finding
        .locations
        .iter()
        .filter(|l| l.detail == majority)
        .count();
    // 标题里的份数和分化数都按列出来的位置数。
    let listed = finding.locations.len();
    let forked = listed - same;
    for location in &mut finding.locations {
        let is_same = location.detail == majority;
        if location.note != REPO_SOURCE && location.note != ADOPTED {
            location.note = if same < 2 {
                "内容不同"
            } else if is_same {
                "相同"
            } else {
                "内容分化"
            }
            .to_owned();
        }
        location.tone = (!is_same).then_some(LocationTone::Warn);
    }
    finding.title = if same < 2 {
        format!("{name} 有 {listed} 份副本，内容各不相同")
    } else if forked > 0 {
        format!("{name} 有 {listed} 份副本，{forked} 份内容已分化")
    } else {
        format!("{name} 有 {listed} 份副本")
    };
    let mergeable = mergeable_copies(&finding.locations);
    finding.metric = Some(mergeable.to_string());
    (finding.metric_note, finding.impact) = if mergeable < 2 {
        (
            Some("份安装副本可收录".to_owned()),
            Some(format!("收录 {mergeable} 份")),
        )
    } else {
        (
            Some("份可合并为 1 份正本".to_owned()),
            Some(format!("{mergeable} 份 → 1 份")),
        )
    };
    finding.brief = if same < 2 {
        "内容各不相同".to_owned()
    } else {
        format!("{same} 份内容相同")
    };
    mergeable
}

/// 能一键收录的重复的那段说明。
fn duplicate_intro(finding: &Finding) -> String {
    let majority = majority_hash(&finding.locations);
    let repo = finding
        .locations
        .iter()
        .filter(|l| l.note == REPO_SOURCE)
        .count();
    let installed = finding.locations.len() - repo;
    let same = finding
        .locations
        .iter()
        .filter(|l| l.note != REPO_SOURCE && l.detail == majority)
        .count();
    let mergeable = mergeable_copies(&finding.locations);
    let mut intro = if mergeable < 2 {
        "存入本机资产库统一管理，原位置自动换为软链。".to_owned()
    } else if same < 2 {
        "存入本机资产库统一管理。内容不同的副本各存为一个版本，原位置自动换为软链。".to_owned()
    } else if same < installed {
        format!(
            "存入本机资产库统一管理。{same} 份相同的副本合并为同一版本，内容不同的另存为独立版本，原位置自动换为软链。"
        )
    } else {
        format!(
            "存入本机资产库统一管理。{mergeable} 份副本内容完全一致，合并为同一份正本，原位置自动换为软链。"
        )
    };
    if repo > 0 {
        intro.push_str(&format!(
            "另有 {repo} 份是本地仓库 skills/ 下的源目录，不收录。"
        ));
    }
    intro
}

/// 要收录的位置里有拷入仓库的项目时，说明里换个说法。
const LINKED_IN_PLACE: &str = "原位置自动换为软链";
const KEPT_IN_PLACE: &str = "拷入仓库的项目保留实体文件，其余位置换为软链";

impl Finding {
    pub(crate) fn say_files_are_kept(&mut self) {
        self.intro = self.intro.replace(LINKED_IN_PLACE, KEPT_IN_PLACE);
    }
}

fn repos(scan: &Scan, findings: &mut Vec<Finding>) {
    let mut by_repo: BTreeMap<&Path, BTreeSet<&str>> = BTreeMap::new();
    for copy in &scan.repo_skills {
        if let Some(root) = copy.project.as_deref() {
            by_repo
                .entry(root)
                .or_default()
                .insert(copy.hash.0.as_str());
        }
    }
    let shared: Vec<(&Path, usize)> = by_repo
        .iter()
        .filter_map(|(repo, hashes)| {
            let common = hashes
                .iter()
                .filter(|h| {
                    by_repo
                        .iter()
                        .any(|(other, hs)| other != repo && hs.contains(*h))
                })
                .count();
            (common > 0).then_some((*repo, common))
        })
        .collect();
    if shared.len() < 2 {
        return;
    }
    let locations = shared
        .iter()
        .map(|(repo, common)| FindingLocation {
            path: display_path(repo, &scan.home),
            detail: format!("{common} 个 skill"),
            note: "内容相同".to_owned(),
            tone: None,
        })
        .collect();
    let mut finding = Finding::new(
        "duplicate:repos".to_owned(),
        FindingCategory::Duplicate,
        FindingTarget::Library,
    );
    finding.set_projects(shared.iter().map(|(repo, _)| Some(*repo)));
    finding.kind = Some(AssetKind::Skill);
    finding.metric_note = Some("个仓库存着相同的 skill".to_owned());
    finding.brief = "内容相同的一批 skill".to_owned();
    finding.locations = locations;
    count_repos(&mut finding);
    finding.action = "去技能库查看 →".to_owned();
    finding.foot = "不写文件。".to_owned();
    findings.push(finding);
}

fn count_repos(finding: &mut Finding) {
    let count = finding.locations.len();
    finding.metric = Some(count.to_string());
    finding.impact = Some(format!("{count} 个仓库"));
    finding.title = format!("{count} 个仓库存放着相同的 skill");
    finding.intro = format!("同一批 skill 出现在 {count} 个仓库里。");
}

/// 全局层的一组 skill：同一来源至少 [`GROUP_MIN`] 项合成一组，其余各自一组。
pub struct GlobalGroup<'a> {
    pub label: String,
    pub source: Option<String>,
    pub members: Vec<&'a SkillCopy>,
}

/// 把一组名字写成「lark-*」这样的共同前缀，没有像样的前缀时返回 `None`。
pub fn common_prefix_label(names: &[&str]) -> Option<String> {
    let first = names.first()?;
    let mut prefix_len = first.len();
    for name in &names[1..] {
        prefix_len = first
            .chars()
            .zip(name.chars())
            .take_while(|(a, b)| a == b)
            .map(|(a, _)| a.len_utf8())
            .sum::<usize>()
            .min(prefix_len);
    }
    let prefix = &first[..prefix_len];
    let cut = prefix.rfind(['-', '_', ':'])?;
    (cut >= 2).then(|| format!("{}*", &prefix[..=cut]))
}

/// 全局层 skill 按来源分组。输入按实际目录去重过的副本。
pub fn group_global_skills<'a>(skills: &[&'a SkillCopy]) -> Vec<GlobalGroup<'a>> {
    let mut by_source: BTreeMap<&str, Vec<&'a SkillCopy>> = BTreeMap::new();
    let mut groups = Vec::new();
    for skill in skills {
        match skill.source.as_deref() {
            Some(source) if !source.is_empty() => by_source.entry(source).or_default().push(skill),
            _ => groups.push(GlobalGroup {
                label: skill.name.clone(),
                source: None,
                members: vec![skill],
            }),
        }
    }
    for (source, members) in by_source {
        if members.len() >= GROUP_MIN {
            let names: Vec<&str> = members.iter().map(|m| m.name.as_str()).collect();
            let label = common_prefix_label(&names).unwrap_or_else(|| source.to_owned());
            groups.push(GlobalGroup {
                label,
                source: Some(source.to_owned()),
                members,
            });
        } else {
            for member in members {
                groups.push(GlobalGroup {
                    label: member.name.clone(),
                    source: Some(source.to_owned()),
                    members: vec![member],
                });
            }
        }
    }
    groups
}

/// 全局税按工具分别算：同一份内容进了几个工具，每个工具各缴各的，不相加。
fn global_tax(scan: &Scan, findings: &mut Vec<Finding>) {
    // 使用数据只来自完整支持的工具；没有它的会话记录时，说不出「没人用」。
    for tool in &scan.tools {
        if !crate::global::has_usage(scan, tool) {
            continue;
        }
        if let Some(collected) = scan.global.get(tool) {
            tool_global_tax(scan, tool, &collected.skills, findings);
        }
    }
}

fn tool_global_tax(
    scan: &Scan,
    tool: &ToolId,
    installed: &[SkillCopy],
    findings: &mut Vec<Finding>,
) {
    // 同一份实际目录、同名的两份都只算一次。
    let mut dirs: BTreeSet<&PathBuf> = BTreeSet::new();
    let mut names: BTreeSet<&str> = BTreeSet::new();
    let skills: Vec<&SkillCopy> = installed
        .iter()
        .filter(|s| !s.disable_model_invocation && s.disabled_by.is_none())
        .filter(|s| dirs.insert(&s.real_dir) && names.insert(&s.name))
        .collect();
    let used_by = |skill: &SkillCopy| -> BTreeSet<PathBuf> {
        scan.usage
            .projects_using(tool, AssetKind::Skill, &skill.name)
            .into_keys()
            .collect()
    };
    let tool_name = scan.tool_name(tool).to_owned();
    let tax = |id: String| {
        let mut finding = Finding::new(id, FindingCategory::GlobalTax, FindingTarget::Global);
        finding.tool = Some(tool.clone());
        finding.kind = Some(AssetKind::Skill);
        finding.action = "去全局页清理".to_owned();
        finding
    };

    let mut never_used: Vec<&SkillCopy> = Vec::new();
    for group in group_global_skills(&skills) {
        let projects: BTreeSet<PathBuf> = group.members.iter().flat_map(|m| used_by(m)).collect();
        if group.members.len() == 1 {
            if projects.is_empty() {
                never_used.push(group.members[0]);
            }
            continue;
        }
        if projects.len() > RARELY_USED_MAX {
            continue;
        }
        let resident: u32 = group.members.iter().map(|m| m.resident.0).sum();
        let shown: Vec<&str> = group
            .members
            .iter()
            .take(3)
            .map(|m| m.name.as_str())
            .collect();
        let users: Vec<String> = projects.iter().map(|p| super::project_name(p)).collect();
        let mut finding = tax(format!("global-tax:{}:{}", tool.0, group.label));
        finding.metric = Some(format_k(TokenEstimate(resident)));
        finding.metric_note = Some("每个项目都常驻（估算）".to_owned());
        finding.impact = Some(format!("每个项目 −{}", format_k(TokenEstimate(resident))));
        finding.brief = if users.is_empty() {
            "近 30 天没有项目用到".to_owned()
        } else {
            format!("只有 {} 用到", users.join("、"))
        };
        finding.title = format!(
            "{tool_name}：{} 个 {} skill 加载进了每一个项目",
            group.members.len(),
            group.label
        );
        finding.intro = format!(
            "来源 {}。名称与描述常驻每个项目的上下文，近 30 天{}。",
            group.source.as_deref().unwrap_or("未知"),
            if users.is_empty() {
                "没有项目触发过".to_owned()
            } else {
                format!("只有 {} 触发过", users.join("、"))
            }
        );
        finding.locations = vec![
            FindingLocation {
                path: format!("{} …", shown.join(" · ")),
                detail: format!("{} 项", group.members.len()),
                note: format!("常驻 {}（估算）", format_k(TokenEstimate(resident))),
                tone: Some(LocationTone::Muted),
            },
            FindingLocation {
                path: "用到它的项目".to_owned(),
                detail: format!("{} / {}", users.len(), scan.projects.len()),
                note: if users.is_empty() {
                    "无".to_owned()
                } else {
                    users.join("、")
                },
                tone: None,
            },
        ];
        finding.foot = "估算值。全局软链移除前自动快照。".to_owned();
        findings.push(finding);
    }

    if !never_used.is_empty() {
        let resident: u32 = never_used.iter().map(|m| m.resident.0).sum();
        let mut finding = tax(format!("global-tax:{}:never-used", tool.0));
        finding.metric = Some(format_k(TokenEstimate(resident)));
        finding.metric_note = Some("近 30 天没人用".to_owned());
        finding.impact = Some(format!("每个项目 −{}", format_k(TokenEstimate(resident))));
        finding.brief = "近 30 天没有项目用到".to_owned();
        finding.title = format!(
            "{tool_name}：{} 个全局 skill 近 30 天没有项目用到",
            never_used.len()
        );
        finding.intro = format!(
            "它们的名称与描述常驻每个项目，合计约 {}（估算）。依据本机会话记录近 30 天的触发情况，不上传。",
            format_k(TokenEstimate(resident))
        );
        finding.locations = never_used
            .iter()
            .map(|skill| FindingLocation {
                path: display_path(&skill.dir, &scan.home),
                detail: format_k(skill.resident),
                note: "从未使用".to_owned(),
                tone: Some(LocationTone::Warn),
            })
            .collect();
        finding.foot = "资产库保留正本，可在「时光机」回滚。".to_owned();
        findings.push(finding);
    }
}

/// 只比较检测到的工具：没装的工具读不读得到全局项不是问题。
fn inconsistent(scan: &Scan, facts: &Facts, findings: &mut Vec<Finding>) {
    let names_by_tool: BTreeMap<_, BTreeSet<&str>> = scan
        .global
        .iter()
        .filter(|(tool, _)| scan.skill_tools.contains(*tool) && facts.detected.contains(*tool))
        .map(|(tool, c)| (tool, c.skills.iter().map(|s| s.name.as_str()).collect()))
        .collect();
    if names_by_tool.len() < 2 {
        return;
    }
    let all: BTreeSet<&str> = names_by_tool.values().flatten().copied().collect();
    if all.is_empty() || names_by_tool.values().all(|names| names.len() == all.len()) {
        return;
    }
    let locations = scan
        .global
        .iter()
        .filter(|(tool, _)| names_by_tool.contains_key(*tool))
        .map(|(tool, collected)| {
            let have = names_by_tool[tool].len();
            let dirs: BTreeSet<String> = collected
                .skills
                .iter()
                .filter_map(|s| s.dir.parent().map(|p| display_path(p, &scan.home)))
                .collect();
            FindingLocation {
                path: format!(
                    "{}  {}",
                    scan.tool_name(tool),
                    dirs.into_iter().collect::<Vec<_>>().join(" · ")
                ),
                detail: format!("{have} / {}", all.len()),
                note: if have == all.len() {
                    "齐全".to_owned()
                } else {
                    format!("缺 {}", all.len() - have)
                },
                tone: (have < all.len()).then_some(LocationTone::Warn),
            }
        })
        .collect();
    // 列表右边写缺得最多的那个工具，例如「Codex 缺 28」。
    let worst = names_by_tool
        .iter()
        .min_by_key(|(_, names)| names.len())
        .map(|(tool, names)| format!("{} 缺 {}", scan.tool_name(tool), all.len() - names.len()));
    let mut finding = Finding::new(
        "inconsistent:global-skills".to_owned(),
        FindingCategory::Inconsistent,
        FindingTarget::Global,
    );
    finding.kind = Some(AssetKind::Skill);
    finding.metric = Some(all.len().to_string());
    finding.metric_note = Some("个全局 skill 分发不齐".to_owned());
    finding.impact = worst;
    finding.brief = format!("{} 个工具各拿到一部分", names_by_tool.len());
    finding.title = format!("{} 个全局 skill 在各工具间分发不齐", all.len());
    finding.intro = format!(
        "各工具的全局层合起来有 {} 个 skill，每个工具实际读到的数量不同。",
        all.len()
    );
    finding.locations = locations;
    finding.action = "去全局页查看 →".to_owned();
    finding.foot = "推荐做法：把全局层瘦身后再统一分发。".to_owned();
    findings.push(finding);
}

fn detached(scan: &Scan, findings: &mut Vec<Finding>) {
    for lock in &scan.locks {
        let Ok(entries) = fs::read_dir(&lock.dir) else {
            continue;
        };
        let mut on_disk: BTreeSet<String> = BTreeSet::new();
        let mut newest: Option<Timestamp> = None;
        for entry in entries.flatten() {
            if !entry.path().join("SKILL.md").is_file() {
                continue;
            }
            on_disk.insert(entry.file_name().to_string_lossy().into_owned());
            if let Ok(modified) = entry.metadata().and_then(|m| m.modified()) {
                let at = Timestamp::from_system_time(modified);
                if newest.as_ref().is_none_or(|n| at > *n) {
                    newest = Some(at);
                }
            }
        }
        let in_lock: BTreeSet<String> = lock.sources.keys().cloned().collect();
        let only_lock: Vec<&String> = in_lock.difference(&on_disk).collect();
        let only_disk: Vec<&String> = on_disk.difference(&in_lock).collect();
        let stale = match (&lock.modified, &newest) {
            (Some(lock_at), Some(dir_at)) => dir_at > lock_at,
            _ => false,
        };
        if only_lock.is_empty() && only_disk.is_empty() {
            continue;
        }
        let day = |t: &Option<Timestamp>| -> String {
            t.as_ref()
                .map(|t| t.0.get(5..10).unwrap_or("").to_owned())
                .unwrap_or_default()
        };
        let mut intro = format!(
            "锁里 {} 项，目录里 {} 项：{} 项只在锁里，{} 项只在目录里。",
            in_lock.len(),
            on_disk.len(),
            only_lock.len(),
            only_disk.len()
        );
        if stale {
            intro.push_str(&format!(
                "锁文件最后修改于 {}，目录 {} 还在变动。",
                day(&lock.modified),
                day(&newest)
            ));
        }
        let mut locations = vec![
            FindingLocation {
                path: display_path(&lock.path, &scan.home),
                detail: day(&lock.modified),
                note: if stale { "过期" } else { "锁" }.to_owned(),
                tone: stale.then_some(LocationTone::Warn),
            },
            FindingLocation {
                path: format!("{}/", display_path(&lock.dir, &scan.home)),
                detail: day(&newest),
                note: "实际状态".to_owned(),
                tone: None,
            },
        ];
        for name in &only_lock {
            locations.push(FindingLocation {
                path: (*name).clone(),
                detail: "只在锁里".to_owned(),
                note: "目录里没有".to_owned(),
                tone: Some(LocationTone::Warn),
            });
        }
        for name in &only_disk {
            locations.push(FindingLocation {
                path: (*name).clone(),
                detail: "只在目录里".to_owned(),
                note: "未收录".to_owned(),
                tone: Some(LocationTone::Muted),
            });
        }
        let mut finding = Finding::new(
            format!("detached:{}", lock.path.display()),
            FindingCategory::Detached,
            FindingTarget::Global,
        );
        finding.metric = Some((only_lock.len() + only_disk.len()).to_string());
        finding.metric_note = Some("项锁和目录对不上".to_owned());
        finding.impact = Some(format!("{} 项对不上", only_lock.len() + only_disk.len()));
        finding.brief = "锁和目录对不上".to_owned();
        finding.title = "全局锁文件与实际目录不一致".to_owned();
        finding.intro = intro;
        finding.locations = locations;
        finding.action = "去全局页查看 →".to_owned();
        finding.foot = "不写文件。".to_owned();
        findings.push(finding);
    }
}

/// 看起来像明文密钥。判断挪到了 `secrets`（资产库入库也要用），这里转出。
pub use crate::secrets::looks_like_secret;

/// git 里提交过没有（按 `HEAD` 判断）。不是 git 仓库、还没提交过都算没有。
fn committed(file: &Path) -> bool {
    let (Some(dir), Some(name)) = (file.parent(), file.file_name()) else {
        return false;
    };
    Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(["cat-file", "-e"])
        .arg(format!("HEAD:./{}", name.to_string_lossy()))
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
}

/// 一类明文位置：哪些项目配置里的哪些字段。只记位置，从不带值。
fn secret_locations(
    scan: &Scan,
    fields: impl Fn(&McpEntry) -> Vec<String>,
) -> (Vec<FindingLocation>, BTreeSet<PathBuf>) {
    // 按 (canonical_path, entry.key, field_path) 去重（QA-11），防止同一 `.mcp.json` 被多个适配器重复计数。
    let mut seen: BTreeSet<(PathBuf, String, String)> = BTreeSet::new();
    let mut in_head: BTreeMap<PathBuf, bool> = BTreeMap::new();
    let mut locations = Vec::new();
    let mut roots: BTreeSet<PathBuf> = BTreeSet::new();
    for (root, per_tool) in &scan.project_items {
        for collected in per_tool.values() {
            for entry in collected.mcp.iter().filter(|m| m.scope == Scope::Project) {
                if is_gitignored(root, &entry.file) {
                    continue;
                }
                let canon_file = canonical(&entry.file);
                for field_path in fields(entry) {
                    if !seen.insert((canon_file.clone(), entry.key.clone(), field_path.clone())) {
                        continue;
                    }
                    let tracked = *in_head
                        .entry(canon_file.clone())
                        .or_insert_with(|| committed(&entry.file));
                    roots.insert(root.clone());
                    locations.push(FindingLocation {
                        path: location_label(&entry.file, entry.project.as_deref(), &scan.home),
                        detail: format!("{}.{field_path}", entry.key),
                        note: if tracked {
                            COMMITTED_PLAINTEXT
                        } else {
                            "明文 · 未提交"
                        }
                        .to_owned(),
                        tone: Some(LocationTone::Warn),
                    });
                }
            }
        }
    }
    (locations, roots)
}

const COMMITTED_PLAINTEXT: &str = "明文 · 已提交";

/// 两类密钥发现的标题、指标和影响，按列出来的位置数。
fn count_secrets(finding: &mut Finding) {
    let count = finding.locations.len();
    let tracked = finding
        .locations
        .iter()
        .filter(|l| l.note == COMMITTED_PLAINTEXT)
        .count();
    finding.metric = Some(count.to_string());
    finding.impact = Some(format!("{count} 处"));
    let (title, note) = if finding.id == "secret-inline:mcp" {
        (
            format!("{count} 处 MCP 启动参数或地址里有明文凭据"),
            "处明文凭据",
        )
    } else if tracked == count {
        (
            format!("{count} 处已提交的 MCP 配置里有明文密钥"),
            "处已提交的明文",
        )
    } else if tracked == 0 {
        (
            format!("{count} 处项目 MCP 配置里有明文密钥，尚未提交"),
            "处明文",
        )
    } else {
        (
            format!("{count} 处项目 MCP 配置里有明文密钥，其中 {tracked} 处已提交"),
            "处明文",
        )
    };
    finding.title = title;
    finding.metric_note = Some(note.to_owned());
}

fn secrets(scan: &Scan, findings: &mut Vec<Finding>) {
    // `env`、请求头与 `oauth.clientSecret`（G2 / 规则 9）：能迁进钥匙串的。
    let (locations, roots) = secret_locations(scan, |entry| {
        entry
            .plaintext_secret_fields()
            .into_iter()
            .map(|(field, _)| field)
            .collect()
    });
    if !locations.is_empty() {
        let mut finding = Finding::new(
            "secret:mcp".to_owned(),
            FindingCategory::Secret,
            FindingTarget::SecretMigrate,
        );
        finding.set_projects(roots.iter().map(|r| Some(r.as_path())));
        finding.kind = Some(AssetKind::Mcp);
        finding.brief = "只记位置，不读出值".to_owned();
        finding.intro =
            "在项目的 MCP 配置中找到了像密钥的值。只记位置，不读出、不上传值本身。".to_owned();
        finding.locations = locations;
        count_secrets(&mut finding);
        finding.action = "迁入钥匙串".to_owned();
        finding.foot = "配置里改为环境变量引用，值存进 macOS 钥匙串。".to_owned();
        findings.push(finding);
    }

    // 启动参数和地址里的凭据迁移动不了，单列，不给一键动作。
    let (locations, roots) = secret_locations(scan, McpEntry::inline_secret_fields);
    if locations.is_empty() {
        return;
    }
    let mut finding = Finding::new(
        "secret-inline:mcp".to_owned(),
        FindingCategory::Secret,
        FindingTarget::Project,
    );
    finding.set_projects(roots.iter().map(|r| Some(r.as_path())));
    finding.kind = Some(AssetKind::Mcp);
    finding.brief = "只记位置，不读出值".to_owned();
    finding.intro =
        "项目 MCP 配置的启动参数或地址里直接写了凭据。只记位置，不读出、不上传值本身。".to_owned();
    finding.locations = locations;
    count_secrets(&mut finding);
    finding.action = "查看配置所在项目 →".to_owned();
    finding.foot = "不能自动迁移：请手动改成环境变量引用。".to_owned();
    findings.push(finding);
}

/// 缺少 frontmatter 或 `trigger` 非法的 Antigravity 规则文件（G1）：静默丢弃不加载，收进体检/收件箱。
fn invalid_rules(scan: &Scan, findings: &mut Vec<Finding>) {
    let mut seen: BTreeSet<PathBuf> = BTreeSet::new();
    let mut broken: Vec<&InstructionFile> = Vec::new();
    for file in all_instructions(scan) {
        if file.rule_trigger == Some(RuleTrigger::Invalid) && seen.insert(file.real_path.clone()) {
            broken.push(file);
        }
    }
    if broken.is_empty() {
        return;
    }
    let locations: Vec<FindingLocation> = broken
        .iter()
        .map(|file| FindingLocation {
            path: location_label(&file.path, file.project.as_deref(), &scan.home),
            detail: file
                .invalid_reason
                .clone()
                .unwrap_or_else(|| "trigger 字段缺失或无效".to_owned()),
            note: "未加载".to_owned(),
            tone: Some(LocationTone::Warn),
        })
        .collect();
    let count = locations.len();
    let mut finding = Finding::new(
        "invalid-rule:antigravity".to_owned(),
        FindingCategory::InvalidRule,
        FindingTarget::Global,
    );
    finding.set_projects(broken.iter().map(|f| f.project.as_deref()));
    open_in_projects(&mut finding, broken.iter().any(|f| f.project.is_none()));
    finding.tool = only_tool(broken.iter().map(|f| &f.tool));
    finding.kind = Some(AssetKind::Instruction);
    finding.metric_note = Some("份规则未生效".to_owned());
    finding.brief = "缺少或写错了 frontmatter 的 trigger 字段".to_owned();
    count_invalid_rules(&mut finding, count);
    finding.intro = "这些规则文件缺少 YAML frontmatter 或 trigger 值无效（仅支持 always_on / model_decision / glob / manual），Antigravity 会静默忽略它们。"
        .to_owned();
    finding.locations = locations;
    finding.action = "查看规则文件".to_owned();
    finding.foot = "补充合法的 frontmatter trigger 后即可生效。".to_owned();
    findings.push(finding);
}

fn count_invalid_rules(finding: &mut Finding, count: usize) {
    finding.metric = Some(count.to_string());
    finding.impact = Some(format!("{count} 份未加载"));
    finding.title = format!("{count} 份规则文件配置有误，不会被加载");
}

fn all_instructions(scan: &Scan) -> impl Iterator<Item = &InstructionFile> {
    let global = scan.global.values().flat_map(|c| c.instructions.iter());
    let project = scan
        .project_items
        .values()
        .flat_map(|per_tool| per_tool.values())
        .flat_map(|c| c.instructions.iter());
    global.chain(project)
}

/// 超过大小上限的指令文件，一个文件一条。只算检测到的工具：没装的工具的上限不是问题。
fn truncated(scan: &Scan, facts: &Facts, findings: &mut Vec<Finding>) {
    let mut by_file: BTreeMap<&Path, Vec<&InstructionFile>> = BTreeMap::new();
    for file in all_instructions(scan) {
        if file.truncated && facts.detected.contains(&file.tool) {
            by_file.entry(&file.real_path).or_default().push(file);
        }
    }
    for (real_path, readers) in by_file {
        let file = readers[0];
        let tools: BTreeSet<&str> = readers.iter().map(|f| scan.tool_name(&f.tool)).collect();
        let tools = tools.into_iter().collect::<Vec<_>>().join("、");
        let hash = crate::scanner::fsutil::hash_bytes(real_path.to_string_lossy().as_bytes());
        let mut finding = Finding::new(
            format!("trunc:{}:{}", short_hash(&hash.0), file.name),
            FindingCategory::Truncated,
            FindingTarget::Global,
        );
        finding.set_projects(readers.iter().map(|f| f.project.as_deref()));
        open_in_projects(&mut finding, readers.iter().any(|f| f.project.is_none()));
        finding.tool = only_tool(readers.iter().map(|f| &f.tool));
        finding.asset = Some(file.name.clone());
        finding.kind = Some(AssetKind::Instruction);
        finding.title = format!("{} 超过指令大小上限", file.name);
        finding.intro = format!("{tools} 读它时超过大小上限，超出部分不加载。");
        finding.locations = vec![FindingLocation {
            path: location_label(&file.path, file.project.as_deref(), &scan.home),
            detail: format!("{} B", file.bytes),
            note: "超出部分不加载".to_owned(),
            tone: Some(LocationTone::Warn),
        }];
        finding.impact = Some("尾部不加载".to_owned());
        finding.brief = format!("{tools} 只加载前面一部分");
        finding.action = "查看指令文件".to_owned();
        finding.foot = "拆成按需加载的规则或 skill。".to_owned();
        findings.push(finding);
    }
}

/// 在那里但读不出来的文件：列路径和原因，不带内容。
fn unreadable(scan: &Scan, findings: &mut Vec<Finding>) {
    if scan.unreadable.is_empty() {
        return;
    }
    let project_of = |path: &Path| -> Option<&Path> {
        scan.projects
            .iter()
            .map(|p| p.root.as_path())
            .filter(|root| path.starts_with(root))
            .max_by_key(|root| root.as_os_str().len())
    };
    let count = scan.unreadable.len();
    let mut finding = Finding::new(
        "unreadable:files".to_owned(),
        FindingCategory::Unreadable,
        FindingTarget::Global,
    );
    finding.set_projects(scan.unreadable.keys().map(|path| project_of(path)));
    open_in_projects(
        &mut finding,
        scan.unreadable
            .keys()
            .any(|path| project_of(path).is_none()),
    );
    finding.metric_note = Some("个文件读不出来".to_owned());
    finding.brief = "里面的配置和 skill 没有计入".to_owned();
    count_unreadable(&mut finding, count);
    finding.intro = "这些文件存在但读不出来，里面的内容没有计入这份报告。".to_owned();
    finding.locations = scan
        .unreadable
        .iter()
        .map(|(path, reason)| FindingLocation {
            path: location_label(path, project_of(path), &scan.home),
            detail: (*reason).to_owned(),
            note: "读不出来".to_owned(),
            tone: Some(LocationTone::Warn),
        })
        .collect();
    finding.action = "查看文件位置".to_owned();
    finding.foot = "修好之后重新体检。".to_owned();
    findings.push(finding);
}

fn count_unreadable(finding: &mut Finding, count: usize) {
    finding.metric = Some(count.to_string());
    finding.impact = Some(format!("{count} 个"));
    finding.title = format!("{count} 个文件读不出来");
}

/// 「6.4k」这样的写法。
pub fn format_k(tokens: TokenEstimate) -> String {
    if tokens.0 > 0 && tokens.0 < 50 {
        return "<0.1k".to_owned();
    }
    let tenths = (u64::from(tokens.0) + 50) / 100;
    format!("{}.{}k", tenths / 10, tenths % 10)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prefix_label_needs_a_separator() {
        assert_eq!(
            common_prefix_label(&["lark-doc", "lark-base", "lark-im"]).as_deref(),
            Some("lark-*")
        );
        assert_eq!(common_prefix_label(&["pdf", "pptx"]), None);
    }

    #[test]
    fn secret_detection_ignores_references() {
        assert!(looks_like_secret("GITHUB_TOKEN", "ghp_abcdefghijklmnop"));
        assert!(looks_like_secret("API_KEY", "abcdefghijklmnop"));
        assert!(!looks_like_secret("GITHUB_TOKEN", "${GITHUB_TOKEN}"));
        assert!(!looks_like_secret("GITHUB_TOKEN", "secret:github-token"));
        assert!(!looks_like_secret("LOG_LEVEL", "debug-verbose-mode"));
    }

    #[test]
    fn format_k_uses_one_decimal() {
        assert_eq!(format_k(TokenEstimate(6400)), "6.4k");
        assert_eq!(format_k(TokenEstimate(250)), "0.3k");
        assert_eq!(format_k(TokenEstimate(30)), "<0.1k");
        assert_eq!(format_k(TokenEstimate(0)), "0.0k");
    }
}
