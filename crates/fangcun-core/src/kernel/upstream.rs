//! 更新（F6、6.3、6.7、M1-16）：上游检查、可更新的项、升级。
//!
//! - **上游检查**：已登记项目锁里有提交的 skill（GitHub、有 git 的本地来源），跟随分支的取那个分支
//!   最新的提交，否则取默认分支最新的提交；没写版本的本地来源直接比来源目录现在的内容（开发模式的
//!   项不比）。内容哈希和锁里的不同就是「可更新」。结果和没查到的来源存在
//!   `~/.fangcun/state/upstream.toml`，新出现的版本各记一条待处理（触发方「上游检查」）。
//!   桌面应用启动时查一次，之后只在手动触发时查（9.3）。
//! - **升级**：锁换到那一版（`pin` 的项清单里的 `pin` 一起改），再同步。可以连带其他项目，
//!   每个项目各留一个快照（6.3「可更新」）。

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::Kernel;
use crate::journal::{Record, RecordKind, RecordStatus, Subject, Trigger};
use crate::library::Library;
use crate::library::diff;
use crate::library::source::{Source, Sources};
use crate::manifest::{Lock, LockedSkill, Project};
use crate::materializer::{ChangePlan, PlanBuilder, SnapshotScope};
use crate::model::{PlanNote, ProjectId, SourceRef, Timestamp, VersionPolicy};
use crate::paths::FangcunHome;
use crate::resolver::{UpdateInfo, UpdateProject};
use crate::{Error, Result};

/// 上次上游检查的结果。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) struct UpstreamState {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub checked: Option<Timestamp>,
    /// 上次没查到的来源和原因。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub errors: Vec<String>,
    #[serde(default, rename = "entry", skip_serializing_if = "Vec::is_empty")]
    pub entries: Vec<UpstreamEntry>,
}

/// 一个项目的一项 skill 上游有新版本。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) struct UpstreamEntry {
    pub project: PathBuf,
    pub asset: String,
    pub source: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub track: Option<String>,
    pub from_hash: String,
    /// 锁里的版本号：提交，没有提交时是内容哈希。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from_commit: Option<String>,
    /// 新版本号：提交。来源目录里还没提交时是内容哈希，和 `to_hash` 一样。
    pub to_commit: String,
    pub to_hash: String,
}

impl UpstreamEntry {
    /// 新版本对应的提交。
    fn commit(&self) -> Option<&str> {
        (self.to_commit != self.to_hash).then_some(self.to_commit.as_str())
    }
}

/// 单次用例内的 `fangcun.lock` 与真实路径缓存，避免循环中重复读取同一个项目的锁和重复 `canonicalize`。
#[derive(Default)]
pub(crate) struct LockCache {
    locks: HashMap<PathBuf, Option<Lock>>,
    canon: HashMap<PathBuf, PathBuf>,
}

impl LockCache {
    pub fn canonical(&mut self, path: &Path) -> PathBuf {
        if let Some(hit) = self.canon.get(path) {
            return hit.clone();
        }
        let real = crate::scanner::fsutil::canonical(path);
        self.canon.insert(path.to_path_buf(), real.clone());
        real
    }

    pub fn insert(&mut self, root: &Path, lock: Option<Lock>) {
        self.locks.insert(root.to_path_buf(), lock);
    }

    pub fn get(&mut self, root: &Path) -> Option<&Lock> {
        self.locks
            .entry(root.to_path_buf())
            .or_insert_with(|| Lock::load(root).ok().flatten())
            .as_ref()
    }

    pub fn still_behind(&mut self, entry: &UpstreamEntry) -> bool {
        self.get(&entry.project)
            .and_then(|l| {
                l.skills
                    .get(&entry.asset)
                    .map(|s| s.hash.0 == entry.from_hash)
            })
            .unwrap_or(false)
    }
}

impl UpstreamState {
    fn file(home: &FangcunHome) -> PathBuf {
        home.state_dir().join("upstream.toml")
    }

    pub fn load(home: &FangcunHome) -> Result<Self> {
        let file = Self::file(home);
        match std::fs::read_to_string(&file) {
            Ok(text) => toml::from_str(&text).map_err(|e| Error::Parse {
                origin: file.display().to_string(),
                message: e.to_string(),
            }),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(source) => Err(Error::Io { path: file, source }),
        }
    }

    fn save(&self, home: &FangcunHome) -> Result<()> {
        let file = Self::file(home);
        let text = toml::to_string(self).map_err(|e| Error::Parse {
            origin: "上游检查".to_owned(),
            message: e.to_string(),
        })?;
        if let Some(dir) = file.parent() {
            std::fs::create_dir_all(dir).map_err(|source| Error::Io {
                path: dir.to_path_buf(),
                source,
            })?;
        }
        crate::materializer::write_atomic(&file, text.as_bytes(), None)
    }

    /// 还没升级的：项目的锁仍在检查时那一版（复用单次调用内的锁缓存）。
    pub fn live_cached(
        &self,
        asset: &str,
        to_commit: &str,
        locks: &mut LockCache,
    ) -> Vec<&UpstreamEntry> {
        self.entries
            .iter()
            .filter(|e| e.asset == asset && e.to_commit == to_commit)
            .filter(|e| locks.still_behind(e))
            .collect()
    }

    /// 是否仍有项目停在检查时的那一版（短路检查，避免为仅判断非空分配 Vec）。
    pub fn has_live_cached(&self, asset: &str, to_commit: &str, locks: &mut LockCache) -> bool {
        self.entries
            .iter()
            .filter(|e| e.asset == asset && e.to_commit == to_commit)
            .any(|e| locks.still_behind(e))
    }

    /// 这个项目的这一项现在能升到哪一版（复用锁和真实路径缓存）。
    pub fn for_project_cached(
        &self,
        root: &Path,
        asset: &str,
        locks: &mut LockCache,
    ) -> Option<&UpstreamEntry> {
        let wanted = locks.canonical(root);
        self.entries.iter().find(|e| {
            e.asset == asset && locks.canonical(&e.project) == wanted && locks.still_behind(e)
        })
    }
}

/// 一次上游检查的结果。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct UpstreamReport {
    pub items: Vec<Updatable>,
    /// 没查到的来源，例如网络不通、私有仓库没有权限。
    pub errors: Vec<String>,
}

/// `fangcun update --dry-run` 和上游检查的结果里的一项。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Updatable {
    pub asset: String,
    pub source: String,
    pub from: String,
    pub to: String,
    pub projects: Vec<String>,
    pub scripts: bool,
    pub files: Vec<diff::FileDiff>,
}

/// 上游检查去重的键：来源、仓库内目录、跟随的分支、锁里的哈希、是不是跟着工作目录走
/// （跟着走的比工作目录，其余比提交，结果不能混用）。
type CheckKey = (String, String, Option<String>, String, bool);

fn short(commit: &str) -> String {
    crate::scanner::short_hash(commit)
}

/// 升级时一个项目的一项为什么会被跳过。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "kebab-case")]
#[ts(export)]
pub enum UpdateBlock {
    /// 有还没处理的本地改动。
    LocalChanges,
    /// 开发模式：本机直接链到来源目录。
    DevMode,
    /// 没有可升级的版本：已经升过，或还没做上游检查。
    NoUpdate,
    /// 版本固定在套装里，要改套装。
    Bundle,
    /// 新版本在资产库里取不到：看不到差异和脚本，不升。
    Unavailable,
}

impl UpdateBlock {
    /// `project`、`asset` 是项目名和资产名。
    fn note(self, project: &str, asset: &str) -> PlanNote {
        match self {
            Self::LocalChanges => PlanNote::warning(format!(
                "{project}：{asset} 存在未处理的本地修改，跳过升级以保护你的改动，请先处理本地修改"
            )),
            Self::DevMode => PlanNote::info(format!(
                "{project}：{asset} 在开发模式下直接用本地来源目录，跳过升级"
            )),
            Self::NoUpdate => PlanNote::info(format!(
                "{project}：{asset} 现在没有可升级的版本（已经升过，或要先做上游检查）"
            )),
            Self::Bundle => PlanNote::warning(format!(
                "{project}：{asset} 固定在套装里的版本，升级要改套装，这次没有升"
            )),
            Self::Unavailable => PlanNote::warning(format!(
                "{project}：{asset} 取不到新版本内容，这次没有升。重新检查上游后再试"
            )),
        }
    }
}

/// 资产库里某个版本的正本目录；取不回时为空。
fn object_of(library: &Library, hash: &str) -> Option<PathBuf> {
    library
        .locate(&crate::model::ContentHash(hash.to_owned()))
        .ok()
        .flatten()
}

/// 两个版本的差异。旧版本取不回时按「全部新增」算，里面的脚本照样标出来；
/// 新版本也取不到时为空（这一项升级会被拦下）。
fn version_diff(library: &Library, from: &str, to: &str) -> Vec<diff::FileDiff> {
    object_of(library, to)
        .map(|new| diff::diff_dirs(object_of(library, from).as_deref(), &new))
        .unwrap_or_default()
}

/// 同一资产、同一起点和终点的几个项目合成一项。
fn updatable(library: &Library, entries: &[&UpstreamEntry]) -> Updatable {
    let first = entries[0];
    let files = version_diff(library, &first.from_hash, &first.to_hash);
    Updatable {
        asset: first.asset.clone(),
        source: first.source.clone(),
        from: first.from_commit.as_deref().map(short).unwrap_or_default(),
        to: short(&first.to_commit),
        projects: entries
            .iter()
            .map(|e| crate::scanner::project_name(&e.project))
            .collect(),
        scripts: files.iter().any(|f| f.script),
        files,
    }
}

/// 这个项目的这一项升不升得了。`dev` 是开发模式的项，`drifted` 是有本地改动的项。
fn update_block(
    project: &Project,
    asset: &str,
    entry: Option<&UpstreamEntry>,
    library: &Library,
    locked: Option<&LockedSkill>,
    dev: &[String],
    drifted: &BTreeSet<String>,
) -> Option<UpdateBlock> {
    if drifted.contains(asset) {
        return Some(UpdateBlock::LocalChanges);
    }
    if dev.iter().any(|d| d == asset) {
        return Some(UpdateBlock::DevMode);
    }
    let (Some(entry), Some(locked)) = (entry, locked) else {
        return Some(UpdateBlock::NoUpdate);
    };
    if object_of(library, &entry.to_hash).is_none() {
        return Some(UpdateBlock::Unavailable);
    }
    (locked.pin.is_some() && !project.manifest.skills.contains_key(asset))
        .then_some(UpdateBlock::Bundle)
}

/// 一个项目升级的结果。
pub(crate) struct Upgraded {
    /// 升了的项在计划里的写法，例如「tdd a1b2c3 → b7e9f0」。
    pub rows: Vec<String>,
    /// 升了哪几项。
    pub assets: Vec<String>,
    /// 跳过的项和原因（和计划上方的提示同一句话）。
    pub skipped: Vec<String>,
}

/// 一项跟着本地来源目录走（`local:`，没写 `pin`、`track`）。
fn follows_working_tree(locked: &LockedSkill) -> bool {
    locked.pin.is_none()
        && locked.track.is_none()
        && matches!(
            Source::parse(&SourceRef(locked.source.clone())),
            Ok(Source::Local { .. })
        )
}

/// 一项在来源那边的新版本（版本号，内容哈希）；没有时为空。
fn newer_version(
    sources: &Sources,
    library: &Library,
    asset: &str,
    locked: &LockedSkill,
) -> Result<Option<(String, String)>> {
    let source = SourceRef(locked.source.clone());
    if follows_working_tree(locked) {
        let tree = sources.working_tree(&source, asset, None, Some(&locked.path))?;
        if tree.hash == locked.hash {
            return Ok(None);
        }
        let resolved =
            sources.resolve_skill(library, asset, &source, None, Some(tree.path.as_str()))?;
        let hash = resolved.version.hash.0;
        return Ok(Some((
            resolved.commit.unwrap_or_else(|| hash.clone()),
            hash,
        )));
    }
    let to = sources.upstream_commit(&source, locked.track.as_deref())?;
    if locked.commit.as_deref() == Some(to.as_str()) {
        return Ok(None);
    }
    let resolved = sources.resolve_skill(
        library,
        asset,
        &source,
        Some(&VersionPolicy::Pin(to.clone())),
        Some(&locked.path),
    )?;
    Ok((resolved.version.hash != locked.hash).then_some((to, resolved.version.hash.0)))
}

impl Kernel {
    /// 上次上游检查的时间。从没查过时为空，和「查过、没有更新」区分开。
    pub fn last_upstream_check(&self) -> Result<Option<Timestamp>> {
        Ok(UpstreamState::load(&self.home)?.checked)
    }

    /// 上次上游检查没查到的来源和原因。
    pub fn upstream_errors(&self) -> Result<Vec<String>> {
        Ok(UpstreamState::load(&self.home)?.errors)
    }

    /// 上游检查（M1-16、QA-10）。会联网拉 GitHub 来源并写 `upstream.toml` / 缓存，只读模式下严禁写入。
    pub fn check_upstream(&self) -> Result<UpstreamReport> {
        self.require_write("check_upstream")?;
        let library = Library::open(&self.home)?;
        let sources = self.sources();
        let old = UpstreamState::load(&self.home).unwrap_or_default();
        let mut state = UpstreamState {
            checked: Some(Timestamp::now()),
            ..UpstreamState::default()
        };
        let mut errors = BTreeSet::new();
        // 同一个来源、目录、约束、起点只查一次。
        let mut seen: BTreeMap<CheckKey, Option<(String, String)>> = BTreeMap::new();
        for registered in crate::registry::load(&self.home)? {
            let Ok(Some(lock)) = Lock::load(&registered.path) else {
                continue;
            };
            // 清单读不出来时照常查：开发模式按没开处理。
            let dev = crate::manifest::load_project(&registered.path, &self.home)
                .ok()
                .flatten()
                .map(|p| p.local_declarations().dev)
                .unwrap_or_default();
            for (asset, locked) in &lock.skills {
                let follows = follows_working_tree(locked);
                if follows && dev.contains(asset) || !follows && locked.commit.is_none() {
                    continue;
                }
                let key = (
                    locked.source.clone(),
                    locked.path.clone(),
                    locked.track.clone(),
                    locked.hash.0.clone(),
                    follows,
                );
                let found = match seen.get(&key) {
                    Some(found) => found.clone(),
                    None => {
                        let found = newer_version(&sources, &library, asset, locked)
                            .unwrap_or_else(|e| {
                                errors.insert(format!("{asset}（{}）：{e}", locked.source));
                                None
                            });
                        seen.insert(key, found.clone());
                        found
                    }
                };
                if let Some((to_commit, to_hash)) = found {
                    state.entries.push(UpstreamEntry {
                        project: registered.path.clone(),
                        asset: asset.clone(),
                        source: locked.source.clone(),
                        track: locked.track.clone(),
                        from_hash: locked.hash.0.clone(),
                        from_commit: Some(
                            locked
                                .commit
                                .clone()
                                .unwrap_or_else(|| locked.hash.0.clone()),
                        ),
                        to_commit,
                        to_hash,
                    });
                }
            }
        }
        state.errors = errors.into_iter().collect();
        {
            // 联网查完才拿锁，不让别的进程等网络。
            let _lock = self.write_lock()?;
            state.save(&self.home)?;
        }

        // 按资产和目标版本归组；新出现的记一条待处理。组里再按起始版本分开：停在不同旧版本的
        // 项目，差异不一样，各出一项。
        type Start<'a> = (&'a str, &'a str, &'a str);
        let mut groups: BTreeMap<(String, String), BTreeMap<Start<'_>, Vec<&UpstreamEntry>>> =
            BTreeMap::new();
        for entry in &state.entries {
            groups
                .entry((entry.asset.clone(), entry.to_commit.clone()))
                .or_default()
                .entry((&entry.source, &entry.from_hash, &entry.to_hash))
                .or_default()
                .push(entry);
        }
        let mut out = Vec::new();
        for ((asset, to), starts) in groups {
            let mut froms: Vec<String> = Vec::new();
            let mut any_scripts = false;
            let all: Vec<&UpstreamEntry> = starts.values().flatten().copied().collect();
            for entries in starts.into_values() {
                let item = updatable(&library, &entries);
                any_scripts |= item.scripts;
                if !froms.contains(&item.from) {
                    froms.push(item.from.clone());
                }
                out.push(item);
            }
            let known = old
                .entries
                .iter()
                .any(|e| e.asset == asset && e.to_commit == to);
            if !known {
                let from = froms.join("、");
                let _ =
                    self.journal
                        .record(updatable_record(&asset, &from, &to, &all, any_scripts));
            }
        }
        Ok(UpstreamReport {
            items: out,
            errors: state.errors.clone(),
        })
    }

    /// 这几个项目目录里现在可更新的项，读上次上游检查的结果。来源、起始版本、目标版本都相同的
    /// 项目合成一项；别的项目不算。项目可能重名，按目录认。只给命令行用。
    pub fn updatable_in(&self, roots: &[PathBuf]) -> Result<Vec<Updatable>> {
        let state = UpstreamState::load(&self.home)?;
        let library = Library::open(&self.home)?;
        let mut locks = LockCache::default();
        let wanted: BTreeSet<PathBuf> = roots.iter().map(|r| locks.canonical(r)).collect();
        let mut seen = BTreeSet::new();
        let mut groups: BTreeMap<[&str; 6], Vec<&UpstreamEntry>> = BTreeMap::new();
        for entry in &state.entries {
            let root = locks.canonical(&entry.project);
            if !wanted.contains(&root)
                || !locks.still_behind(entry)
                || !seen.insert((root, entry.asset.as_str()))
            {
                continue;
            }
            let key = [
                &entry.asset,
                &entry.to_commit,
                &entry.source,
                &entry.from_hash,
                &entry.to_hash,
                entry.from_commit.as_deref().unwrap_or_default(),
            ];
            groups.entry(key).or_default().push(entry);
        }
        Ok(groups
            .values()
            .map(|entries| updatable(&library, entries))
            .collect())
    }

    /// 另一个项目的这一项为什么不能一起升，能升时为空。
    fn blocked_elsewhere(
        &self,
        asset: &str,
        entry: &UpstreamEntry,
        library: &Library,
        locks: &mut LockCache,
    ) -> Option<UpdateBlock> {
        let root = entry.project.as_path();
        let project = crate::manifest::load_project(root, &self.home)
            .ok()
            .flatten()?;
        let drifted: BTreeSet<String> = self
            .drifts_for_read(root)
            .unwrap_or_default()
            .into_iter()
            .map(|d| d.asset)
            .collect();
        let dev = project.local_declarations().dev;
        let locked = locks.get(root).and_then(|l| l.skills.get(asset));
        update_block(
            &project,
            asset,
            Some(entry),
            library,
            locked,
            &dev,
            &drifted,
        )
    }

    /// 检查器可更新块的数据（复用已加载的上游状态、资产库与锁缓存）。
    pub(super) fn update_info_with(
        &self,
        root: &Path,
        asset: &str,
        state: &UpstreamState,
        library: Option<&Library>,
        locks: &mut LockCache,
    ) -> Option<UpdateInfo> {
        let entry = state.for_project_cached(root, asset, locks)?;
        let owned_library;
        let library = match library {
            Some(lib) => lib,
            None => {
                owned_library = Library::open(&self.home).ok()?;
                &owned_library
            }
        };
        let files = version_diff(library, &entry.from_hash, &entry.to_hash);
        let wanted = locks.canonical(root);
        let live: Vec<&UpstreamEntry> = state
            .live_cached(asset, &entry.to_commit, locks)
            .into_iter()
            .filter(|e| e.from_hash == entry.from_hash)
            .collect();
        let elsewhere: Vec<&UpstreamEntry> = live
            .into_iter()
            .filter(|e| locks.canonical(&e.project) != wanted)
            .collect();
        let others = elsewhere
            .into_iter()
            .map(|e| {
                let mode = crate::manifest::project_basics(&e.project)
                    .ok()
                    .flatten()
                    .and_then(|b| b.mode)
                    .unwrap_or(crate::model::SyncMode::Link);
                let policy = match &e.track {
                    Some(t) => format!("跟随 {t}"),
                    None => "固定版本".to_owned(),
                };
                let mode = match mode {
                    crate::model::SyncMode::Link => "本机软链",
                    crate::model::SyncMode::Vendor => "拷入仓库",
                };
                UpdateProject {
                    project: ProjectId(e.project.to_string_lossy().into_owned()),
                    name: crate::scanner::project_name(&e.project),
                    note: format!("{policy} · {mode}"),
                    blocked: self.blocked_elsewhere(asset, e, library, locks),
                }
            })
            .collect();
        Some(UpdateInfo {
            from: entry.from_commit.as_deref().map(short).unwrap_or_default(),
            to: short(&entry.to_commit),
            scripts: files.iter().any(|f| f.script),
            files,
            others,
        })
    }

    /// 改清单文本和锁：把这几项换到上游检查查到的那一版。跳过的项在计划上方各写一条。
    pub(crate) fn upgrade_lock(
        &self,
        builder: &mut PlanBuilder,
        root: &Path,
        project: &Project,
        text: &mut String,
        lock: &mut Lock,
        assets: &[String],
    ) -> Result<Upgraded> {
        let mut out = Upgraded {
            rows: Vec::new(),
            assets: Vec::new(),
            skipped: Vec::new(),
        };
        if assets.is_empty() {
            return Ok(out);
        }
        let state = UpstreamState::load(&self.home)?;
        let drifted: BTreeSet<String> = self
            .drifts(root)
            .unwrap_or_default()
            .into_iter()
            .map(|d| d.asset)
            .collect();
        let dev = project.local_declarations().dev;
        let name = crate::scanner::project_name(root);
        let mut locks = LockCache::default();
        locks.insert(root, Some(lock.clone()));
        let library = Library::open(&self.home)?;
        for asset in assets {
            let entry = state.for_project_cached(root, asset, &mut locks);
            let locked = lock.skills.get(asset);
            if let Some(why) = update_block(project, asset, entry, &library, locked, &dev, &drifted)
            {
                let note = why.note(&name, asset);
                out.skipped.push(note.text.clone());
                builder.note(note);
                continue;
            }
            let (Some(entry), Some(locked)) = (entry, lock.skills.get_mut(asset)) else {
                continue;
            };
            // 只有跟着本地来源目录走的项能按内容哈希锁；固定版本、跟随分支的项要有提交。
            // 内容哈希绝不写进 pin。
            if !follows_working_tree(locked) && entry.commit().is_none() {
                let note = PlanNote::warning(format!(
                    "{name}：{asset} 的上游检查结果没有对应的提交，跳过。重新检查上游（fangcun update --dry-run）"
                ));
                out.skipped.push(note.text.clone());
                builder.note(note);
                continue;
            }
            let to = short(&entry.to_commit);
            if locked.pin.is_some() {
                *text =
                    crate::manifest::set_skill_pin(crate::paths::MANIFEST_FILE, text, asset, &to)?;
                locked.pin = Some(to.clone());
            }
            if follows_working_tree(locked) && entry.commit().is_none() {
                builder.note(PlanNote::info(format!(
                    "{asset} 的新内容在来源里还没提交，按内容哈希锁定，没有记提交"
                )));
            }
            out.rows.push(format!(
                "{asset} {} → {to}",
                entry.from_commit.as_deref().map(short).unwrap_or_default()
            ));
            out.assets.push(asset.clone());
            locked.commit = entry.commit().map(str::to_owned);
            locked.tag = None;
            locked.hash = crate::model::ContentHash(entry.to_hash.clone());
        }
        Ok(out)
    }

    /// 把一个项目的几项升到上游检查查到的那一版，填进计划（清单的 pin、锁、同步）。
    /// 没有可升的项时 `rows` 为空，什么都不写。
    pub(crate) fn upgrade_project(
        &self,
        builder: &mut PlanBuilder,
        root: &Path,
        assets: &[String],
        library: &Library,
        sources: &Sources,
    ) -> Result<Upgraded> {
        // 这个项目的清单、个人覆盖、锁都是依据：预览之后改了，计划作废。
        Self::depends_on_declarations(builder, root);
        builder.depends_on(&root.join(crate::paths::LOCK_FILE));
        let (mut project, mut lock) = self.manifest_and_lock(root)?;
        let manifest_file = root.join(crate::paths::MANIFEST_FILE);
        let original = std::fs::read_to_string(&manifest_file).map_err(|source| Error::Io {
            path: manifest_file.clone(),
            source,
        })?;
        let mut text = original.clone();
        let upgraded = self.upgrade_lock(builder, root, &project, &mut text, &mut lock, assets)?;
        if upgraded.rows.is_empty() {
            return Ok(upgraded);
        }
        if text != original {
            project.manifest = crate::manifest::parse_manifest(crate::paths::MANIFEST_FILE, &text)?;
            builder.write_file(
                &manifest_file,
                text.into_bytes(),
                format!("固定版本改到 {}", upgraded.rows.join("、")),
            )?;
        }
        builder.write_file(
            &root.join(crate::paths::LOCK_FILE),
            lock.to_toml()?.into_bytes(),
            format!("升级 {}", upgraded.rows.join("、")),
        )?;
        self.sync_into(builder, &project, &lock, library, sources, &[])?;
        Ok(upgraded)
    }

    /// `fangcun update [资产] --projects …`：把这些项目的可更新项升级（`asset` 为空表示全部），
    /// 一份计划，每个项目各留一个快照。`projects` 为空时是命令行的当前项目。要升的项全部被跳过时
    /// 返回错误，不出空计划。
    pub fn plan_update(&self, asset: Option<&str>, projects: &[ProjectId]) -> Result<ChangePlan> {
        self.require_write("update")?;
        let mut roots: Vec<PathBuf> = if projects.is_empty() {
            self.extra_projects.first().cloned().into_iter().collect()
        } else {
            projects.iter().map(|p| PathBuf::from(&p.0)).collect()
        };
        // 同一个项目只升一次（重复列出，或经软链的另一种写法）。
        let mut locks = LockCache::default();
        let mut seen = BTreeSet::new();
        roots.retain(|root| seen.insert(locks.canonical(root)));
        let first = roots
            .first()
            .cloned()
            .ok_or_else(|| Error::NotFound("要升级的项目".to_owned()))?;
        let state = UpstreamState::load(&self.home)?;
        let library = Library::open(&self.home)?;
        let sources = self.sources_preview();
        let start = |root: PathBuf| {
            PlanBuilder::new(
                String::new(),
                RecordKind::Upgrade,
                SnapshotScope::Project(root),
            )
        };
        let mut builder = start(first);
        let mut assets_all = BTreeSet::new();
        let mut skipped = Vec::new();
        let mut upgraded_projects = 0usize;
        for root in &roots {
            // 快照归到真正改动的项目：还没有项目升级时，按当前这个项目重起计划，只带上提示。
            if upgraded_projects == 0 {
                let notes = builder.notes().to_vec();
                builder = start(root.clone());
                notes.into_iter().for_each(|n| builder.note(n));
            }
            let wanted = locks.canonical(root);
            let assets: Vec<String> = match asset {
                Some(a) => vec![a.to_owned()],
                None => state
                    .entries
                    .iter()
                    .filter(|e| locks.canonical(&e.project) == wanted && locks.still_behind(e))
                    .map(|e| e.asset.clone())
                    .collect::<BTreeSet<_>>()
                    .into_iter()
                    .collect(),
            };
            // 点名要升的项目什么可升的都没有，也算跳过。
            if assets.is_empty() && !projects.is_empty() {
                let note = PlanNote::info(format!(
                    "{}：没有可升级的版本（已经升过，或要先做上游检查）",
                    crate::scanner::project_name(root)
                ));
                skipped.push(note.text.clone());
                builder.note(note);
                continue;
            }
            let upgraded = self.upgrade_project(&mut builder, root, &assets, &library, &sources)?;
            skipped.extend(upgraded.skipped);
            if !upgraded.rows.is_empty() {
                upgraded_projects += 1;
                assets_all.extend(upgraded.assets);
            }
        }
        if upgraded_projects == 0 && !skipped.is_empty() {
            return Err(Error::Blocked(format!(
                "没有升级任何项。{}",
                skipped.join("；")
            )));
        }
        let names: Vec<String> = assets_all.into_iter().collect();
        if let [one] = names.as_slice() {
            builder.subject(one.clone(), None);
        }
        let mut command = String::from("fangcun update");
        if let Some(a) = asset {
            command.push(' ');
            command.push_str(a);
        }
        let title = match (upgraded_projects, roots.len()) {
            (0, _) => "没有可升级的项。先运行上游检查（fangcun update --dry-run）".to_owned(),
            (_, 1) => format!("升级 {}", names.join("、")),
            (n, _) => format!("升级 {}（{n} 个项目）", names.join("、")),
        };
        builder.defer_ingests(sources.take_deferred());
        builder.set_title(title);
        let builder = builder.command(command);
        Ok(self.issue(builder))
    }
}

fn updatable_record(
    asset: &str,
    from: &str,
    to: &str,
    entries: &[&UpstreamEntry],
    scripts: bool,
) -> Record {
    let at = Timestamp::now();
    let names: Vec<String> = entries
        .iter()
        .map(|e| crate::scanner::project_name(&e.project))
        .collect();
    let label = match names.as_slice() {
        [one] => one.clone(),
        [a, b] => format!("{a}、{b}"),
        [first, ..] => format!("{first} 等 {} 个项目", names.len()),
        [] => String::new(),
    };
    let short_to = short(to);
    Record {
        id: format!("updatable-{}-{asset}-{short_to}", at.0),
        at,
        kind: RecordKind::Updatable,
        title: if entries.iter().all(|e| e.commit().is_none()) {
            format!("{asset} 来源有新内容 {short_to}")
        } else {
            format!("{asset} 上游有新提交 {short_to}")
        },
        project: match entries {
            [one] => Some(ProjectId(one.project.to_string_lossy().into_owned())),
            _ => None,
        },
        project_label: label,
        trigger: Trigger::UpstreamCheck,
        snapshot: None,
        snapshots: Vec::new(),
        reverts: None,
        status: RecordStatus::Pending,
        summary: format!(
            "{} → {short_to}{}。到项目页看差异，审阅后加入同步计划。",
            from,
            if scripts { "，含脚本变更" } else { "" }
        ),
        files: Vec::new(),
        command: Some(format!("fangcun update {asset} --dry-run")),
        output: None,
        subject: Some(Subject {
            asset: asset.to_owned(),
            version: Some(to.to_owned()),
        }),
        finding: None,
        irrevocable_reason: None,
        revert_hint: None,
    }
}
