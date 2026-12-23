//! C-03：本地来源的新版本能发现、锁定、同步。C-13：本机软链下本地来源的差异和还原。

mod w1b_common;

use std::fs;

use fangcun_core::library::Library;
use fangcun_core::library::diff::DiffKind;
use fangcun_core::library::source::Sources;
use fangcun_core::manifest::{Lock, ManifestEdit, load_project};
use fangcun_core::materializer::drift::DriftChoice;
use fangcun_core::model::{AssetKind, ProjectId};
use fangcun_core::resolver::resolve_lock;
use w1b_common::*;

const V2: &str = "---\nname: harness\n---\nline one\nline 2 changed\n";

fn installed(f: &Fixture) -> String {
    read(&f.proj.join(".claude/skills/harness/SKILL.md"))
}

/// 明确要求重新写锁时解出来的锁（`fangcun lock` 的接线见 `plan_lock`）。
fn refreshed_lock(f: &Fixture) -> Lock {
    let project = load_project(&f.proj, &f.home).unwrap().unwrap();
    let library = Library::open(&f.home).unwrap();
    let sources = Sources::open(&f.home).refreshing_local();
    resolve_lock(&project, Some(&lock(&f.proj)), &sources, &library).unwrap()
}

fn update(f: &Fixture, k: &fangcun_core::Kernel) {
    let project = ProjectId(f.proj.to_string_lossy().into_owned());
    k.apply(&k.plan_update(Some("harness"), &[project]).unwrap())
        .unwrap();
}

fn committed_update_reaches_the_project(mode: &str) {
    let f = fixture(&format!("committed-{mode}"));
    let k = kernel(&f);
    lock_and_sync(&k, &f.proj, &manifest(mode, HARNESS));
    let first = git(&f.mine, &["rev-parse", "HEAD"]);
    assert_eq!(
        lock(&f.proj).skills["harness"].commit.as_deref(),
        Some(first.as_str())
    );
    assert!(k.check_upstream().unwrap().items.is_empty());

    write(&f.mine.join("harness/SKILL.md"), V2);
    let second = commit_all(&f.mine, "two");
    let report = k.check_upstream().unwrap();
    assert_eq!(report.items.len(), 1, "{report:?}");
    assert_eq!(report.items[0].to, &second[..7]);
    assert_eq!(k.status(&f.proj).unwrap().updatable.len(), 1);

    update(&f, &k);
    assert_eq!(
        lock(&f.proj).skills["harness"].commit.as_deref(),
        Some(second.as_str())
    );
    assert_eq!(installed(&f), V2);
    assert!(k.drift_report(&f.proj, None).unwrap().is_empty());
}

#[test]
fn committed_update_reaches_a_linked_project() {
    committed_update_reaches_the_project("link");
}

#[test]
fn committed_update_reaches_a_vendored_project() {
    committed_update_reaches_the_project("vendor");
}

#[test]
fn uncommitted_content_is_locked_by_hash_and_upgradable() {
    let f = fixture("dirty");
    let k = kernel(&f);
    lock_and_sync(&k, &f.proj, &manifest("vendor", HARNESS));
    let before = lock(&f.proj).skills["harness"].hash.clone();

    write(&f.mine.join("harness/SKILL.md"), V2);
    let report = k.check_upstream().unwrap();
    assert_eq!(report.items.len(), 1, "{report:?}");
    let plan = k
        .plan_update(
            Some("harness"),
            &[ProjectId(f.proj.to_string_lossy().into_owned())],
        )
        .unwrap();
    assert!(
        plan.notes.iter().any(|n| n.text.contains("还没提交")),
        "{:?}",
        plan.notes
    );
    k.apply(&plan).unwrap();
    let locked = lock(&f.proj).skills["harness"].clone();
    assert_eq!(locked.commit, None);
    assert_ne!(locked.hash, before);
    assert_eq!(installed(&f), V2);
    assert!(k.status(&f.proj).unwrap().updatable.is_empty());

    // 之后在来源里提交了同样的内容：重新写锁时把提交记上。
    let second = commit_all(&f.mine, "two");
    assert_eq!(
        refreshed_lock(&f).skills["harness"].commit.as_deref(),
        Some(second.as_str())
    );
}

#[test]
fn dev_mode_keeps_the_team_lock_and_is_not_reported_as_updatable() {
    let f = fixture("dev");
    let k = kernel(&f);
    lock_and_sync(&k, &f.proj, &manifest("vendor", HARNESS));
    write(
        &f.proj.join("fangcun.local.toml"),
        "[dev]\nskills = [\"harness\"]\n",
    );
    let before = read(&f.proj.join("fangcun.lock"));
    write(&f.mine.join("harness/SKILL.md"), V2);
    assert!(k.check_upstream().unwrap().items.is_empty());
    assert_eq!(refreshed_lock(&f), lock(&f.proj));
    assert_eq!(read(&f.proj.join("fangcun.lock")), before);
}

#[test]
fn a_machine_without_the_source_keeps_the_locked_version() {
    let f = fixture("no-source");
    let k = kernel(&f);
    lock_and_sync(&k, &f.proj, &manifest("vendor", HARNESS));
    fs::rename(&f.mine, f.base.join("moved")).unwrap();
    assert_eq!(refreshed_lock(&f), lock(&f.proj));
}

/// 锁里没有提交（旧锁、或锁的时候没提交），来源之后又有了新提交，Agent 在项目里加了一行。
#[test]
fn link_drift_shows_only_the_real_change_and_restores_from_history() {
    let f = fixture("history");
    let k = kernel(&f);
    lock_and_sync(&k, &f.proj, &manifest("link", HARNESS));
    let text = read(&f.proj.join("fangcun.lock"));
    let without: String = text
        .lines()
        .filter(|l| !l.starts_with("commit "))
        .map(|l| format!("{l}\n"))
        .collect();
    write(&f.proj.join("fangcun.lock"), &without);
    assert_eq!(lock(&f.proj).skills["harness"].commit, None);
    write(&f.mine.join("harness/SKILL.md"), V2);
    commit_all(&f.mine, "two");

    let skill = f.proj.join(".claude/skills/harness/SKILL.md");
    write(&skill, &format!("{SKILL}hand edit\n"));
    let report = k.drift_report(&f.proj, Some("harness")).unwrap();
    let info = &report[0].1;
    assert!(info.original, "{}", info.summary);
    assert_eq!(info.files.len(), 1, "{:?}", info.files);
    assert_eq!((info.files[0].added, info.files[0].removed), (1, 0));
    assert!(
        info.files[0]
            .lines
            .iter()
            .any(|l| l.kind == DiffKind::Add && l.text == "hand edit")
    );

    let plan = k
        .plan_drift(&f.proj, "harness", DriftChoice::Discard)
        .unwrap();
    apply_exactly(&f, &k, &plan);
    assert_eq!(installed(&f), SKILL);
}

#[test]
fn an_unchanged_source_folder_without_git_can_still_restore() {
    let f = fixture("no-git");
    fs::remove_dir_all(f.mine.join(".git")).unwrap();
    let k = kernel(&f);
    lock_and_sync(&k, &f.proj, &manifest("link", HARNESS));
    write(
        &f.proj.join(".claude/skills/harness/SKILL.md"),
        &format!("{SKILL}hand edit\n"),
    );
    let report = k.drift_report(&f.proj, Some("harness")).unwrap();
    assert!(report[0].1.original, "{}", report[0].1.summary);
    let plan = k
        .plan_drift(&f.proj, "harness", DriftChoice::Discard)
        .unwrap();
    k.apply(&plan).unwrap();
    assert_eq!(installed(&f), SKILL);
}

#[test]
fn when_the_original_is_gone_the_reason_is_given() {
    let f = fixture("gone");
    fs::remove_dir_all(f.mine.join(".git")).unwrap();
    let k = kernel(&f);
    lock_and_sync(&k, &f.proj, &manifest("link", HARNESS));
    write(&f.mine.join("harness/SKILL.md"), V2);
    write(
        &f.proj.join(".claude/skills/harness/SKILL.md"),
        &format!("{SKILL}hand edit\n"),
    );
    let report = k.drift_report(&f.proj, Some("harness")).unwrap();
    assert!(!report[0].1.original);
    assert!(
        report[0].1.summary.contains("不是 git 仓库"),
        "{}",
        report[0].1.summary
    );
    let error = k
        .plan_drift(&f.proj, "harness", DriftChoice::Discard)
        .unwrap_err()
        .to_string();
    assert!(
        error.contains("不是 git 仓库") && error.contains("没有改动任何文件"),
        "{error}"
    );
}

/// 两个本地 skill；来源里 `harness` 有了新提交。移除 `other` 会重算锁，`harness` 不该跟着换内容。
#[test]
fn relocking_for_something_else_keeps_local_content() {
    let f = fixture("relock-other");
    write(
        &f.mine.join("other/SKILL.md"),
        "---\nname: other\n---\nother\n",
    );
    commit_all(&f.mine, "other");
    let k = kernel(&f);
    let both = format!("{HARNESS}\nother = {{ source = \"local:mine\" }}");
    lock_and_sync(&k, &f.proj, &manifest("vendor", &both));
    let locked = lock(&f.proj).skills["harness"].clone();

    write(&f.mine.join("harness/SKILL.md"), V2);
    let second = commit_all(&f.mine, "two");
    let remove = ManifestEdit::Remove {
        kind: AssetKind::Skill,
        name: "other".to_owned(),
    };
    k.apply(&k.plan_sync_with(&f.proj, &[remove]).unwrap())
        .unwrap();
    assert!(!lock(&f.proj).skills.contains_key("other"));
    assert_eq!(lock(&f.proj).skills["harness"], locked);
    assert_eq!(installed(&f), SKILL);

    // 只有明确要求重新写锁时才带进来。
    let project = load_project(&f.proj, &f.home).unwrap().unwrap();
    let library = Library::open(&f.home).unwrap();
    let previous = lock(&f.proj);
    let by_default = resolve_lock(&project, Some(&previous), &Sources::open(&f.home), &library);
    assert_eq!(by_default.unwrap(), previous);
    assert_eq!(
        refreshed_lock(&f).skills["harness"].commit.as_deref(),
        Some(second.as_str())
    );
}
