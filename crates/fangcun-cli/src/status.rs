//! `fangcun status`：清单和锁读不读得懂、有没有本地改动、待同步变更、可更新的项（C-10、K-14）。

use std::io::Write;
use std::path::Path;

use fangcun_core::kernel::ProjectStatus;
use fangcun_core::library::Library;
use fangcun_core::manifest::{Lock, Project};
use fangcun_core::materializer::Change;
use fangcun_core::model::{NoteTone, PlanNote, Timestamp};
use fangcun_core::paths::{LOCK_FILE, MANIFEST_FILE};
use fangcun_core::{Access, Error, Kernel, Result};
use serde::Serialize;

use crate::apply::{change_mark, note_hint, note_mark};
use crate::commands::{print_context_summary, write_json};

#[derive(Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
struct Report {
    #[serde(flatten)]
    status: ProjectStatus,
    /// `fangcun sync` 会写的项目与工具文件。
    pending_sync: Vec<Change>,
    /// 同步时要注意的事，例如本机没有某个来源。
    sync_notes: Vec<PlanNote>,
    lock_mismatches: Vec<String>,
    /// 没有检查待同步变更时的原因。
    sync_unchecked: Option<String>,
    last_upstream_check: Option<Timestamp>,
    upstream_errors: Vec<String>,
}

/// 清单或锁读不出来：报错里写完整路径。
fn located(root: &Path, error: Error) -> Error {
    match error {
        Error::Parse { origin, message } => Error::Parse {
            origin: root.join(origin).display().to_string(),
            message,
        },
        other => other,
    }
}

/// 方寸自己记账的文件不算项目的待同步变更。计划里的路径缩写过：项目内的是相对路径，
/// 方寸目录里的一律写成 `~/.fangcun/…`，`FANGCUN_HOME` 指到别处时也一样。
fn own_file(kernel: &Kernel, project_root: &Path, path: &Path) -> bool {
    let home = kernel.home().root();
    path.starts_with("~/.fangcun")
        || project_root.join(path).starts_with(home) && !project_root.starts_with(home)
}

fn gather(kernel: &Kernel, root: &Path) -> Result<(Report, Option<Error>)> {
    let mut report = Report::default();
    let mut failed = None;
    if root.join(MANIFEST_FILE).is_file() {
        let project = fangcun_core::manifest::load_project(root, kernel.home())
            .map_err(|e| located(root, e))?
            .ok_or_else(|| Error::NotFound(MANIFEST_FILE.to_owned()))?;
        match Lock::load(root).map_err(|e| located(root, e))? {
            None => {
                report.sync_unchecked = Some(format!(
                    "还没有 {LOCK_FILE}。先运行 fangcun lock，再 fangcun sync"
                ));
            }
            Some(lock) => {
                report.lock_mismatches = fangcun_core::resolver::lock_mismatches(&project, &lock);
                if report.lock_mismatches.is_empty() {
                    check_sync(kernel, root, &project, &lock, &mut report).unwrap_or_else(|e| {
                        report.sync_unchecked = Some(e.to_string());
                        failed = Some(e);
                    });
                }
            }
        }
    }
    // 放在出同步预览之后：刚克隆下来的项目要先自动登记，本地改动才查得出。
    report.status = kernel.status(root)?;
    report.last_upstream_check = kernel.last_upstream_check()?;
    report.upstream_errors = kernel.upstream_errors()?;
    Ok((report, failed))
}

fn uses_secrets(project: &Project) -> bool {
    project.local_declarations().mcp.values().any(|item| {
        item.decl
            .env
            .values()
            .any(|value| fangcun_core::secrets::reference(value).is_some())
    })
}

/// 个人覆盖里加的 GitHub skill：不进锁，每次出同步计划都要联网解析。
fn personal_github_skills(project: &Project) -> Vec<String> {
    let team = project.team_declarations();
    let local = project.local_declarations();
    local
        .skills
        .into_iter()
        .filter(|(name, item)| {
            !team.skills.contains_key(name)
                && !local.dev.contains(name)
                && item.decl.source.starts_with("github:")
        })
        .map(|(name, _)| name)
        .collect()
}

/// 出一份不应用的同步计划看会写什么。不联网：GitHub 来源还没取到本机、或个人覆盖里有
/// GitHub 来源时不查。
/// 也不读钥匙串：`status` 是常跑的只读查询，读密钥可能弹出系统授权框。
fn check_sync(
    kernel: &Kernel,
    root: &Path,
    project: &Project,
    lock: &Lock,
    report: &mut Report,
) -> Result<()> {
    let library = Library::open(kernel.home())?;
    let mut unfetched = Vec::new();
    for (name, locked) in &lock.skills {
        if locked.source.starts_with("github:") && library.locate(&locked.hash)?.is_none() {
            unfetched.push(name.as_str());
        }
    }
    let personal = personal_github_skills(project);
    if !unfetched.is_empty() {
        report.sync_unchecked = Some(format!(
            "本机还没取到 {} 的来源内容，没有检查待同步变更。运行 fangcun sync 取回并同步",
            unfetched.join("、")
        ));
    } else if uses_secrets(project) {
        report.sync_unchecked = Some(
            "项目用了钥匙串里的密钥，这里不读密钥。运行 fangcun sync 先看预览，再决定要不要应用"
                .to_owned(),
        );
    } else if !personal.is_empty() {
        // 不出计划也要登记刚克隆下来的项目，本地改动才查得出。登记不了的照常往下报。
        let _ = kernel.register_cloned_project(root);
        report.sync_unchecked = Some(format!(
            "fangcun.local.toml 里的 {} 来自 GitHub，同步时要联网解析，这里不联网。运行 fangcun sync 先看预览，再决定要不要应用",
            personal.join("、")
        ));
    } else if kernel.access() == Access::ReadOnly {
        report.sync_unchecked = Some("当前是只读模式".to_owned());
    } else {
        let plan = kernel.plan_sync(root)?;
        report.pending_sync = plan
            .changes
            .into_iter()
            .filter(|c| !own_file(kernel, root, &c.path))
            .collect();
        report.sync_notes = plan
            .notes
            .into_iter()
            .filter(|n| n.tone != NoteTone::Info)
            .collect();
    }
    Ok(())
}

pub fn status(kernel: &Kernel, root: &Path, json: bool, out: &mut dyn Write) -> Result<()> {
    let (report, failed) = gather(kernel, root)?;
    if json {
        return match failed {
            Some(error) => Err(error),
            None => write_json(out, &report),
        };
    }
    println!(
        "{}  {}",
        fangcun_core::scanner::project_name(root),
        root.display()
    );
    if report.status.has_manifest {
        print_report(&report);
    } else {
        println!("未接入：没有 fangcun.toml。接入：fangcun init --from-existing");
    }
    println!();
    for tool in kernel.tools() {
        let Ok(context) = kernel.effective_context(root, &tool.id) else {
            continue;
        };
        print_context_summary(&tool.name, &context);
    }
    failed.map_or(Ok(()), Err)
}

fn print_report(report: &Report) {
    for asset in &report.status.drifted {
        println!("● 本地已改  {asset}：项目内文件已被本地修改。看差异：fangcun drift {asset}");
    }
    for line in &report.status.updatable {
        println!("● 可更新  {line}。看差异：fangcun update --dry-run");
    }
    if !report.lock_mismatches.is_empty() {
        println!("● 清单和锁不一致。先运行 fangcun lock，再 fangcun sync");
        for mismatch in &report.lock_mismatches {
            println!("    {mismatch}");
        }
    }
    if !report.pending_sync.is_empty() {
        println!(
            "● 待同步  {} 处变更。应用：fangcun sync",
            report.pending_sync.len()
        );
        for change in &report.pending_sync {
            println!(
                "    {} {}  {}",
                change_mark(change.op),
                change.path.display(),
                change.detail
            );
        }
    }
    for note in &report.sync_notes {
        println!("{} {}", note_mark(note.tone), note.text);
    }
    if let Some(hint) = note_hint(&report.sync_notes) {
        println!("· {hint}");
    }
    if let Some(why) = &report.sync_unchecked {
        println!("● 没有检查待同步变更：{why}");
    }

    let mut clean = Vec::new();
    if report.status.drifted.is_empty() {
        clean.push("没有本地改动");
    }
    if report.pending_sync.is_empty()
        && report.lock_mismatches.is_empty()
        && report.sync_unchecked.is_none()
        && report.sync_notes.iter().all(|n| n.tone != NoteTone::Danger)
    {
        clean.push("没有待同步的变更");
    }
    if !clean.is_empty() {
        println!("{}。", clean.join("，"));
    }

    match &report.last_upstream_check {
        None => println!("还没有检查过更新。检查：fangcun update --dry-run"),
        Some(at) if report.status.updatable.is_empty() && report.upstream_errors.is_empty() => {
            println!("上次检查更新 {}：没有可更新的项。", at.0);
        }
        Some(at) => println!("上次检查更新 {}。", at.0),
    }
    for error in &report.upstream_errors {
        println!("! 上次没查到：{error}");
    }
}
