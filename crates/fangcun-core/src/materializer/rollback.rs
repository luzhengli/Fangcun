//! 回滚（F6、6.7「回滚规则」、M1-11）：撤销一条写入记录，按它留的快照逐字节还原。
//!
//! - 只动那次变更写过的路径（规则 1）。回滚本身也走变更计划、留快照，可以再撤销（规则 2）。
//! - 一条记录跨几个范围时一起回滚（规则 3）。
//! - 快照里每个路径记着写入后的样子（`after`）。现在的样子和它不同，说明后来别的变更动过：
//!   这些行写明「快照 #N 之后也改过这个文件」，计划不能应用，提示先回滚后面那条（规则 6）。
//! - 资产库里的正本不随回滚删除（规则 5）：回滚只还原项目和工具目录里的文件。

use std::collections::BTreeSet;
use std::path::Path;

use super::snapshot::{self, Saved, Snapshot, SnapshotScope};
use super::{PlanBuilder, State};
use crate::journal::{Record, RecordKind, RecordStatus};
use crate::model::{PlanNote, SnapshotId};
use crate::paths::FangcunHome;
use crate::{Error, Result};

/// 记录留下的快照：范围和编号。旧记录只有 `snapshot` 和 `project` 两个字段。
pub fn scopes_of(record: &Record) -> Vec<(SnapshotScope, SnapshotId)> {
    if !record.snapshots.is_empty() {
        return record
            .snapshots
            .iter()
            .map(|s| {
                let scope = match &s.project {
                    Some(p) => SnapshotScope::Project(p.0.clone().into()),
                    None => SnapshotScope::Global,
                };
                (scope, s.id)
            })
            .collect();
    }
    match (record.snapshot, &record.project) {
        (Some(id), Some(p)) => vec![(SnapshotScope::Project(p.0.clone().into()), id)],
        (Some(id), None) => vec![(SnapshotScope::Global, id)],
        _ => Vec::new(),
    }
}

/// 回滚前先看能不能回滚（规则 7、密钥、不可撤销回流、已回滚、快照过期）。
pub fn check(home: &FangcunHome, record: &Record) -> Result<Vec<(SnapshotScope, Snapshot)>> {
    if record.kind == RecordKind::Secret {
        return Err(Error::Blocked(
            "密钥记录不能回滚，钥匙串条目保持现状。要撤销，用「替换」或「删除」再记一条".to_owned(),
        ));
    }
    // QA-03：推送回本地源仓库（Promote）等外部不可逆操作严禁生成假回滚计划，明确阻断并给出 git revert 指引。
    let is_legacy_promote = record.kind == RecordKind::Drift
        && record
            .command
            .as_deref()
            .is_some_and(|c| c.trim_end().ends_with(" promote"));
    if record.irrevocable_reason.is_some() || is_legacy_promote {
        let reason = record
            .irrevocable_reason
            .as_deref()
            .unwrap_or("已提交到本地源仓库，无法通过快照自动撤销");
        let hint = record
            .revert_hint
            .clone()
            .or_else(|| legacy_promote_revert_hint(record));
        let message = match hint {
            Some(cmd) => format!("{reason}。如需撤销源仓库提交，请在终端运行：{cmd}"),
            None => format!("{reason}。如需撤销源仓库提交，请在源仓库运行 git revert <commit>"),
        };
        return Err(Error::Blocked(message));
    }
    if record.status == RecordStatus::RolledBack {
        return Err(Error::Blocked(
            "这次变更已被回滚，磁盘状态与上一快照一致".to_owned(),
        ));
    }
    let scopes = scopes_of(record);
    if scopes.is_empty() || record.status != RecordStatus::Applied {
        return Err(Error::Blocked("这条记录没有写入文件，不能回滚".to_owned()));
    }
    let mut out = Vec::new();
    for (scope, id) in scopes {
        let snapshot = snapshot::load(home, &scope, id).map_err(|_| {
            Error::Blocked(format!(
                "快照 #{} 已过期，备份已清理。快照默认保留 30 天，每个项目至少保留最近 20 个，可在设置里调整。记录仍在",
                id.0
            ))
        })?;
        out.push((scope, snapshot));
    }
    Ok(out)
}

/// 兼容旧版未落盘 `revert_hint` 的 Promote 记录：尝试从记录里的 `.git` 行提取短提交号。
fn legacy_promote_revert_hint(record: &Record) -> Option<String> {
    let git_file = record.files.iter().find(|f| f.path.ends_with(".git"))?;
    let repo = Path::new(&git_file.path).parent()?;
    let note = git_file.note.as_deref()?;
    let sha = note
        .split(|c: char| !c.is_ascii_hexdigit())
        .find(|part| part.len() >= 7 && part.len() <= 40)?;
    Some(format!("git -C '{}' revert {sha}", repo.display()))
}

/// 后来哪个快照也动过这个路径：给出那条记录的标题和快照编号。参数是范围、路径、这次的快照编号。
pub type LaterWrite<'a> = &'a dyn Fn(&SnapshotScope, &Path, u32) -> Option<(String, u32)>;

/// 填回滚计划：把每个范围的快照里的路径还原成写入前的样子。
pub fn plan(
    home: &FangcunHome,
    secrets: &dyn crate::secrets::SecretStore,
    scope_guard: &super::WriteScope,
    record: &Record,
    snapshots: &[(SnapshotScope, Snapshot)],
    later_titles: LaterWrite<'_>,
    builder: &mut PlanBuilder,
) -> Result<()> {
    builder.reverts(record.id.clone());
    builder.note(PlanNote::info(format!(
        "撤销「{}」。预览先于写入，只动这次变更写过的文件。回滚本身也会留一个快照，可以再撤销",
        record.title
    )));
    // Blocker-2：若原记录包含钥匙串写入，回滚预览必须醒目声明钥匙串条目不会随回滚自动删除。
    if record.files.iter().any(|f| f.path.contains("钥匙串")) {
        builder.note(PlanNote::warning(
            "注意：回滚仅还原磁盘文件，此前存入本机钥匙串的密钥条目不会自动删除",
        ));
    }
    let mut conflicts: Vec<(String, Option<(String, u32)>)> = Vec::new();
    let mut out_of_scope: Vec<String> = Vec::new();
    let mut extra_file_notes: Vec<String> = Vec::new();
    let mut blocked_extra_dirs: Vec<String> = Vec::new();
    // B15：回滚只操作快照明确记录过的路径，绝不递归删除快照后用户新增的文件。
    // 按整条记录算，不按单个范围：旧记录里，软链换成的目录和它里面的文件可能分在两个范围。
    let recorded_paths: BTreeSet<&Path> = snapshots
        .iter()
        .flat_map(|(_, snapshot)| &snapshot.entries)
        .map(|e| e.path.as_path())
        .collect();
    for (scope, snapshot) in snapshots {
        let mut currents: Vec<Saved> = Vec::with_capacity(snapshot.entries.len());
        for entry in &snapshot.entries {
            currents.push(snapshot::current(&entry.path)?);
        }
        let mut retained_dirs: BTreeSet<&Path> = BTreeSet::new();
        let mut reported_extras: BTreeSet<std::path::PathBuf> = BTreeSet::new();
        // 从最深目录向浅目录检查，既完整保留祖先目录，又不重复报子目录已报告的新增文件。
        let mut order: Vec<usize> = (0..snapshot.entries.len()).collect();
        order.sort_by_key(|&i| std::cmp::Reverse(snapshot.entries[i].path.components().count()));
        for idx in order {
            let entry = &snapshot.entries[idx];
            let cur = &currents[idx];
            if *cur == Saved::Dir && entry.state != Saved::Dir {
                let extra = unrecorded_descendants(&entry.path, &recorded_paths);
                if !extra.is_empty() {
                    if entry.state == Saved::Absent {
                        // 新建目录中出现了用户后续新增的文件：保留该目录及其祖先，绝不删用户文件。
                        retained_dirs.insert(entry.path.as_path());
                        for anc in entry.path.ancestors().skip(1) {
                            if recorded_paths.contains(anc) {
                                retained_dirs.insert(anc);
                            }
                        }
                        if let Some(sample) = extra.iter().find(|p| !reported_extras.contains(*p)) {
                            extra_file_notes.push(format!(
                                "{} 内存在快照后新增的文件（如 {}），回滚将保留该目录及新增内容",
                                entry.path.display(),
                                sample.display()
                            ));
                        }
                        reported_extras.extend(extra);
                    } else {
                        // 原为软链/文件、现为含新增用户文件的目录：不能静默删除，阻断回滚。
                        let sample = extra[0].display().to_string();
                        blocked_extra_dirs.push(format!(
                            "{} 内存在快照后新增的文件（如 {}），无法自动覆盖回原状态",
                            entry.path.display(),
                            sample
                        ));
                        builder.block();
                    }
                }
            }
        }

        // QA-04：预读当前状态，只把「目录本身确实发生变化且不会被保留」的目录纳入 `shown_dirs`。
        // 避免父目录（如 `Dir -> Dir` 未变动或被保留）误把真正要改写的子文件（如 `SKILL.md`）标记为静默！
        let mut shown_dirs: BTreeSet<&Path> = BTreeSet::new();
        for (entry, cur) in snapshot.entries.iter().zip(&currents) {
            let dir_changes = *cur != entry.state
                && (*cur == Saved::Dir || entry.state == Saved::Dir)
                && !retained_dirs.contains(entry.path.as_path());
            if dir_changes {
                shown_dirs.insert(entry.path.as_path());
            }
        }

        // 现在是软链或文件、这次要还原成目录的路径：里面的东西按它自身的位置判断范围（C-02）。
        let relinked: Vec<&Path> = snapshot
            .entries
            .iter()
            .zip(&currents)
            .filter(|(entry, cur)| {
                entry.state == Saved::Dir && !matches!(cur, Saved::Dir | Saved::Absent)
            })
            .map(|(entry, _)| entry.path.as_path())
            .collect();

        for (entry, current) in snapshot.entries.iter().zip(currents).rev() {
            let path = &entry.path;
            if builder.touches(path) || retained_dirs.contains(path.as_path()) {
                continue;
            }
            // 仅当某个祖先目录本身会出现在预览中时，子文件才由那一行概括。
            let nested = path.ancestors().skip(1).any(|a| shown_dirs.contains(a));
            let changed_later = entry.after.as_ref().is_some_and(|after| *after != current);
            let mut detail = describe(&entry.state, &current);
            if changed_later {
                let later = later_titles(scope, path, snapshot.id);
                detail = match &later {
                    Some((_, id)) => format!("快照 #{id} 之后也改过这个文件"),
                    None => format!("快照 #{} 之后也改过这个文件", snapshot.id),
                };
                conflicts.push((path.display().to_string(), later));
            }
            // 上级目录这次要从软链还原成目录时，现在读到的是软链那头的东西，照样要写。
            // 只改大小写的改名：现在读到的是上面刚排进删除的另一个名字，删掉后要照样写回来。
            if current == entry.state
                && !changed_later
                && !builder.under_replaced(path)
                && !builder.vacated(path)
            {
                continue;
            }
            // QA-03 防线：在出回滚预览阶段就校验写入范围，绝不允许亮起可点击的回滚计划却在 apply 时炸 out-of-scope。
            let above = relinked
                .iter()
                .find(|dir| path.as_path() != **dir && path.starts_with(dir));
            let in_scope = if let Some(dir) = above {
                scope_guard.check_below(dir, path).is_ok()
            } else if entry.state == Saved::Dir && current == Saved::Absent {
                scope_guard.check_create_dir(path).is_ok()
            } else {
                scope_guard.check(path).is_ok()
            };
            if !in_scope {
                out_of_scope.push(path.display().to_string());
                builder.block();
            }
            builder.set_quiet(nested && !changed_later);
            let result = restore_one(home, secrets, builder, entry, &current, detail);
            builder.set_quiet(false);
            match result {
                // 换过明文的文件，钥匙串里已经没有那个密钥或哈希不符：这一行还原不了，整份计划挡住。
                Err(Error::Blocked(why)) => {
                    builder.block();
                    builder.note(PlanNote::warning(why));
                }
                other => other?,
            }
        }
    }
    if !conflicts.is_empty() {
        builder.block();
        let first_later = conflicts.iter().find_map(|(_, later)| later.clone());
        let text = match first_later {
            Some((title, id)) => format!(
                "{} 个文件被后来的变更改过。先回滚「{title}」（快照 #{id}），再回滚这一条。不做自动合并",
                conflicts.len()
            ),
            None => format!(
                "{} 个文件在这次变更之后被改过（不是方寸改的）。不做自动合并，先把它们改回去或另行处理",
                conflicts.len()
            ),
        };
        builder.note(PlanNote::warning(text));
    }
    if !out_of_scope.is_empty() {
        builder.note(PlanNote::warning(format!(
            "{} 处路径已不在允许修改的范围内（例如已移出管理列表的项目或外部源仓库），无法自动回滚",
            out_of_scope.len()
        )));
    }
    for msg in blocked_extra_dirs {
        builder.note(PlanNote::warning(msg));
    }
    for msg in extra_file_notes {
        builder.note(PlanNote::warning(msg));
    }
    Ok(())
}

/// 这一行怎么写，例如「移除链接」「还原文件」。
fn describe(saved: &Saved, current: &Saved) -> String {
    match (saved, current) {
        (Saved::Absent, Saved::Symlink { .. }) => "移除链接".to_owned(),
        (Saved::Absent, Saved::Dir) => "移除目录".to_owned(),
        (Saved::Absent, _) => "移除".to_owned(),
        (Saved::Symlink { target }, _) => format!("还原链接 → {}", target.display()),
        (Saved::Dir, Saved::Symlink { .. }) => "还原原来的目录".to_owned(),
        (Saved::Dir, _) => "还原目录".to_owned(),
        (Saved::File { .. }, Saved::Absent) => "恢复文件".to_owned(),
        (Saved::File { .. }, _) => "还原成这次变更之前的内容".to_owned(),
    }
}

fn restore_one(
    home: &FangcunHome,
    secrets: &dyn crate::secrets::SecretStore,
    builder: &mut PlanBuilder,
    entry: &snapshot::Entry,
    _current: &Saved,
    detail: String,
) -> Result<()> {
    let path = entry.path.as_path();
    let saved = &entry.state;
    // B15：不再盲删目录树；由于快照记录了全部子文件并按反序处理，这里只操作空目录或明确记录的路径。
    match saved {
        Saved::Absent => builder.remove(path, detail),
        Saved::Dir => builder.dir(path, detail),
        Saved::Symlink { target } => builder.symlink(path, target, detail),
        Saved::File { mode, .. } => {
            let (bytes, used_secrets) = snapshot::content_with_secrets(home, entry, secrets)?;
            // B06：从钥匙串恢复出的全部明文立即登记到计划脱敏表，绝不经 Change.diff 泄露。
            for (name, val) in used_secrets {
                builder.redact(&name, val);
            }
            builder.write_file_mode(path, bytes, *mode, detail)
        }
    }
}

/// 找出目录中不在快照记录集合 `recorded` 里的任何后代文件或子目录（不跟随软链，B15）。
fn unrecorded_descendants(dir: &Path, recorded: &BTreeSet<&Path>) -> Vec<std::path::PathBuf> {
    let mut extra = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(cur) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&cur) else {
            continue;
        };
        let mut children: Vec<std::path::PathBuf> = entries.flatten().map(|e| e.path()).collect();
        children.sort();
        for child in children {
            if !recorded.contains(child.as_path()) {
                extra.push(child);
                continue;
            }
            if matches!(State::read(&child), Ok(State::Dir)) {
                stack.push(child);
            }
        }
    }
    extra
}
