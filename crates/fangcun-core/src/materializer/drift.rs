//! 漂移（F4、6.3、6.9、M1-15）：受管副本被改了，和锁里的内容哈希对不上。
//!
//! - **入库模式**：项目里 `.agents/skills/<名称>` 是实体目录，比它和台账里记的哈希。
//! - **链接模式**：项目里是指向资产库正本的软链，Agent 改的其实是正本，所有链到它的项目一起变。
//!   正本目录的名字就是它该有的哈希，比这两个（9.3：监听正本，处理时先保存再还原）。
//! - 开发模式（`[dev]`）链到本地来源目录，不报漂移（7.4）。
//!
//! 三种处理都出变更计划（9.3）：
//! - **丢弃**：入库模式按资产库正本写回；链接模式从来源按锁取回原版，写回正本。
//!   改过的内容进快照，对这条记录回滚就能找回（6.7 回滚规则第 4 条）。
//! - **分叉**：清单和锁里去掉这一项，`.agents/skills/<名称>` 变成项目自己的实体目录，提交进仓库；
//!   链接模式的正本还原成原版，免得别的项目跟着变。
//! - **回流**：只对 `local:` 来源。修改写回来源目录、在那里提交，本项目 pin 到新提交；
//!   分支在应用后才挪（[`crate::library::source::Sources::finish_promote`]）。

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::ledger::{Ledger, PathKind};
use super::{After, Change, ChangeOp, PlanBuilder, State};
use crate::journal::FileOp;
use crate::library::IngestFile;
use crate::library::content::{DirHashCache, HashedFile, hash_dir, hashed_files};
use crate::model::ContentHash;
use crate::{Error, Result};

/// 一处漂移。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Drifted {
    pub asset: String,
    /// 项目里受管的那个路径，相对项目根目录。
    pub path: String,
    /// 链接模式：被改的资产库正本。入库模式为空。
    pub object: Option<PathBuf>,
    /// 锁里（台账里）记的哈希。
    pub locked: ContentHash,
    pub current: ContentHash,
}

impl Drifted {
    /// 改过之后的内容在哪：链接模式是正本，入库模式是项目里的目录。
    pub fn modified_dir(&self, root: &Path) -> PathBuf {
        self.object.clone().unwrap_or_else(|| root.join(&self.path))
    }
}

/// 漂移的三种处理（F4）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "kebab-case")]
#[ts(export)]
pub enum DriftChoice {
    /// 回流到来源。
    Promote,
    /// 丢弃修改。
    Discard,
    /// 分叉为项目专属。
    Fork,
}

/// 按台账找这个项目的漂移。`objects` 是资产库的正本目录。
pub fn detect(root: &Path, ledger: &Ledger, objects: &Path) -> Vec<Drifted> {
    detect_with(root, ledger, objects, hash_dir)
}

/// 使用共享 `DirHashCache` 检测漂移：未改动的受管目录仅做 stat-tree 校验，零读盘重算 SHA-256。
pub fn detect_cached(
    root: &Path,
    ledger: &Ledger,
    objects: &Path,
    cache: &DirHashCache,
) -> Vec<Drifted> {
    detect_with(root, ledger, objects, |dir| cache.hash_dir(dir))
}

fn detect_with(
    root: &Path,
    ledger: &Ledger,
    objects: &Path,
    hash_of: impl Fn(&Path) -> ContentHash,
) -> Vec<Drifted> {
    let mut out = Vec::new();
    for owned in &ledger.paths {
        match owned.kind {
            PathKind::SkillDir => {
                let Some(locked) = &owned.hash else {
                    continue;
                };
                let path = root.join(&owned.path);
                if State::read(&path).ok() != Some(State::Dir) {
                    continue;
                }
                let current = hash_of(&path);
                if current.0 != *locked {
                    out.push(Drifted {
                        asset: owned.asset.clone(),
                        path: owned.path.clone(),
                        object: None,
                        locked: ContentHash(locked.clone()),
                        current,
                    });
                }
            }
            PathKind::SkillLink => {
                let Some(target) = owned.target.as_deref().map(PathBuf::from) else {
                    continue;
                };
                if !target.starts_with(objects) || !target.is_dir() {
                    continue;
                }
                let Some(name) = target.file_name().map(|n| n.to_string_lossy().into_owned())
                else {
                    continue;
                };
                let current = hash_of(&target);
                if current.0 != name {
                    out.push(Drifted {
                        asset: owned.asset.clone(),
                        path: owned.path.clone(),
                        object: Some(target),
                        locked: ContentHash(name),
                        current,
                    });
                }
            }
            PathKind::ToolLink | PathKind::Mirror => {}
        }
    }
    out
}

/// 把 `dest` 目录改成和 `from` 一样：多出来的文件删掉，不同的改写，一样的不动。
/// 每个动到的文件单独一行；`detail` 挂在第一个改写的文件上。返回改了几个文件。
pub fn replace_dir(
    builder: &mut PlanBuilder,
    dest: &Path,
    from: &Path,
    detail: String,
) -> Result<usize> {
    let files: Vec<IngestFile> = hashed_files(from)
        .into_iter()
        .map(|f| IngestFile {
            mode: super::snapshot::file_mode(&f.source),
            rel: f.rel,
            bytes: f.bytes,
        })
        .collect();
    let wanted: BTreeSet<PathBuf> = files.iter().map(|f| dest.join(&f.rel)).collect();
    let current = State::read(dest)?;
    let mut changed = 0;
    // 原来是软链或文件时换成目录，说明挂在目录这一行上。
    let mut detail = Some(detail);
    if current == State::Dir {
        remove_extra(builder, dest, &wanted, KEPT, &mut changed)?;
    } else {
        builder.dir(dest, detail.take().unwrap_or_default())?;
    }
    changed += write_tree(builder, dest, &files, current == State::Dir, detail)?;
    Ok(changed)
}

/// 把 `files` 写进 `dest`：内容和可执行位都对得上的不动。返回写了几个文件。
/// `was_dir`：`dest` 本来就是目录；`detail` 挂在第一个改写的文件上。
pub(super) fn write_tree(
    builder: &mut PlanBuilder,
    dest: &Path,
    files: &[IngestFile],
    was_dir: bool,
    mut detail: Option<String>,
) -> Result<usize> {
    let mut written = 0;
    for file in files {
        let target = dest.join(&file.rel);
        // 上级这次从软链换成目录时现在读到的是软链那头的东西，只改大小写时读到的是要删掉的
        // 旧名：内容一样也得写。
        let same = was_dir
            && !builder.under_replaced(&target)
            && !builder.vacated(&target)
            && State::read(&target).ok()
                == Some(State::File(crate::library::content::hash_bytes(
                    &file.bytes,
                )))
            && (super::snapshot::file_mode(&target) & 0o111 != 0) == (file.mode & 0o111 != 0);
        if same {
            continue;
        }
        let line = detail.take().unwrap_or_default();
        builder.write_file_mode(&target, file.bytes.clone(), file.mode, line)?;
        written += 1;
    }
    Ok(written)
}

/// 写回源仓库时改它的工作目录：只动 `files`（和提交同一份清单）里列的，别的文件、软链一概不碰。
/// `detail` 挂在第一个改写的文件上。
pub(crate) fn write_listed(
    builder: &mut PlanBuilder,
    dest: &Path,
    from: &Path,
    files: &[(String, FileOp)],
    detail: String,
) -> Result<()> {
    let contents: BTreeMap<String, HashedFile> = hashed_files(from)
        .into_iter()
        .map(|f| (f.rel.clone(), f))
        .collect();
    let writes: Vec<(&Path, &HashedFile)> = files
        .iter()
        .filter(|(_, op)| *op != FileOp::Remove)
        .filter_map(|(rel, _)| Some((Path::new(rel), contents.get(rel)?)))
        .collect();
    let mut gone: BTreeSet<PathBuf> = BTreeSet::new();
    for (rel, _) in files.iter().filter(|(_, op)| *op == FileOp::Remove) {
        let path = dest.join(rel);
        // 上级已经不是目录时这个文件本来就不在。
        if matches!(State::read(&path), Ok(State::File(_))) {
            gone.insert(path);
        }
    }
    let removed: Vec<PathBuf> = gone.iter().cloned().collect();
    // 文件换成目录：这个位置不单列删除，建目录时顶掉它。
    let mut turned: BTreeSet<PathBuf> = BTreeSet::new();
    for (rel, _) in &writes {
        for up in rel.ancestors().skip(1) {
            let path = dest.join(up);
            if up != Path::new("") && gone.contains(&path) {
                turned.insert(path);
            }
        }
    }
    for path in removed.iter().filter(|p| !turned.contains(*p)) {
        builder.remove(path, String::new())?;
    }
    // 删空了的目录一起去掉，深的在前。
    let mut dirs: Vec<PathBuf> = removed
        .iter()
        .flat_map(|p| {
            p.ancestors()
                .skip(1)
                .take_while(|d| *d != dest && d.starts_with(dest))
        })
        .map(Path::to_path_buf)
        .collect();
    dirs.sort();
    dirs.dedup();
    for dir in dirs.iter().rev() {
        let entries = std::fs::read_dir(dir).map_err(super::snapshot::io(dir))?;
        let emptied = entries.flatten().all(|e| gone.contains(&e.path()));
        if !emptied
            || writes
                .iter()
                .any(|(rel, _)| dest.join(rel).starts_with(dir) && dest.join(rel) != *dir)
        {
            continue;
        }
        gone.insert(dir.clone());
        // 目录换成文件：写文件时顶掉这个空目录，不单列删除。
        if !writes.iter().any(|(rel, _)| dest.join(rel) == *dir) {
            builder.remove(dir, String::new())?;
        }
    }
    // 只改大小写时上级目录现在读到的还是旧名，同样要重建；浅的在前。
    let mut ups: BTreeSet<PathBuf> = turned;
    ups.extend(writes.iter().flat_map(|(rel, _)| {
        rel.ancestors()
            .skip(1)
            .filter(|up| *up != Path::new(""))
            .map(|up| dest.join(up))
            .filter(|path| builder.vacated(path))
    }));
    for path in &ups {
        builder.dir(path, String::new())?;
    }
    // 只改大小写的改名：大小写不敏感的盘上两个名字是同一个文件，删了旧名就得重写新名。
    let renamed: BTreeSet<String> = removed
        .iter()
        .map(|p| p.to_string_lossy().to_lowercase())
        .collect();
    let mut detail = Some(detail);
    for (rel, file) in writes {
        let target = dest.join(rel);
        let source_mode = super::snapshot::file_mode(&file.source);
        let mut mode = source_mode;
        let now = if builder.under_replaced(&target) {
            State::Absent
        } else {
            State::read(&target)?
        };
        match now {
            State::File(hash) => {
                let current = super::snapshot::file_mode(&target);
                let wanted = source_mode & 0o111 != 0;
                // 已有的文件只跟着改可执行位，别的权限保持原样。
                mode = match (wanted, current & 0o111 != 0) {
                    (true, false) => current | ((current & 0o444) >> 2),
                    (false, true) => current & !0o111,
                    _ => current,
                };
                if mode == current
                    && hash == crate::library::content::hash_bytes(&file.bytes)
                    && !renamed.contains(&target.to_string_lossy().to_lowercase())
                {
                    continue;
                }
            }
            State::Dir if !gone.contains(&target) && !builder.vacated(&target) => {
                return Err(Error::Blocked(format!(
                    "写回源仓库：{} 是一个目录，里面有方寸不会改动的文件，无法替换为同名文件。源仓库和项目都没有改动",
                    target.display()
                )));
            }
            _ => {}
        }
        let line = detail.take().unwrap_or_default();
        builder.write_file_mode(&target, file.bytes.clone(), mode, line)?;
    }
    Ok(())
}

/// 不参与内容哈希的东西不算漂移，处理漂移时留着。
const KEPT: &[&str] = &[".git", "__pycache__", "__pypackages__", "metadata.json"];

/// 删掉 `dir` 里不在 `keep` 里的东西（不跟随软链），子目录先删里面的；名字在 `spared`
/// 里的不动。返回删完之后这个目录是不是空的，删掉的文件数记进 `changed`。
pub(super) fn remove_extra(
    builder: &mut PlanBuilder,
    dir: &Path,
    keep: &BTreeSet<PathBuf>,
    spared: &[&str],
    changed: &mut usize,
) -> Result<bool> {
    let mut entries: Vec<PathBuf> = std::fs::read_dir(dir)
        .map(|e| e.flatten().map(|e| e.path()).collect())
        .unwrap_or_default();
    entries.sort();
    let mut empty = true;
    for entry in entries {
        if entry
            .file_name()
            .is_some_and(|n| spared.contains(&n.to_string_lossy().as_ref()))
        {
            empty = false;
            continue;
        }
        let wanted = keep.contains(&entry);
        let wanted_below = keep.iter().any(|k| k != &entry && k.starts_with(&entry));
        match State::read(&entry)? {
            State::Dir => {
                let emptied = remove_extra(builder, &entry, keep, spared, changed)?;
                if emptied && !wanted_below {
                    builder.remove(&entry, String::new())?;
                }
                // 还留着东西，或者这个位置要放别的：目录不算空。
                if !emptied || wanted_below || wanted {
                    empty = false;
                }
            }
            State::Absent => {}
            // 这里该是目录（它下面有要写的文件）：先换成目录，免得顺着软链写到别处。
            _ if wanted_below => {
                builder.dir(&entry, String::new())?;
                empty = false;
            }
            _ if wanted => empty = false,
            _ => {
                builder.remove(&entry, String::new())?;
                *changed += 1;
            }
        }
    }
    Ok(empty)
}

/// 让计划的行和要做的动作一一对应：每个会改变磁盘的动作一行（补目录、同步里整目录替换的文件
/// 也单列），不改变什么的动作不列。不带动作的行（钥匙串、源仓库提交）原样留着。
pub(crate) fn itemize(builder: &mut PlanBuilder) {
    let acted: BTreeSet<&Path> = builder
        .body
        .actions
        .iter()
        .map(|a| a.path.as_path())
        .collect();
    let (mut rows, other): (Vec<Change>, Vec<Change>) = std::mem::take(&mut builder.changes)
        .into_iter()
        .partition(|c| acted.contains(c.path.as_path()));
    let mut listed = Vec::with_capacity(builder.body.actions.len() + other.len());
    for action in &builder.body.actions {
        let Some((op, generic)) = effect(&action.before, &action.after, &action.path) else {
            continue;
        };
        let detail = rows
            .iter()
            .position(|c| c.path == action.path)
            .map(|at| rows.swap_remove(at).detail)
            .filter(|d| !d.is_empty())
            .unwrap_or_else(|| generic.to_owned());
        listed.push(Change {
            op,
            path: action.path.clone(),
            detail,
            diff: None,
        });
    }
    listed.extend(other);
    builder.changes = listed;
}

/// 一个动作对磁盘的实际效果，什么都不变时为空。
fn effect(before: &State, after: &After, path: &Path) -> Option<(ChangeOp, &'static str)> {
    match (before, after) {
        (State::Absent, After::Absent) | (State::Dir, After::Dir) => None,
        (State::Absent, After::Dir) => Some((ChangeOp::Add, "新建目录")),
        (State::Absent, After::Symlink(_)) => Some((ChangeOp::Add, "新建链接")),
        (State::Absent, After::File { .. }) => Some((ChangeOp::Add, "新增文件")),
        (State::Dir, After::Absent) => Some((ChangeOp::Remove, "删除空目录")),
        (_, After::Absent) => Some((ChangeOp::Remove, "删除文件")),
        (State::Symlink(now), After::Symlink(next)) if now == next => None,
        (State::File(hash), After::File { bytes, mode })
            if *hash == crate::library::content::hash_bytes(bytes)
                && mode.is_none_or(|m| m == super::snapshot::file_mode(path)) =>
        {
            None
        }
        (_, After::File { .. }) => Some((ChangeOp::Modify, "改写文件")),
        (_, After::Dir) => Some((ChangeOp::Modify, "换成目录")),
        (_, After::Symlink(_)) => Some((ChangeOp::Modify, "换成链接")),
    }
}

/// 回流的提交改了、但工作目录里不用动的文件（例如来源里已经是这个内容、还没提交）也要列出来。
pub(crate) fn add_commit_rows(builder: &mut PlanBuilder, dir: &Path, files: &[(String, FileOp)]) {
    for (rel, op) in files {
        let path = dir.join(rel);
        if builder.changes.iter().any(|c| c.path == path) {
            continue;
        }
        builder.changes.push(Change {
            op: match op {
                FileOp::Add => ChangeOp::Add,
                FileOp::Remove => ChangeOp::Remove,
                FileOp::Modify | FileOp::Read => ChangeOp::Modify,
            },
            path,
            detail: "工作区不用改，写进提交".to_owned(),
            diff: None,
        });
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use crate::materializer::ledger::OwnedPath;
    use std::fs;

    #[test]
    fn finds_vendor_and_link_drift() {
        let base = std::env::temp_dir().join(format!("fangcun-drift-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let root = base.join("proj");
        let objects = base.join("objects");
        let vendored = root.join(".agents/skills/v");
        fs::create_dir_all(&vendored).unwrap();
        fs::write(vendored.join("SKILL.md"), "v1\n").unwrap();
        let v_hash = hash_dir(&vendored);
        let tmp = base.join("tmp");
        fs::create_dir_all(&tmp).unwrap();
        fs::write(tmp.join("SKILL.md"), "l1\n").unwrap();
        let l_hash = hash_dir(&tmp);
        let object = objects.join(&l_hash.0);
        fs::create_dir_all(objects.parent().unwrap()).unwrap();
        fs::create_dir_all(&objects).unwrap();
        fs::rename(&tmp, &object).unwrap();
        let ledger = Ledger {
            project: root.clone(),
            paths: vec![
                OwnedPath {
                    path: ".agents/skills/v".to_owned(),
                    asset: "v".to_owned(),
                    kind: PathKind::SkillDir,
                    target: None,
                    hash: Some(v_hash.0.clone()),
                },
                OwnedPath {
                    path: ".agents/skills/l".to_owned(),
                    asset: "l".to_owned(),
                    kind: PathKind::SkillLink,
                    target: Some(object.to_string_lossy().into_owned()),
                    hash: Some(l_hash.0.clone()),
                },
            ],
            ..Ledger::default()
        };
        assert!(detect(&root, &ledger, &objects).is_empty());
        fs::write(vendored.join("SKILL.md"), "v2\n").unwrap();
        fs::write(object.join("SKILL.md"), "l2\n").unwrap();
        let found = detect(&root, &ledger, &objects);
        let names: Vec<&str> = found.iter().map(|d| d.asset.as_str()).collect();
        assert_eq!(names, ["v", "l"]);
        assert!(found[1].object.is_some());
        fs::remove_dir_all(&base).unwrap();
    }
}
