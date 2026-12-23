//! 待处理只有一个来源：体检报告的 `findings`。收件箱、侧栏、项目角标、菜单栏都从这里数。
//!
//! - 扫描得出的发现随扫描缓存（[`Kernel::diagnose`]）。
//! - 「本地已改」「可更新」「同名冲突」每次读时现查（[`Kernel::live_report`]），不进缓存；
//!   漂移和上游状态都走已有的缓存读法，不联网。

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use super::Kernel;
use super::upstream::{LockCache, UpstreamState};
use crate::manifest::Lock;
use crate::materializer::ledger::{Adopted, Ledger, PathKind};
use crate::model::{AssetKind, Scope, ToolId};
use crate::paths::shell_quote;
use crate::registry::RegisteredProject;
use crate::scanner::fsutil::{canonical, hash_bytes};
use crate::scanner::{
    CheckupReport, Facts, Finding, FindingCategory, FindingLocation, FindingStatus, FindingTarget,
    LocationTone, ProjectInfo, Scan, SkillCopy, only_tool, short_hash,
};

/// 一个读到它就说明这个目录是项目的项目层位置。
const PROJECT_FILES: &[&str] = &[crate::paths::MANIFEST_FILE, crate::paths::LOCK_FILE];

/// 能原样写进命令行、并且会被当成资产名的参数。以 `-` 打头会被当成选项，
/// 像路径的会被命令行拒绝。
fn is_asset_argument(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with(['-', '~', '.'])
        && !name.contains(['/', '\\'])
        && !name.starts_with("file:")
}

/// 命令行里处理或查看这一条的命令（R6.2-02）。照抄能运行才给：要用户挑资产的、命令行
/// 做不到的、要进项目目录跑却涉及几个项目的，都为空。参数照 `fangcun-cli` 的定义。
fn command_for(finding: &Finding) -> Option<String> {
    if finding.status != FindingStatus::Pending {
        return None;
    }
    let asset = shell_quote(finding.asset.as_deref().filter(|a| is_asset_argument(a))?);
    let in_project = |rest: String| {
        let root = Path::new(&finding.project.as_ref()?.0);
        // 命令行把最近的带 `.git` 的上层目录当项目根；对不上时命令会落到别处。
        let used = root.ancestors().find(|d| d.join(".git").exists());
        (used.unwrap_or(root) == root).then(|| {
            let dir = shell_quote(&root.display().to_string());
            format!("cd {dir} && {rest}")
        })
    };
    match finding.category {
        FindingCategory::Duplicate if finding.ready => Some(format!("fangcun adopt {asset}")),
        FindingCategory::Drift => in_project(format!("fangcun drift {asset}")),
        FindingCategory::Conflict => in_project(format!("fangcun why {asset}")),
        // 只看差异时不分项目。
        FindingCategory::Update => Some(format!("fangcun update {asset} --dry-run")),
        _ => None,
    }
}

fn id_part(text: &str) -> String {
    short_hash(&hash_bytes(text.as_bytes()).0)
}

pub(super) fn pending_of(report: &CheckupReport) -> impl Iterator<Item = &Finding> {
    report
        .findings
        .iter()
        .filter(|f| f.status == FindingStatus::Pending)
}

pub(super) fn count_u32(n: usize) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}

impl Kernel {
    /// 这台机器上检测到的工具。
    pub(super) fn detected_tools(&self) -> BTreeSet<ToolId> {
        let dirs = self
            .command_dirs
            .clone()
            .unwrap_or_else(|| crate::adapter::command_dirs(&self.user_home));
        self.adapters
            .iter()
            .filter(|a| {
                crate::adapter::detect(a, &self.user_home, &dirs)
                    == crate::adapter::Detection::Detected
            })
            .map(|a| a.tool.id.clone())
            .collect()
    }

    /// 要扫的项目目录：全部已登记的，加上调用方给的目录里确实像项目的。
    /// 命令行把当前目录传进来，只是在那里运行不算：要有项目层的资产或清单。
    pub(super) fn scan_roots(&self, registered: &[RegisteredProject]) -> Vec<PathBuf> {
        let mut roots: Vec<PathBuf> = self
            .extra_projects
            .iter()
            .filter(|dir| {
                let root = crate::scanner::project_root(dir, &self.user_home)
                    .unwrap_or_else(|| dir.to_path_buf());
                self.has_project_assets(&root)
            })
            .cloned()
            .collect();
        roots.extend(registered.iter().map(|p| p.path.clone()));
        roots
    }

    /// 项目层有没有任何一个工具会读的东西，或方寸的清单。
    fn has_project_assets(&self, root: &Path) -> bool {
        if canonical(root) == canonical(&self.user_home) {
            return false;
        }
        if PROJECT_FILES.iter().any(|f| root.join(f).exists()) || root.join("skills").is_dir() {
            return true;
        }
        // 项目层的 MCP 配置在这儿就算：内容坏了读不出服务，也要扫到它才能列出来。
        let has_mcp_file = self.adapters.iter().any(|adapter| {
            adapter
                .mcp
                .iter()
                .filter_map(|l| crate::adapter::expand(&l.file, &self.user_home, Some(root)))
                .any(|p| p.starts_with(root) && p.is_file())
        });
        if has_mcp_file {
            return true;
        }
        let locks = crate::scanner::read_locks(self.adapters.iter(), &self.user_home);
        self.adapters.iter().any(|adapter| {
            let found = crate::scanner::collect(
                adapter,
                &self.user_home,
                crate::scanner::Reach::Project(root),
                &locks,
            );
            // 指令文件会向上层目录找，上层的不算这个目录的。
            found.skills.iter().any(|s| s.dir.starts_with(root))
                || found.instructions.iter().any(|f| f.path.starts_with(root))
                || found
                    .mcp
                    .iter()
                    .any(|m| m.scope != Scope::Global && m.project.as_deref() == Some(root))
                || !found.observed.is_empty()
        })
    }

    /// 从一次扫描归并出可缓存的发现。
    pub(super) fn diagnose(&self, scan: &Scan) -> CheckupReport {
        let mut facts = Facts {
            detected: self.detected_tools(),
            objects: Some(canonical(&self.home.library_dir().join("objects"))),
            ..Facts::default()
        };
        if let Ok(adopted) = Adopted::load(&self.home) {
            facts.kept = adopted
                .links
                .into_iter()
                .filter(|l| l.kept)
                .map(|l| (l.path, l.hash))
                .collect();
        }
        for project in crate::registry::load(&self.home).unwrap_or_default() {
            let Ok(ledger) = Ledger::load(&self.home, &project.path) else {
                continue;
            };
            facts.synced.extend(
                ledger
                    .paths
                    .iter()
                    .filter(|p| p.kind == PathKind::SkillDir)
                    .map(|p| canonical(&project.path.join(&p.path))),
            );
        }
        let mut report = crate::scanner::diagnose(scan, &facts);
        self.settle_duplicates(scan, &mut report);
        report
    }

    /// 缓存的报告加上处理进度和现查的几类。所有「待处理数」都从它的结果里数。
    pub(super) fn live_report(&self, scan: &Scan, cached: &CheckupReport) -> CheckupReport {
        let mut report = self.with_progress(cached.clone());
        // 扫描之后目录没了的项目不再算数；涉及的项目剔空了，整条才去掉。
        report.findings.retain_mut(|f| {
            if f.projects.is_empty() {
                return true;
            }
            f.projects.retain(|p| Path::new(&p.0).is_dir());
            !f.projects.is_empty()
        });
        for finding in &mut report.findings {
            // 一键收录不了的重复，入口是资产库。
            if finding.category == FindingCategory::Duplicate && !finding.ready {
                finding.target = Some(FindingTarget::Library);
            }
        }
        let registered = crate::registry::load(&self.home).unwrap_or_default();
        // 已登记且目录还在的项目，同一个实际目录只看一次。
        let mut seen = BTreeSet::new();
        let projects: Vec<&ProjectInfo> = scan
            .projects
            .iter()
            .filter(|p| crate::registry::contains(&registered, &p.root) && p.root.is_dir())
            .filter(|p| seen.insert(canonical(&p.root)))
            .collect();
        report.findings.extend(self.drift_findings(&projects));
        report.findings.extend(self.update_findings(&projects));
        report
            .findings
            .extend(self.conflict_findings(scan, &projects));
        for finding in &mut report.findings {
            finding.command = command_for(finding);
        }
        report.progress.total = count_u32(
            report
                .findings
                .iter()
                .filter(|f| f.status != FindingStatus::NotScanned)
                .count(),
        );
        report
    }

    /// 本地已改：每个项目每项一条。
    fn drift_findings(&self, projects: &[&ProjectInfo]) -> Vec<Finding> {
        let drifts = self.ensure_drifts_for_read().unwrap_or_default();
        let mut out = Vec::new();
        for project in projects {
            let Some(found) = drifts.get(&canonical(&project.root)) else {
                continue;
            };
            let root = project.root.display().to_string();
            let mut seen = BTreeSet::new();
            for drifted in found.iter().filter(|d| seen.insert(d.asset.as_str())) {
                let asset = &drifted.asset;
                let mut finding = Finding::new(
                    format!("drift:{}:{asset}", id_part(&root)),
                    FindingCategory::Drift,
                    FindingTarget::Drift,
                );
                finding.asset = Some(asset.clone());
                finding.kind = Some(AssetKind::Skill);
                finding.set_projects([Some(project.root.as_path())]);
                finding.title = format!("{asset} 的本地文件被修改");
                finding.intro =
                    format!("{} 里的 {} 与锁定版本不一致。", project.name, drifted.path);
                finding.locations = vec![FindingLocation {
                    path: format!("{}/{}", project.name, drifted.path),
                    detail: short_hash(&drifted.current.0),
                    note: "本地已改".to_owned(),
                    tone: Some(LocationTone::Warn),
                }];
                finding.impact = Some("本地已改".to_owned());
                finding.brief = project.name.clone();
                finding.action = "处理本地改动".to_owned();
                finding.foot = "写回源仓库、还原锁定版或转为项目独立文件。".to_owned();
                out.push(finding);
            }
        }
        out
    }

    /// 可更新：上次上游检查的结果。同一项资产（同一来源）在几个项目里可更新时合成一条。
    fn update_findings(&self, projects: &[&ProjectInfo]) -> Vec<Finding> {
        let upstream = UpstreamState::load(&self.home).unwrap_or_default();
        if upstream.entries.is_empty() {
            return Vec::new();
        }
        let mut locks = LockCache::default();
        type Behind<'a> = Vec<(&'a ProjectInfo, String, String)>;
        let mut groups: BTreeMap<(String, String), Behind<'_>> = BTreeMap::new();
        for project in projects {
            let Ok(Some(lock)) = Lock::load(&project.root) else {
                continue;
            };
            let names: Vec<String> = lock.skills.keys().cloned().collect();
            locks.insert(&project.root, Some(lock));
            for asset in names {
                let Some(entry) = upstream.for_project_cached(&project.root, &asset, &mut locks)
                else {
                    continue;
                };
                let from = short_hash(entry.from_commit.as_deref().unwrap_or(&entry.from_hash));
                groups
                    .entry((asset, entry.source.clone()))
                    .or_default()
                    .push((project, from, short_hash(&entry.to_commit)));
            }
        }
        groups
            .into_iter()
            .map(|((asset, source), behind)| {
                let mut finding = Finding::new(
                    format!("update:{}:{asset}", id_part(&source)),
                    FindingCategory::Update,
                    FindingTarget::Upgrade,
                );
                let names: Vec<&str> = behind.iter().map(|(p, ..)| p.name.as_str()).collect();
                finding.set_projects(behind.iter().map(|(p, ..)| Some(p.root.as_path())));
                if let [(only, ..)] = behind.as_slice() {
                    finding.title = format!("{asset} 有新版本");
                    finding.brief = only.name.clone();
                } else {
                    finding.title = format!("{asset} 有新版本，{} 个项目可更新", behind.len());
                    finding.brief = names.join("、");
                }
                finding.intro = format!("来源 {source}。停在旧版本的项目：{}。", names.join("、"));
                finding.locations = behind
                    .iter()
                    .map(|(project, from, to)| FindingLocation {
                        path: project.name.clone(),
                        detail: format!("{from} → {to}"),
                        note: "可更新".to_owned(),
                        tone: Some(LocationTone::Info),
                    })
                    .collect();
                finding.impact = Some(format!("{} 个项目", behind.len()));
                finding.asset = Some(asset);
                finding.kind = Some(AssetKind::Skill);
                finding.action = "审阅更新".to_owned();
                finding.foot = "先看差异，再加入同步计划。".to_owned();
                finding
            })
            .collect()
    }

    /// 同名冲突：项目层与全局层有同名、内容不同的 skill，按工具规则项目层那一份没能盖过全局
    /// （或两份都加载）。和全局页的判断同一套（4.3、D-19）。
    fn conflict_findings(&self, scan: &Scan, projects: &[&ProjectInfo]) -> Vec<Finding> {
        let detected = self.detected_tools();
        let live = |copy: &&SkillCopy| copy.disabled_by.is_none();
        let mut out = Vec::new();
        for project in projects {
            let Some(per_tool) = scan.project_items.get(&project.root) else {
                continue;
            };
            // 资产名 → 工具 → 那个工具里两份是否都加载。
            let mut found: BTreeMap<&str, (BTreeMap<&ToolId, bool>, &SkillCopy)> = BTreeMap::new();
            for tool in scan.tools.iter().filter(|t| detected.contains(*t)) {
                let (Some(mine), Some(global)) = (per_tool.get(tool), scan.global.get(tool)) else {
                    continue;
                };
                let Ok(adapter) = self.adapter(tool) else {
                    continue;
                };
                let priority = &adapter.precedence.skills;
                for copy in mine.skills.iter().filter(live) {
                    if copy.scope == Scope::Global {
                        continue;
                    }
                    let differs = global
                        .skills
                        .iter()
                        .filter(live)
                        .any(|g| g.name == copy.name && g.hash != copy.hash);
                    let winner = priority
                        .iter()
                        .find(|s| **s == Scope::Global || **s == copy.scope);
                    if differs && winner.is_none_or(|w| *w == Scope::Global) {
                        found
                            .entry(copy.name.as_str())
                            .or_insert_with(|| (BTreeMap::new(), copy))
                            .0
                            .insert(tool, winner.is_none());
                    }
                }
            }
            let root = project.root.display().to_string();
            for (asset, (tools, copy)) in found {
                let mut finding = Finding::new(
                    format!("conflict:{}:{asset}", id_part(&root)),
                    FindingCategory::Conflict,
                    FindingTarget::Conflict,
                );
                finding.asset = Some(asset.to_owned());
                finding.kind = Some(AssetKind::Skill);
                finding.set_projects([Some(project.root.as_path())]);
                finding.tool = only_tool(tools.keys().copied());
                finding.title = format!("{asset} 同名冲突：全局与 {}", project.name);
                finding.intro = tools
                    .iter()
                    .map(|(tool, both)| {
                        let name = scan.tool_name(tool);
                        if *both {
                            format!("{name} 同名时两份都加载，各占一份常驻。")
                        } else {
                            format!("{name} 同名时全局这一份生效，项目层那一份不加载。")
                        }
                    })
                    .collect();
                finding.locations = vec![FindingLocation {
                    path: format!(
                        "{}/{}",
                        project.name,
                        copy.dir
                            .strip_prefix(&project.root)
                            .unwrap_or(&copy.dir)
                            .display()
                    ),
                    detail: short_hash(&copy.hash.0),
                    note: "与全局内容不同".to_owned(),
                    tone: Some(LocationTone::Warn),
                }];
                finding.impact = Some("同名两份".to_owned());
                finding.brief = project.name.clone();
                finding.action = "解决冲突".to_owned();
                finding.foot = "先出变更计划，再决定留哪一份。".to_owned();
                out.push(finding);
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::ProjectId;

    fn drift(asset: &str, root: &Path) -> Finding {
        let mut finding = Finding::new(
            "drift:x".to_owned(),
            FindingCategory::Drift,
            FindingTarget::Drift,
        );
        finding.asset = Some(asset.to_owned());
        finding.project = Some(ProjectId(root.display().to_string()));
        finding
    }

    #[test]
    fn commands_quote_names_and_are_left_out_when_they_would_not_run() {
        let temp = std::env::temp_dir().join(format!("fangcun-cmd-{}", std::process::id()));
        let inner = temp.join("repo/sub");
        std::fs::create_dir_all(&inner).unwrap();
        std::fs::create_dir_all(temp.join("repo/.git")).unwrap();
        let root = temp.join("repo");

        let command = command_for(&drift("my skill's", &root)).unwrap();
        assert!(
            command.ends_with(r"&& fangcun drift 'my skill'\''s'"),
            "{command}"
        );
        // 以 `-` 打头会被当成选项。
        assert_eq!(command_for(&drift("-x", &root)), None);
        // 命令行在子目录里会把仓库根当项目。
        assert_eq!(command_for(&drift("tdd", &inner)), None);
        // 处理过的不再给。
        let mut done = drift("tdd", &root);
        done.status = FindingStatus::Resolved;
        assert_eq!(command_for(&done), None);
        std::fs::remove_dir_all(&temp).unwrap();
    }
}
