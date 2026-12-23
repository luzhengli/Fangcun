//! K-13、C-03 接线部分：同步计划里的升级、检查器里其他项目的阻断原因、写锁时的提示。

mod w1b_common;

use std::fs;

use fangcun_core::Error;
use fangcun_core::kernel::UpdateBlock;
use fangcun_core::manifest::ManifestEdit;
use fangcun_core::model::{ProjectId, ToolId};
use w1b_common::*;

fn upgrade(projects: Vec<ProjectId>) -> ManifestEdit {
    ManifestEdit::Upgrade {
        asset: "harness".to_owned(),
        projects,
    }
}

#[test]
fn a_sync_plan_with_only_skipped_upgrades_is_an_error_and_others_say_why() {
    let f = fixture("wiring");
    let other = f.user_home.join("other");
    fs::create_dir_all(other.join(".git")).unwrap();
    write(&other.join("AGENTS.md"), "# 规则\n");
    register(&f, &[f.proj.clone(), other.clone()]);
    let k = kernel(&f);
    lock_and_sync(&k, &f.proj, &manifest("vendor", HARNESS));
    lock_and_sync(&k, &other, &manifest("vendor", HARNESS));
    write(&f.mine.join("harness/SKILL.md"), &format!("{SKILL}v2\n"));
    commit_all(&f.mine, "two");
    k.check_upstream().unwrap();
    write(&other.join(".agents/skills/harness/SKILL.md"), "mine\n");

    k.rescan().unwrap();
    let context = k
        .effective_context(&f.proj, &ToolId::from(ToolId::CLAUDE_CODE))
        .unwrap();
    let item = context.items.iter().find(|i| i.name == "harness").unwrap();
    let others = &item.update.as_ref().unwrap().others;
    assert_eq!(others[0].blocked, Some(UpdateBlock::LocalChanges));
    assert!(!others[0].note.is_empty());

    write(
        &f.proj.join(".agents/skills/harness/SKILL.md"),
        "mine too\n",
    );
    let others = vec![ProjectId(other.to_string_lossy().into_owned())];
    match k.plan_sync_with(&f.proj, &[upgrade(others)]) {
        Err(Error::Blocked(text)) => {
            assert!(text.contains("proj") && text.contains("other"), "{text}");
        }
        result => panic!("应当返回错误，得到 {result:?}"),
    }
}

#[test]
fn locking_uncommitted_content_says_so() {
    let f = fixture("wiring-note");
    let k = kernel(&f);
    lock_and_sync(&k, &f.proj, &manifest("vendor", HARNESS));
    write(&f.mine.join("harness/SKILL.md"), &format!("{SKILL}v2\n"));
    let plan = k.plan_lock(&f.proj).unwrap();
    assert!(
        plan.notes.iter().any(|n| n.text.contains("没有记提交")),
        "{:?}",
        plan.notes
    );
}
