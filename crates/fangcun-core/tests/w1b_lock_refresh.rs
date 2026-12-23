//! C-03 接线部分：经 `Kernel::plan_lock` 把本地来源的新内容带进锁；别的重算锁不带。

mod w1b_common;

use fangcun_core::Kernel;
use fangcun_core::manifest::ManifestEdit;
use fangcun_core::model::{AssetKind, VersionPolicy};
use w1b_common::*;

const V2: &str = "---\nname: harness\n---\nline one\nline 2 changed\n";

fn installed(f: &Fixture) -> String {
    read(&f.proj.join(".claude/skills/harness/SKILL.md"))
}

fn relock_and_sync(f: &Fixture, k: &Kernel) {
    k.apply(&k.plan_lock(&f.proj).unwrap()).unwrap();
    k.apply(&k.plan_sync(&f.proj).unwrap()).unwrap();
}

fn lock_takes_a_new_commit(mode: &str) {
    let f = fixture(&format!("lock-commit-{mode}"));
    let k = kernel(&f);
    lock_and_sync(&k, &f.proj, &manifest(mode, HARNESS));
    write(&f.mine.join("harness/SKILL.md"), V2);
    let second = commit_all(&f.mine, "two");
    relock_and_sync(&f, &k);
    assert_eq!(
        lock(&f.proj).skills["harness"].commit.as_deref(),
        Some(second.as_str())
    );
    assert_eq!(installed(&f), V2);
    assert!(k.drift_report(&f.proj, None).unwrap().is_empty());
}

#[test]
fn lock_takes_a_new_commit_into_a_linked_project() {
    lock_takes_a_new_commit("link");
}

#[test]
fn lock_takes_a_new_commit_into_a_vendored_project() {
    lock_takes_a_new_commit("vendor");
}

#[test]
fn lock_takes_uncommitted_content_and_records_the_commit_later() {
    let f = fixture("lock-dirty");
    let k = kernel(&f);
    lock_and_sync(&k, &f.proj, &manifest("link", HARNESS));
    write(&f.mine.join("harness/SKILL.md"), V2);
    relock_and_sync(&f, &k);
    assert_eq!(lock(&f.proj).skills["harness"].commit, None);
    assert_eq!(installed(&f), V2);

    let second = commit_all(&f.mine, "two");
    relock_and_sync(&f, &k);
    assert_eq!(
        lock(&f.proj).skills["harness"].commit.as_deref(),
        Some(second.as_str())
    );
}

/// 两个本地 skill：移除或改 `other` 的策略不动 `harness` 的锁，`fangcun lock` 才更新它。
fn only_lock_updates_the_other_skill(name: &str, edit: fn(&str) -> ManifestEdit) {
    let f = fixture(name);
    write(
        &f.mine.join("other/SKILL.md"),
        "---\nname: other\n---\nother\n",
    );
    let first = commit_all(&f.mine, "other");
    let k = kernel(&f);
    let both = format!("{HARNESS}\nother = {{ source = \"local:mine\" }}");
    lock_and_sync(&k, &f.proj, &manifest("vendor", &both));
    let locked = lock(&f.proj).skills["harness"].clone();

    write(&f.mine.join("harness/SKILL.md"), V2);
    let second = commit_all(&f.mine, "two");
    k.apply(&k.plan_sync_with(&f.proj, &[edit(&first)]).unwrap())
        .unwrap();
    assert_eq!(lock(&f.proj).skills["harness"], locked);
    assert_eq!(installed(&f), SKILL);

    relock_and_sync(&f, &k);
    assert_eq!(
        lock(&f.proj).skills["harness"].commit.as_deref(),
        Some(second.as_str())
    );
    assert_eq!(installed(&f), V2);
}

#[test]
fn removing_another_skill_does_not_update_this_one() {
    only_lock_updates_the_other_skill("lock-remove", |_| ManifestEdit::Remove {
        kind: AssetKind::Skill,
        name: "other".to_owned(),
    });
}

#[test]
fn pinning_another_skill_does_not_update_this_one() {
    only_lock_updates_the_other_skill("lock-pin", |first| ManifestEdit::SetVersion {
        kind: AssetKind::Skill,
        name: "other".to_owned(),
        policy: VersionPolicy::Pin(first[..7].to_owned()),
    });
}
