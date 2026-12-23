//! C-06：漂移三种处理的计划列出的正好是会动的文件（两种同步方式）。

mod w1b_common;

use std::fs;

use fangcun_core::materializer::ChangePlan;
use fangcun_core::materializer::drift::DriftChoice;
use fangcun_core::model::NoteTone;
use fangcun_core::{Error, Kernel};
use w1b_common::*;

/// Agent 改正文、加文件和脚本、删掉参考文档、留下一个缓存目录。
fn drifted(name: &str, mode: &str) -> (Fixture, Kernel) {
    let f = fixture(name);
    let k = kernel(&f);
    lock_and_sync(&k, &f.proj, &manifest(mode, HARNESS));
    let skill = f.proj.join(".agents/skills/harness");
    write(&skill.join("SKILL.md"), &format!("{SKILL}agent line\n"));
    write(&skill.join("notes.md"), "n\n");
    write(&skill.join("extra/deep/new.sh"), "echo new\n");
    write(&skill.join("scripts/__pycache__/x.pyc"), "cache\n");
    fs::remove_file(skill.join("docs/ref.md")).unwrap();
    fs::remove_dir(skill.join("docs")).unwrap();
    (f, k)
}

fn exact(name: &str, mode: &str, choice: DriftChoice) {
    let (f, k) = drifted(name, mode);
    let plan = k.plan_drift(&f.proj, "harness", choice).unwrap();
    assert!(!plan.blocked, "{:?}", plan.notes);
    apply_exactly(&f, &k, &plan);
    assert!(k.drift_report(&f.proj, None).unwrap().is_empty());
}

#[test]
fn discard_lists_every_file_vendor() {
    exact("discard-vendor", "vendor", DriftChoice::Discard);
}

#[test]
fn discard_lists_every_file_link() {
    exact("discard-link", "link", DriftChoice::Discard);
}

#[test]
fn fork_lists_every_file_vendor() {
    exact("fork-vendor", "vendor", DriftChoice::Fork);
}

#[test]
fn fork_lists_every_file_link() {
    exact("fork-link", "link", DriftChoice::Fork);
}

#[test]
fn promote_lists_every_file_vendor() {
    exact("promote-vendor", "vendor", DriftChoice::Promote);
}

#[test]
fn promote_lists_every_file_link() {
    exact("promote-link", "link", DriftChoice::Promote);
}

fn committed(f: &Fixture) -> Vec<String> {
    git(&f.mine, &["show", "--name-status", "--format=", "HEAD"])
        .lines()
        .map(str::to_owned)
        .collect()
}

#[test]
fn promote_commits_only_the_listed_files_and_leaves_unrelated_work_alone() {
    let f = fixture("promote-unrelated");
    // 不参与内容哈希的文件，来源里跟踪着。
    write(&f.mine.join("harness/metadata.json"), "{}\n");
    commit_all(&f.mine, "metadata");
    let k = kernel(&f);
    lock_and_sync(&k, &f.proj, &manifest("vendor", HARNESS));
    write(
        &f.proj.join(".agents/skills/harness/SKILL.md"),
        &format!("{SKILL}agent line\n"),
    );
    // 源仓库里无关的改动：一处暂存、一处没暂存、一个新文件。
    write(&f.mine.join("README.md"), "staged\n");
    git(&f.mine, &["add", "README.md"]);
    write(&f.mine.join("other.md"), "untracked\n");

    let plan = k
        .plan_drift(&f.proj, "harness", DriftChoice::Promote)
        .unwrap();
    assert!(
        plan.notes
            .iter()
            .any(|n| n.text.starts_with("会在源仓库提交")),
        "{:?}",
        plan.notes
    );
    apply_exactly(&f, &k, &plan);
    assert_eq!(committed(&f), ["M\tharness/SKILL.md"]);
    assert_eq!(
        git(&f.mine, &["status", "--porcelain"]),
        "M  README.md\n?? other.md"
    );
}

#[test]
fn promote_lists_files_that_only_change_in_the_commit() {
    let f = fixture("promote-commit-only");
    let k = kernel(&f);
    lock_and_sync(&k, &f.proj, &manifest("vendor", HARNESS));
    let edited = format!("{SKILL}agent line\n");
    write(&f.proj.join(".agents/skills/harness/SKILL.md"), &edited);
    // 来源里手工抄过去了，还没提交。
    write(&f.mine.join("harness/SKILL.md"), &edited);

    let plan = k
        .plan_drift(&f.proj, "harness", DriftChoice::Promote)
        .unwrap();
    assert!(
        plan.changes
            .iter()
            .any(|c| c.path.ends_with("harness/SKILL.md") && c.path.starts_with(&f.mine)),
        "{:?}",
        plan.changes
    );
    k.apply(&plan).unwrap();
    assert_eq!(committed(&f), ["M\tharness/SKILL.md"]);
}

#[test]
fn a_moved_branch_fails_the_promote_and_says_what_state_things_are_in() {
    let f = fixture("promote-moved");
    let k = kernel(&f);
    lock_and_sync(&k, &f.proj, &manifest("vendor", HARNESS));
    write(
        &f.proj.join(".agents/skills/harness/SKILL.md"),
        &format!("{SKILL}agent line\n"),
    );
    let plan = k
        .plan_drift(&f.proj, "harness", DriftChoice::Promote)
        .unwrap();
    write(&f.mine.join("README.md"), "moved\n");
    let head = commit_all(&f.mine, "someone else");
    let lock_before = read(&f.proj.join("fangcun.lock"));

    let error = k.apply(&plan).unwrap_err().to_string();
    assert!(
        error.contains("main") && error.contains("分支停在原处") && error.contains("快照还原"),
        "{error}"
    );
    assert_eq!(git(&f.mine, &["rev-parse", "HEAD"]), head);
    assert_eq!(read(&f.mine.join("harness/SKILL.md")), SKILL);
    assert_eq!(read(&f.proj.join("fangcun.lock")), lock_before);
}

#[test]
fn a_missing_source_directory_says_nothing_was_changed() {
    let f = fixture("promote-gone");
    let k = kernel(&f);
    lock_and_sync(&k, &f.proj, &manifest("vendor", HARNESS));
    write(
        &f.proj.join(".agents/skills/harness/SKILL.md"),
        &format!("{SKILL}agent line\n"),
    );
    fs::rename(&f.mine, f.base.join("moved")).unwrap();
    let error = k
        .plan_drift(&f.proj, "harness", DriftChoice::Promote)
        .unwrap_err()
        .to_string();
    assert!(
        error.contains("没有找到：目录") && error.contains("源仓库和项目都没有改动"),
        "{error}"
    );
}

fn edit_in_project(f: &Fixture) {
    write(
        &f.proj.join(".agents/skills/harness/SKILL.md"),
        &format!("{SKILL}agent line\n"),
    );
}

#[test]
fn promote_is_blocked_when_the_source_has_uncommitted_changes_to_the_item() {
    for (name, file) in [
        ("dirty-modified", "SKILL.md"),
        ("dirty-untracked", "mine.md"),
    ] {
        let f = fixture(name);
        let k = kernel(&f);
        lock_and_sync(&k, &f.proj, &manifest("vendor", HARNESS));
        edit_in_project(&f);
        write(&f.mine.join("harness").join(file), "work in progress\n");
        let existing = objects(&f);
        let before = tree(&f, &existing);
        let head = git(&f.mine, &["rev-parse", "HEAD"]);

        let error = k
            .plan_drift(&f.proj, "harness", DriftChoice::Promote)
            .unwrap_err();
        assert!(matches!(error, Error::Blocked(_)), "{error:?}");
        let text = error.to_string();
        assert!(
            text.contains(&f.mine.display().to_string())
                && text.contains("还没提交")
                && text.contains("源仓库和项目都没有改动"),
            "{text}"
        );
        assert_eq!(tree(&f, &existing), before);
        assert_eq!(objects(&f), existing);
        assert_eq!(git(&f.mine, &["rev-parse", "HEAD"]), head);
    }
}

#[test]
fn promote_checks_the_source_again_when_applying() {
    let f = fixture("dirty-after-preview");
    let k = kernel(&f);
    lock_and_sync(&k, &f.proj, &manifest("vendor", HARNESS));
    edit_in_project(&f);
    let plan = k
        .plan_drift(&f.proj, "harness", DriftChoice::Promote)
        .unwrap();
    // 预览之后来源里多了一个没跟踪的文件：计划里没有它，过期检查看不到。
    write(&f.mine.join("harness/mine.md"), "work in progress\n");
    let existing = objects(&f);
    let before = tree(&f, &existing);
    let head = git(&f.mine, &["rev-parse", "HEAD"]);

    let error = k.apply(&plan).unwrap_err();
    assert!(matches!(error, Error::Blocked(_)), "{error:?}");
    assert!(error.to_string().contains("还没提交"), "{error}");
    assert_eq!(tree(&f, &existing), before);
    assert_eq!(git(&f.mine, &["rev-parse", "HEAD"]), head);
}

#[test]
fn promote_warns_when_the_source_has_a_newer_commit() {
    let f = fixture("promote-newer");
    let k = kernel(&f);
    lock_and_sync(&k, &f.proj, &manifest("vendor", HARNESS));
    edit_in_project(&f);
    let warned = |plan: &ChangePlan| {
        plan.notes
            .iter()
            .any(|n| n.tone == NoteTone::Warning && n.text.contains("和锁定版不同"))
    };
    let plan = k
        .plan_drift(&f.proj, "harness", DriftChoice::Promote)
        .unwrap();
    assert!(!warned(&plan), "{:?}", plan.notes);

    write(&f.mine.join("harness/docs/ref.md"), "newer\n");
    let newer = commit_all(&f.mine, "someone else");
    let plan = k
        .plan_drift(&f.proj, "harness", DriftChoice::Promote)
        .unwrap();
    assert!(!plan.blocked && warned(&plan), "{:?}", plan.notes);
    apply_exactly(&f, &k, &plan);
    assert_eq!(git(&f.mine, &["rev-parse", "HEAD~1"]), newer);
}
