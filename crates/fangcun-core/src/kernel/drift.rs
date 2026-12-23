//! 漂移的用例（F4、6.3、6.9、M1-15）：检测、给检查器的差异、三种处理的计划、待处理记录。
//! 规则见 [`crate::materializer::drift`]。

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;

use super::Kernel;
use super::upstream::{LockCache, UpstreamState};
use crate::journal::{FileOp, Record, RecordFile, RecordKind, RecordStatus, Subject, Trigger};
use crate::library::Library;
use crate::library::content::hash_dir;
use crate::library::diff;
use crate::library::source::{Source, Sources};
use crate::manifest::{Lock, LockedSkill};
use crate::materializer::drift::{self, DriftChoice, Drifted};
use crate::materializer::ledger::Ledger;
use crate::materializer::{ChangePlan, PlanBuilder, SnapshotScope};
use crate::model::{PlanNote, ProjectId, SourceRef, Timestamp};
use crate::registry::RegisteredProject;
use crate::resolver::DriftInfo;
use crate::watcher::KernelEvent;
use crate::{Error, Result};

/// 按规范项目根目录索引的漂移表。
pub(super) type DriftMap = HashMap<PathBuf, Vec<Drifted>>;

/// 内存中的漂移缓存：由后台文件监听器维护，避免热读路径反复遍历并哈希全部已登记项目的目录。
#[derive(Debug, Default)]
pub(super) struct DriftCache {
    pub primed: bool,
    pub by_project: DriftMap,
}

/// 原版：入库模式是资产库正本，链接模式是从来源导出的临时目录（用完删掉）。
pub(super) struct Original {
    pub dir: PathBuf,
    temp: bool,
}

impl Drop for Original {
    fn drop(&mut self) {
        if self.temp {
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }
}

/// 锁里这一项的版本怎么写：标签、短提交，都没有时短哈希。
pub(super) fn version_label(locked: Option<&LockedSkill>, hash: &str) -> String {
    match locked {
        Some(l) if l.tag.is_some() => l.tag.clone().unwrap_or_default(),
        Some(l) if l.commit.is_some() => {
            crate::scanner::short_hash(l.commit.as_deref().unwrap_or_default())
        }
        _ => crate::scanner::short_hash(hash),
    }
}

impl Kernel {
    /// 一个已登记项目现在的漂移（走 `DirHashCache` stat-tree 校验 + 2s racy 保护）。
    pub(crate) fn drifts(&self, root: &Path) -> Result<Vec<Drifted>> {
        let ledger = Ledger::load(&self.home, root)?;
        let objects = self.home.library_dir().join("objects");
        Ok(drift::detect_cached(
            root,
            &ledger,
            &objects,
            &self.dir_hashes,
        ))
    }

    /// 供只读热路径使用的项目漂移：监听器在线且已预热时直接读缓存，否则即时检测。
    pub(super) fn drifts_for_read(&self, root: &Path) -> Result<Vec<Drifted>> {
        if self.watcher_active.load(Ordering::Acquire) {
            let guard = self
                .drift_cache
                .read()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            if guard.primed {
                let canon = crate::scanner::fsutil::canonical(root);
                if let Some(found) = guard.by_project.get(&canon) {
                    return Ok(found.clone());
                }
            }
        }
        self.drifts(root)
    }

    /// 写入或重扫后使内存漂移缓存失效，下一次读或监听回调重新预热。
    pub(super) fn invalidate_drift_cache(&self) {
        let mut guard = self
            .drift_cache
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        guard.primed = false;
        guard.by_project.clear();
    }

    /// 锁定的那一版原样在哪：资产库里的正本，或者按内容哈希从来源找回（工作目录、锁里的提交、
    /// git 历史）。都没有时返回原因。
    pub(super) fn original(
        &self,
        library: &Library,
        sources: &Sources,
        drifted: &Drifted,
        locked: Option<&LockedSkill>,
    ) -> std::result::Result<Original, String> {
        // 链接模式下正本本身可能就是被改的那份，核对哈希。
        if let Ok(Some(object)) = library.locate(&drifted.locked)
            && hash_dir(&object) == drifted.locked
        {
            return Ok(Original {
                dir: object,
                temp: false,
            });
        }
        let locked = locked.ok_or_else(|| "锁里没有这一项".to_owned())?;
        let (dir, temp) = sources.find_original(
            &SourceRef(locked.source.clone()),
            &locked.path,
            locked.commit.as_deref(),
            &drifted.locked,
        )?;
        Ok(Original { dir, temp })
    }

    /// 同样用这一项（同名、同来源）的其他已登记项目。
    fn others_using(
        &self,
        root: &Path,
        asset: &str,
        source: Option<&str>,
        registered: Option<&[RegisteredProject]>,
    ) -> Vec<(PathBuf, LockedSkill)> {
        let wanted = crate::scanner::fsutil::canonical(root);
        let owned;
        let list = match registered {
            Some(list) => list,
            None => match crate::registry::load(&self.home) {
                Ok(list) => {
                    owned = list;
                    &owned
                }
                Err(_) => return Vec::new(),
            },
        };
        list.iter()
            .filter(|p| crate::scanner::fsutil::canonical(&p.path) != wanted)
            .filter_map(|p| {
                let lock = Lock::load(&p.path).ok()??;
                let locked = lock.skills.get(asset)?.clone();
                (source.is_none_or(|s| s == locked.source)).then_some((p.path.clone(), locked))
            })
            .collect()
    }

    /// 命令行 `fangcun drift`：本项目的漂移和差异（第 5 节）。写了 `asset` 时只看这一项，
    /// 它没有漂移时报「找不到」。
    pub fn drift_report(
        &self,
        root: &Path,
        asset: Option<&str>,
    ) -> Result<Vec<(String, DriftInfo)>> {
        let _ = self.refresh_drift();
        let lock = Lock::load(root)?;
        let drifts = self.drifts(root)?;
        if let Some(a) = asset
            && !drifts.iter().any(|d| d.asset == a)
        {
            return Err(Error::NotFound(format!(
                "{a} 的本地改动（文件与锁定版本一致）"
            )));
        }
        let library = Library::open(&self.home).ok();
        let registered = crate::registry::load(&self.home).ok();
        Ok(drifts
            .iter()
            .filter(|d| asset.is_none_or(|a| d.asset == a))
            .map(|d| {
                (
                    d.asset.clone(),
                    self.drift_info_with(
                        root,
                        d,
                        lock.as_ref(),
                        library.as_ref(),
                        registered.as_deref(),
                    ),
                )
            })
            .collect())
    }

    /// 检查器漂移块的数据（复用已打开的资产库与登记表）。
    pub(super) fn drift_info_with(
        &self,
        root: &Path,
        drifted: &Drifted,
        lock: Option<&Lock>,
        library: Option<&Library>,
        registered: Option<&[RegisteredProject]>,
    ) -> DriftInfo {
        let locked = lock.and_then(|l| l.skills.get(&drifted.asset));
        let label = version_label(locked, &drifted.locked.0);
        let sources = self.sources();
        let owned_library;
        let library = match library {
            Some(lib) => Some(lib),
            None => {
                owned_library = Library::open(&self.home).ok();
                owned_library.as_ref()
            }
        };
        let (files, unavailable) = match library {
            Some(library) => {
                let original = self.original(library, &sources, drifted, locked);
                let files = diff::diff_dirs(
                    original.as_ref().ok().map(|o| o.dir.as_path()),
                    &drifted.modified_dir(root),
                );
                (files, original.err())
            }
            None => (Vec::new(), Some("打不开资产库".to_owned())),
        };
        let original = unavailable.is_none();
        let names: Vec<&str> = files.iter().map(|f| f.path.as_str()).take(3).collect();
        let what = if names.is_empty() {
            "副本".to_owned()
        } else {
            names.join("、")
        };
        let mut summary = format!(
            "Agent 在本项目修改了 {what}，相对 {label} {}。",
            diff::summary(&files)
        );
        if drifted.object.is_some() {
            summary.push_str("改的是资产库里的正本，链到它的项目都跟着变了。");
        }
        if let Some(why) = &unavailable {
            let local = locked.is_some_and(|l| {
                matches!(
                    Source::parse(&SourceRef(l.source.clone())),
                    Ok(Source::Local { .. })
                )
            });
            summary.push_str(&format!(
                "原版无法取回（{why}），{}。",
                without_original(local)
            ));
        }
        let promote_blocked = match locked.map(|l| Source::parse(&SourceRef(l.source.clone()))) {
            Some(Ok(Source::Local { .. })) => None,
            Some(Ok(Source::Github { .. })) => {
                Some("GitHub 来源暂不支持写回源仓库，可还原锁定版或转为项目独立文件".to_owned())
            }
            _ => Some("锁里未记录这一项的来源，无法写回源仓库".to_owned()),
        };
        let others = self
            .others_using(
                root,
                &drifted.asset,
                locked.map(|l| l.source.as_str()),
                registered,
            )
            .into_iter()
            .map(|(p, _)| crate::scanner::project_name(&p))
            .collect();
        DriftInfo {
            locked: label,
            summary,
            files,
            shared: drifted.object.is_some(),
            original,
            promote_blocked,
            others,
        }
    }

    /// 处理一处漂移：回流、丢弃或分叉（F4）。都先出计划。
    pub fn plan_drift(
        &self,
        project_root: &Path,
        asset: &str,
        choice: DriftChoice,
    ) -> Result<ChangePlan> {
        self.require_write("drift")?;
        let root = project_root;
        let (mut project, lock) = self.manifest_and_lock(root)?;
        let drifted = self
            .drifts(root)?
            .into_iter()
            .find(|d| d.asset == asset)
            .ok_or_else(|| Error::NotFound(format!("{asset} 的本地改动（文件与锁定版本一致）")))?;
        let locked = lock
            .skills
            .get(asset)
            .cloned()
            .ok_or_else(|| Error::NotFound(format!("锁里的 {asset}")))?;
        let library = Library::open(&self.home)?;
        let sources = self.sources_preview();
        let label = version_label(Some(&locked), &locked.hash.0);
        let name = crate::scanner::project_name(root);
        let original = self.original(&library, &sources, &drifted, Some(&locked));
        let local_source = matches!(
            Source::parse(&SourceRef(locked.source.clone())),
            Ok(Source::Local { .. })
        );
        let modified = drifted.modified_dir(root);
        let title = match choice {
            DriftChoice::Discard => format!("还原 {asset} 为锁定版"),
            DriftChoice::Fork => format!("将 {asset} 转为本项目独立文件"),
            DriftChoice::Promote => format!("将 {asset} 写回 {}", locked.source),
        };
        let verb = match choice {
            DriftChoice::Promote => "promote",
            DriftChoice::Discard => "discard",
            DriftChoice::Fork => "fork",
        };
        // 活动页给每条写入附上对应的命令（6.7、第 5 节）。
        let mut builder = PlanBuilder::new(
            title.clone(),
            RecordKind::Drift,
            SnapshotScope::Project(root.to_path_buf()),
        )
        .command(format!("fangcun drift {asset} {verb}"));
        builder.subject(asset, None);
        let in_manifest = project.manifest.skills.contains_key(asset);
        let manifest_file = root.join(crate::paths::MANIFEST_FILE);
        let lock_file = root.join(crate::paths::LOCK_FILE);
        // 写回源仓库时：来源里这一项的目录和提交会改的文件。
        let mut promoted_files = None;

        match choice {
            DriftChoice::Discard => {
                let original = original.map_err(|why| {
                    Error::Blocked(format!(
                        "原版无法取回（{why}），{}。没有改动任何文件",
                        without_original(local_source)
                    ))
                })?;
                let detail = if drifted.object.is_some() {
                    format!("恢复资产库里的正本 {label}，链到它的项目一起还原；本地改动已存进快照")
                } else {
                    format!("还原为锁定版 {label}；本地改动已存进快照")
                };
                drift::replace_dir(&mut builder, &modified, &original.dir, detail)?;
                builder.note(PlanNote::info(
                    "如需找回被还原的本地修改，在「活动」页对此记录执行回滚即可",
                ));
            }
            DriftChoice::Fork => {
                if !in_manifest {
                    return Err(Error::Blocked(format!(
                        "{asset} 来自套装，暂不支持转为独立文件：先在套装里去掉它"
                    )));
                }
                let text = std::fs::read_to_string(&manifest_file).map_err(|source| Error::Io {
                    path: manifest_file.clone(),
                    source,
                })?;
                let edited =
                    crate::manifest::remove_skill(crate::paths::MANIFEST_FILE, &text, asset)?;
                project.manifest =
                    crate::manifest::parse_manifest(crate::paths::MANIFEST_FILE, &edited)?;
                builder.write_file(
                    &manifest_file,
                    edited.into_bytes(),
                    format!("[skills] 去掉 {asset}，脱离资产库管理"),
                )?;
                let mut new_lock = lock.clone();
                new_lock.skills.remove(asset);
                builder.write_file(
                    &lock_file,
                    new_lock.to_toml()?.into_bytes(),
                    format!("去掉 {asset}"),
                )?;
                if let Some(object) = &drifted.object {
                    let dest = root.join(&drifted.path);
                    drift::replace_dir(
                        &mut builder,
                        &dest,
                        object,
                        "转为本项目独立实体文件，随 Git 提交".to_owned(),
                    )?;
                    match &original {
                        Ok(original) => {
                            drift::replace_dir(
                                &mut builder,
                                object,
                                &original.dir,
                                format!("资产库正本恢复为 {label}，其他项目不受影响"),
                            )?;
                        }
                        Err(why) => builder.note(PlanNote::warning(format!(
                            "原版无法取回（{why}），资产库正本保留修改后的状态，其他软链项目也会看到"
                        ))),
                    }
                }
                self.sync_into(
                    &mut builder,
                    &project,
                    &new_lock,
                    &library,
                    &sources,
                    &[asset.to_owned()],
                )?;
            }
            DriftChoice::Promote => {
                let source = SourceRef(locked.source.clone());
                let Ok(Source::Local { name: local }) = Source::parse(&source) else {
                    return Err(Error::Blocked(
                        "GitHub 来源暂不支持写回源仓库，可还原锁定版或转为独立文件".to_owned(),
                    ));
                };
                let Some(decl) = project.manifest.skills.get(asset).cloned() else {
                    return Err(Error::Blocked(format!(
                        "{asset} 来自套装，暂不支持写回源仓库"
                    )));
                };
                // QA-02：干跑只做只读前置校验，绝不往源仓库 `.git/objects`、资产库 `objects/` 或 `index.sqlite` 落盘！
                let pending_promo = sources.check_promote(
                    &source,
                    &locked.path,
                    &modified,
                    &format!("fangcun: 从 {name} 写回 {asset}"),
                )?;
                Sources::guard_uncommitted(&pending_promo)?;
                let src_dir = sources.local_dir(&local)?.join(&locked.path);
                let committed = Sources::promote_changes(&pending_promo).map_err(|e| {
                    Error::Source(format!(
                        "写回源仓库：对比 {} 当前提交里的内容失败（{e}）。源仓库和项目都没有改动",
                        pending_promo.repo.display()
                    ))
                })?;
                drift::replace_dir(
                    &mut builder,
                    &src_dir,
                    &modified,
                    format!("把 {asset} 的改动写回源仓库（应用时生成新提交）"),
                )?;
                builder.note(PlanNote::info(format!(
                    "会在源仓库提交：{} 的 {} 分支，{} 个文件",
                    crate::scanner::fsutil::display_path(&pending_promo.repo, &self.user_home),
                    pending_promo.branch,
                    committed.len()
                )));
                if !committed.is_empty()
                    && Sources::committed_hash(&pending_promo).as_ref() != Some(&locked.hash)
                {
                    builder.note(PlanNote::warning(
                        "源仓库当前提交里这一项和锁定版不同（例如有人提交过更新的版本），写回会覆盖它；原内容仍在源仓库的 git 历史里",
                    ));
                }
                promoted_files = Some((src_dir, committed));
                builder.defer_promote(pending_promo);
                let new_hash = hash_dir(&modified);
                builder.defer_ingest(crate::library::PendingIngest::SkillDir {
                    name: asset.to_owned(),
                    dir: modified.clone(),
                    origin: crate::library::Origin {
                        source: Some(source.clone()),
                        commit: None,
                        tag: None,
                    },
                    expected_hash: new_hash.clone(),
                    from_promotion: true,
                });
                let mut new_locked = locked.clone();
                new_locked.commit =
                    Some(crate::library::source::PROMOTE_COMMIT_PLACEHOLDER.to_owned());
                new_locked.tag = None;
                new_locked.hash = new_hash;
                if decl.pin.is_some() {
                    let text =
                        std::fs::read_to_string(&manifest_file).map_err(|source| Error::Io {
                            path: manifest_file.clone(),
                            source,
                        })?;
                    let edited = crate::manifest::set_skill_pin(
                        crate::paths::MANIFEST_FILE,
                        &text,
                        asset,
                        crate::library::source::PROMOTE_SHORT_PLACEHOLDER,
                    )?;
                    project.manifest =
                        crate::manifest::parse_manifest(crate::paths::MANIFEST_FILE, &edited)?;
                    builder.write_file(
                        &manifest_file,
                        edited.into_bytes(),
                        format!("{asset} 改为固定新提交"),
                    )?;
                    new_locked.pin =
                        Some(crate::library::source::PROMOTE_SHORT_PLACEHOLDER.to_owned());
                }
                let mut new_lock = lock.clone();
                new_lock.skills.insert(asset.to_owned(), new_locked);
                builder.write_file(
                    &lock_file,
                    new_lock.to_toml()?.into_bytes(),
                    format!("{asset} 锁到新提交"),
                )?;
                if let Some(object) = &drifted.object {
                    match &original {
                        Ok(original) => {
                            drift::replace_dir(
                                &mut builder,
                                object,
                                &original.dir,
                                format!("资产库里的旧正本恢复为 {label}"),
                            )?;
                        }
                        Err(why) => builder.note(PlanNote::warning(format!(
                            "原版取不回（{why}），资产库里的旧正本保持改过的样子"
                        ))),
                    }
                }
                self.sync_into(&mut builder, &project, &new_lock, &library, &sources, &[])?;
                let others: Vec<String> = self
                    .others_using(root, asset, Some(&locked.source), None)
                    .into_iter()
                    .map(|(p, _)| crate::scanner::project_name(&p))
                    .collect();
                if !others.is_empty() {
                    builder.note(PlanNote::info(format!(
                        "另有 {} 个项目也用 {asset}：{}。写回后上游检查会把它们列进「可更新」，逐个决定是否跟进",
                        others.len(),
                        others.join("、")
                    )));
                }
                builder.note(PlanNote::warning(
                    "推送回源仓库会生成新的 git 提交，无法通过方寸快照自动撤销（如需撤回请在源仓库执行 git revert）",
                ));
            }
        }
        builder.defer_ingests(sources.take_deferred());
        builder.set_title(title);
        // 计划列出的就是会动的：同步里整目录替换的文件也逐个列出。
        drift::itemize(&mut builder);
        if let Some((dir, files)) = &promoted_files {
            drift::add_commit_rows(&mut builder, dir, files);
        }
        Ok(self.issue(builder))
    }

    /// 重新检测全部已登记项目的漂移，新出现的各记一条待处理（6.7）。返回要推给界面的事件。
    pub fn refresh_drift(&self) -> Result<Vec<KernelEvent>> {
        self.refresh_drift_inner(None).map(|(events, _)| events)
    }

    /// 文件监听回调使用：先精准失效变更路径的目录哈希缓存，再检测 `fangcun.toml`/`fangcun.lock`
    /// 外部编辑事件（§6.1 #7），最后对受影响项目增量检测漂移。
    pub fn refresh_drift_paths(&self, changed: &[PathBuf]) -> Result<Vec<KernelEvent>> {
        for path in changed {
            self.dir_hashes.invalidate_prefix(path);
        }
        let mut manifest_events = Vec::new();
        let mut seen_manifest_projects = std::collections::BTreeSet::new();
        if let Ok(registered) = crate::registry::load(&self.home) {
            for path in changed {
                let is_manifest_or_lock = path.file_name().is_some_and(|n| {
                    n == crate::paths::MANIFEST_FILE || n == crate::paths::LOCK_FILE
                });
                if !is_manifest_or_lock {
                    continue;
                }
                let Some(parent) = path.parent() else {
                    continue;
                };
                let parent_canon = crate::scanner::fsutil::canonical(parent);
                if let Some(proj) = registered
                    .iter()
                    .find(|p| crate::scanner::fsutil::canonical(&p.path) == parent_canon)
                    && seen_manifest_projects.insert(parent_canon)
                {
                    manifest_events.push(KernelEvent::ManifestChanged {
                        project: ProjectId(proj.path.to_string_lossy().into_owned()),
                    });
                }
            }
        }
        if !manifest_events.is_empty() {
            self.refresh_scan_silently();
        }
        let (mut events, _) = self.refresh_drift_inner(Some(changed))?;
        events.extend(manifest_events);
        Ok(events)
    }

    /// 供 `log` / `pending_count` 等读路径调用：监听器在线且漂移缓存已预热时直接读缓存（O(1)），
    /// 否则执行一次全量检测并复用检测结果，避免二次哈希与重复读台账。
    pub(super) fn ensure_drifts_for_read(&self) -> Result<DriftMap> {
        if self.watcher_active.load(Ordering::Acquire) {
            let guard = self
                .drift_cache
                .read()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            if guard.primed {
                return Ok(guard.by_project.clone());
            }
        }
        let _refresh_guard = self
            .drift_refresh
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if self.watcher_active.load(Ordering::Acquire) {
            let guard = self
                .drift_cache
                .read()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            if guard.primed {
                return Ok(guard.by_project.clone());
            }
        }
        self.refresh_drift_locked(None).map(|(_, drifts)| drifts)
    }

    fn refresh_drift_inner(
        &self,
        changed: Option<&[PathBuf]>,
    ) -> Result<(Vec<KernelEvent>, DriftMap)> {
        let _refresh_guard = self
            .drift_refresh
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        self.refresh_drift_locked(changed)
    }

    fn refresh_drift_locked(
        &self,
        changed: Option<&[PathBuf]>,
    ) -> Result<(Vec<KernelEvent>, DriftMap)> {
        let registered = crate::registry::load(&self.home)?;
        if registered.is_empty() {
            let mut cache = self
                .drift_cache
                .write()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            cache.by_project.clear();
            cache.primed = true;
            return Ok((Vec::new(), HashMap::new()));
        }

        let objects_dir = self.home.library_dir().join("objects");
        let projects: Vec<(PathBuf, PathBuf)> = registered
            .iter()
            .map(|p| (p.path.clone(), crate::scanner::fsutil::canonical(&p.path)))
            .collect();

        let (full, targets): (bool, Vec<(PathBuf, PathBuf)>) = match changed {
            Some(paths) if !paths.is_empty() => {
                let primed = self
                    .drift_cache
                    .read()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .primed;
                if !primed {
                    (true, projects)
                } else {
                    let objects_canon = crate::scanner::fsutil::canonical(&objects_dir);
                    let home_canon = crate::scanner::fsutil::canonical(self.home.root());
                    let changed_canons: Vec<PathBuf> = paths
                        .iter()
                        .map(|p| crate::scanner::fsutil::canonical(p))
                        .collect();
                    let touches_shared = changed_canons.iter().any(|c| {
                        c.starts_with(&objects_canon)
                            || objects_canon.starts_with(c)
                            || c.starts_with(&home_canon)
                    });
                    if touches_shared {
                        (true, projects)
                    } else {
                        let matched: Vec<(PathBuf, PathBuf)> = projects
                            .iter()
                            .filter(|(_, p_canon)| {
                                changed_canons
                                    .iter()
                                    .any(|c| c.starts_with(p_canon) || p_canon.starts_with(c))
                            })
                            .cloned()
                            .collect();
                        if matched.is_empty() {
                            (true, projects)
                        } else {
                            (false, matched)
                        }
                    }
                }
            }
            _ => (true, projects),
        };

        let detect_one = |root: &Path| -> Vec<Drifted> {
            let Ok(ledger) = Ledger::load(&self.home, root) else {
                return Vec::new();
            };
            drift::detect_cached(root, &ledger, &objects_dir, &self.dir_hashes)
        };

        let detected: Vec<(PathBuf, PathBuf, Vec<Drifted>)> = if targets.len() <= 1 {
            targets
                .into_iter()
                .map(|(root, canon)| {
                    let found = detect_one(&root);
                    (root, canon, found)
                })
                .collect()
        } else {
            let n_threads = std::thread::available_parallelism()
                .map(std::num::NonZeroUsize::get)
                .unwrap_or(4)
                .min(targets.len());
            let chunk_size = targets.len().div_ceil(n_threads);
            std::thread::scope(|scope| {
                let handles: Vec<_> = targets
                    .chunks(chunk_size)
                    .map(|chunk| {
                        scope.spawn(|| {
                            chunk
                                .iter()
                                .map(|(root, canon)| {
                                    (root.clone(), canon.clone(), detect_one(root))
                                })
                                .collect::<Vec<_>>()
                        })
                    })
                    .collect();
                handles
                    .into_iter()
                    .filter_map(|h| h.join().ok())
                    .flatten()
                    .collect()
            })
        };

        let all_drifts = {
            let mut cache = self
                .drift_cache
                .write()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            if full {
                cache.by_project.clear();
                cache.primed = true;
            }
            for (_, canon, found) in &detected {
                cache.by_project.insert(canon.clone(), found.clone());
            }
            cache.by_project.clone()
        };

        let mut events = Vec::new();
        if detected.iter().any(|(_, _, found)| !found.is_empty()) {
            let snapshot = self.journal.read_snapshot()?;
            let mut canon_cache: HashMap<String, PathBuf> = HashMap::new();
            let mut live_map = build_newest_live_map(&snapshot.records, &mut canon_cache);
            let library = Library::open(&self.home).ok();

            for (root, canon, found) in &detected {
                if found.is_empty() {
                    continue;
                }
                let mut lock: Option<Option<Lock>> = None;
                for drifted in found {
                    let key = (canon.clone(), drifted.asset.clone());
                    if live_map.get(&key).is_some_and(Option::is_some) {
                        continue;
                    }
                    let lock_ref = lock
                        .get_or_insert_with(|| Lock::load(root).ok().flatten())
                        .as_ref();
                    let info = self.drift_info_with(
                        root,
                        drifted,
                        lock_ref,
                        library.as_ref(),
                        Some(&registered),
                    );
                    let record = drift_record(root, drifted, &info, self.watch_trigger());
                    let id = record.id.clone();
                    let _ = self.journal.record(record);
                    live_map.insert(key, Some(id));
                    events.push(KernelEvent::DriftDetected {
                        project: ProjectId(root.to_string_lossy().into_owned()),
                        asset: drifted.asset.clone(),
                    });
                }
            }
            if !events.is_empty() {
                events.push(KernelEvent::JournalChanged);
            }
        }
        Ok((events, all_drifts))
    }

    /// 生效上下文里受管的 skill 挂上漂移块与可更新块（6.3）。
    pub(super) fn attach_drift_update(
        &self,
        context: &mut crate::resolver::EffectiveContext,
        root: &Path,
    ) {
        let drifts = self.drifts_for_read(root).unwrap_or_default();
        let lock = Lock::load(root).ok().flatten();
        let upstream = UpstreamState::load(&self.home).unwrap_or_default();
        let mut locks = LockCache::default();
        locks.insert(root, lock.clone());
        let library = (!drifts.is_empty() || !upstream.entries.is_empty())
            .then(|| Library::open(&self.home).ok())
            .flatten();
        let registered = (!drifts.is_empty())
            .then(|| crate::registry::load(&self.home).ok())
            .flatten();
        for item in context.items.iter_mut().filter(|i| {
            i.kind == crate::model::AssetKind::Skill
                && matches!(
                    i.scope,
                    crate::model::Scope::Project | crate::model::Scope::Bundle
                )
                && i.overridden_by.is_none()
        }) {
            let has_drift = if let Some(drifted) = drifts.iter().find(|d| d.asset == item.name) {
                let info = self.drift_info_with(
                    root,
                    drifted,
                    lock.as_ref(),
                    library.as_ref(),
                    registered.as_deref(),
                );
                item.state = Some(crate::model::AssetState::Drifted);
                item.label = "本地已改".to_owned();
                item.reason = format!(
                    "项目清单固定使用 {} 版本。\n但项目内这份文件已被本地修改，与锁定的版本不一致。",
                    info.locked
                );
                item.drift = Some(info);
                true
            } else {
                false
            };
            // Blocker-6：允许单资产同时挂 `drift` 与 `update` 双态，避免隐藏并发上游更新。
            if !upstream.entries.is_empty()
                && let Some(update) =
                    self.update_info_with(root, &item.name, &upstream, library.as_ref(), &mut locks)
            {
                if has_drift {
                    item.label = "本地有修改 · 有新版".to_owned();
                } else {
                    item.state = Some(crate::model::AssetState::Updatable);
                    item.label = format!("可更新 ↑ {}", update.to);
                }
                item.update = Some(update);
            }
        }
    }

    /// 监听器要盯的目录：资产库的正本（链接模式的漂移改在这里）、各已登记项目的
    /// `.agents/skills`（入库模式的实体）以及清单/锁文件（§6.1 #7）。
    pub fn watch_paths(&self) -> Vec<PathBuf> {
        let mut out = Vec::new();
        if let Ok(library) = Library::open(&self.home) {
            out.push(library.objects_dir());
        }
        if let Ok(registered) = crate::registry::load(&self.home) {
            for p in registered {
                out.push(p.path.join(crate::materializer::sync::SHARED_SKILLS));
                let manifest = p.path.join(crate::paths::MANIFEST_FILE);
                if manifest.exists() {
                    out.push(manifest);
                }
                let lock = p.path.join(crate::paths::LOCK_FILE);
                if lock.exists() {
                    out.push(lock);
                }
            }
        }
        out
    }

    /// 带递归标记的监听规格：项目根目录非递归监听以可靠捕获 `fangcun.toml`/`fangcun.lock` 原子重命名编辑。
    pub fn watch_specs(&self) -> Vec<crate::watcher::WatchSpec> {
        use crate::watcher::WatchSpec;
        let mut out = Vec::new();
        if let Ok(library) = Library::open(&self.home) {
            out.push(WatchSpec {
                path: library.objects_dir(),
                recursive: true,
            });
        }
        if let Ok(registered) = crate::registry::load(&self.home) {
            for p in registered {
                out.push(WatchSpec {
                    path: p.path.join(crate::materializer::sync::SHARED_SKILLS),
                    recursive: true,
                });
                // 非递归监听项目根，捕获外部编辑器对 `fangcun.toml` / `fangcun.lock` 的保存和原子替换，
                // 绝不递归扫描 node_modules / target。
                out.push(WatchSpec {
                    path: p.path,
                    recursive: false,
                });
            }
        }
        out
    }

    /// 文件监听发现的记作「文件监听」，命令行顺带发现的记作「命令行」。
    fn watch_trigger(&self) -> Trigger {
        match self.origin {
            Trigger::Cli => Trigger::Cli,
            _ => Trigger::Watcher,
        }
    }

    /// 读记录时，待处理的漂移、可更新按现状判断：已经处理过的显示「已记录」（6.7）。
    pub(super) fn settle_pending_with(
        &self,
        records: &mut [Record],
        precomputed_drifts: Option<&HashMap<PathBuf, Vec<Drifted>>>,
    ) {
        let mut has_pending_drift = false;
        let mut has_pending_updatable = false;
        for r in records.iter() {
            if r.status != RecordStatus::Pending || r.subject.is_none() {
                continue;
            }
            match r.kind {
                RecordKind::Drift => has_pending_drift = true,
                RecordKind::Updatable => has_pending_updatable = true,
                _ => {}
            }
        }
        if !has_pending_drift && !has_pending_updatable {
            return;
        }

        let mut canon_cache: HashMap<String, PathBuf> = HashMap::new();
        let newest_live = if has_pending_drift {
            build_newest_live_map(records, &mut canon_cache)
        } else {
            HashMap::new()
        };
        let upstream =
            has_pending_updatable.then(|| UpstreamState::load(&self.home).unwrap_or_default());
        let mut locks = LockCache::default();
        let mut extra_drifts: HashMap<PathBuf, Vec<Drifted>> = HashMap::new();
        let mut updatable_memo: HashMap<(String, String), bool> = HashMap::new();

        for record in records.iter_mut() {
            if record.status != RecordStatus::Pending {
                continue;
            }
            let Some(subject) = &record.subject else {
                continue;
            };
            let still = match record.kind {
                RecordKind::Drift => record.project.as_ref().is_some_and(|p| {
                    let canon = cached_canonical(&p.0, &mut canon_cache);
                    let is_newest = newest_live
                        .get(&(canon.clone(), subject.asset.clone()))
                        .and_then(|id| id.as_deref())
                        == Some(record.id.as_str());
                    if !is_newest {
                        return false;
                    }
                    let drifted =
                        if let Some(found) = precomputed_drifts.and_then(|m| m.get(&canon)) {
                            found
                        } else {
                            extra_drifts
                                .entry(canon)
                                .or_insert_with(|| self.drifts(Path::new(&p.0)).unwrap_or_default())
                        };
                    drifted.iter().any(|d| d.asset == subject.asset)
                }),
                RecordKind::Updatable => subject.version.as_deref().is_some_and(|to| {
                    let key = (subject.asset.clone(), to.to_owned());
                    if let Some(&hit) = updatable_memo.get(&key) {
                        return hit;
                    }
                    let live = upstream
                        .as_ref()
                        .is_some_and(|u| u.has_live_cached(&subject.asset, to, &mut locks));
                    updatable_memo.insert(key, live);
                    live
                }),
                _ => true,
            };
            if !still {
                record.status = RecordStatus::Recorded;
            }
        }
    }

    /// 零拷贝统计结算后仍为 `Pending` 的记录数（供侧栏 `overview` 使用，不克隆整份记录表）。
    pub(super) fn count_settled_pending(
        &self,
        records: &[Record],
        precomputed_drifts: Option<&HashMap<PathBuf, Vec<Drifted>>>,
    ) -> usize {
        let mut total_pending = 0usize;
        let mut has_pending_drift = false;
        let mut has_pending_updatable = false;
        for r in records {
            if r.status != RecordStatus::Pending {
                continue;
            }
            total_pending += 1;
            if r.subject.is_none() {
                continue;
            }
            match r.kind {
                RecordKind::Drift => has_pending_drift = true,
                RecordKind::Updatable => has_pending_updatable = true,
                _ => {}
            }
        }
        if total_pending == 0 || (!has_pending_drift && !has_pending_updatable) {
            return total_pending;
        }

        let mut canon_cache: HashMap<String, PathBuf> = HashMap::new();
        let newest_live = if has_pending_drift {
            build_newest_live_map(records, &mut canon_cache)
        } else {
            HashMap::new()
        };
        let upstream =
            has_pending_updatable.then(|| UpstreamState::load(&self.home).unwrap_or_default());
        let mut locks = LockCache::default();
        let mut extra_drifts: HashMap<PathBuf, Vec<Drifted>> = HashMap::new();
        let mut updatable_memo: HashMap<(String, String), bool> = HashMap::new();

        let mut count = 0usize;
        for record in records {
            if record.status != RecordStatus::Pending {
                continue;
            }
            let Some(subject) = &record.subject else {
                count += 1;
                continue;
            };
            let still = match record.kind {
                RecordKind::Drift => record.project.as_ref().is_some_and(|p| {
                    let canon = cached_canonical(&p.0, &mut canon_cache);
                    let is_newest = newest_live
                        .get(&(canon.clone(), subject.asset.clone()))
                        .and_then(|id| id.as_deref())
                        == Some(record.id.as_str());
                    if !is_newest {
                        return false;
                    }
                    let drifted =
                        if let Some(found) = precomputed_drifts.and_then(|m| m.get(&canon)) {
                            found
                        } else {
                            extra_drifts
                                .entry(canon)
                                .or_insert_with(|| self.drifts(Path::new(&p.0)).unwrap_or_default())
                        };
                    drifted.iter().any(|d| d.asset == subject.asset)
                }),
                RecordKind::Updatable => subject.version.as_deref().is_some_and(|to| {
                    let key = (subject.asset.clone(), to.to_owned());
                    if let Some(&hit) = updatable_memo.get(&key) {
                        return hit;
                    }
                    let live = upstream
                        .as_ref()
                        .is_some_and(|u| u.has_live_cached(&subject.asset, to, &mut locks));
                    updatable_memo.insert(key, live);
                    live
                }),
                _ => true,
            };
            if still {
                count += 1;
            }
        }
        count
    }
}

/// 原版取不回时还能做什么。写回源仓库只有本地来源能用。
fn without_original(local_source: bool) -> &'static str {
    if local_source {
        "只能写回源仓库或转为项目独立文件"
    } else {
        "只能转为项目独立文件"
    }
}

fn cached_canonical(raw: &str, cache: &mut HashMap<String, PathBuf>) -> PathBuf {
    if let Some(hit) = cache.get(raw) {
        return hit.clone();
    }
    let real = crate::scanner::fsutil::canonical(Path::new(raw));
    cache.insert(raw.to_owned(), real.clone());
    real
}

/// 一次 O(R) 扫描构建每个 `(规范项目根, 资产名)` 最新的待处理漂移记录编号；
/// 如果最新碰到的是 `Applied`（已处理），记为 `None`。
fn build_newest_live_map(
    records: &[Record],
    canon_cache: &mut HashMap<String, PathBuf>,
) -> HashMap<(PathBuf, String), Option<String>> {
    let mut map: HashMap<(PathBuf, String), Option<String>> = HashMap::new();
    for record in records {
        if record.kind != RecordKind::Drift {
            continue;
        }
        let (Some(project), Some(subject)) = (&record.project, &record.subject) else {
            continue;
        };
        let entry_val = match record.status {
            RecordStatus::Pending => Some(record.id.clone()),
            RecordStatus::Applied => None,
            _ => continue,
        };
        let canon = cached_canonical(&project.0, canon_cache);
        map.entry((canon, subject.asset.clone()))
            .or_insert(entry_val);
    }
    map
}

fn drift_record(root: &Path, drifted: &Drifted, info: &DriftInfo, trigger: Trigger) -> Record {
    let at = Timestamp::now();
    Record {
        id: format!("drift-{}-{}-{}", at.0, std::process::id(), drifted.asset),
        at,
        kind: RecordKind::Drift,
        title: format!("{} 的本地文件被修改", drifted.asset),
        project: Some(ProjectId(root.to_string_lossy().into_owned())),
        project_label: crate::scanner::project_name(root),
        trigger,
        snapshot: None,
        snapshots: Vec::new(),
        reverts: None,
        status: RecordStatus::Pending,
        summary: format!(
            "{}请到项目页选择处理方式：写回源仓库、还原锁定版或转为项目独立文件。",
            info.summary
        ),
        files: info
            .files
            .iter()
            .map(|f| RecordFile {
                op: if f.op == FileOp::Read {
                    FileOp::Modify
                } else {
                    f.op
                },
                path: format!("{}/{}", drifted.path, f.path),
                note: Some(format!("+{} −{}", f.added, f.removed)),
            })
            .collect(),
        // 待处理的漂移附「看差异」的命令，三个动作在它的输出里（第 5 节）。
        command: Some(format!("fangcun drift {}", drifted.asset)),
        output: None,
        subject: Some(Subject {
            asset: drifted.asset.clone(),
            version: None,
        }),
        finding: None,
        irrevocable_reason: None,
        revert_hint: None,
    }
}
