//! C-03：本地来源的新版本能发现、锁定、同步。C-13：本机软链下本地来源的差异和还原。

mod w1b_common;

use std::fs;

use fangcun_core::library::diff::DiffKind;
use fangcun_core::materializer::drift::DriftChoice;
use fangcun_core::model::ProjectId;
use w1b_common::*;

const V2: &str = "---\nname: harness\n---\nline one\nline 2 changed\n";

fn installed(f: &Fixture) -> String {
    read(&f.proj.join(".claude/skills/harness/SKILL.md"))
}

fn relock_and_sync(f: &Fixture, k: &fangcun_core::Kernel) {
    k.apply(&k.plan_lock(&f.proj).unwrap()).unwrap();
    k.apply(&k.plan_sync(&f.proj).unwrap()).unwrap();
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

    relock_and_sync(&f, &k);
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

    // 之后在来源里提交了同样的内容：再写一次锁把提交记上。
    let second = commit_all(&f.mine, "two");
    relock_and_sync(&f, &k);
    assert_eq!(
        lock(&f.proj).skills["harness"].commit.as_deref(),
        Some(second.as_str())
    );
}

#[test]
fn lock_also_takes_uncommitted_content() {
    let f = fixture("lock-dirty");
    let k = kernel(&f);
    lock_and_sync(&k, &f.proj, &manifest("link", HARNESS));
    write(&f.mine.join("harness/SKILL.md"), V2);
    relock_and_sync(&f, &k);
    assert_eq!(lock(&f.proj).skills["harness"].commit, None);
    assert_eq!(installed(&f), V2);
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
    assert!(k.plan_lock(&f.proj).unwrap().changes.is_empty());
    assert_eq!(read(&f.proj.join("fangcun.lock")), before);
}

#[test]
fn a_machine_without_the_source_keeps_the_locked_version() {
    let f = fixture("no-source");
    let k = kernel(&f);
    lock_and_sync(&k, &f.proj, &manifest("vendor", HARNESS));
    fs::rename(&f.mine, f.base.join("moved")).unwrap();
    assert!(k.plan_lock(&f.proj).unwrap().changes.is_empty());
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
