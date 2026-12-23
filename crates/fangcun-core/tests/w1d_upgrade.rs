//! W1-D：版本正本取不回时，升级不能悄悄当成「没有改动」。

mod w1b_common;

use std::collections::BTreeSet;
use std::fs;
use std::path::PathBuf;

use fangcun_core::model::{AssetState, ProjectId, ToolId};
use fangcun_core::{Error, Kernel};
use w1b_common::*;

/// 拷入仓库的项目装着带脚本的 harness，来源有了新版本、也检查过上游。
/// 返回旧版本和新版本在资产库里的正本。
fn behind(name: &str) -> (Fixture, Kernel, Vec<PathBuf>, Vec<PathBuf>) {
    let f = fixture(name);
    let k = kernel(&f).with_command_dirs(Vec::new());
    lock_and_sync(&k, &f.proj, &manifest("vendor", HARNESS));
    let old: BTreeSet<PathBuf> = objects(&f).into_iter().collect();
    write(&f.mine.join("harness/SKILL.md"), &format!("{SKILL}v2\n"));
    commit_all(&f.mine, "two");
    k.check_upstream().unwrap();
    let new = objects(&f)
        .into_iter()
        .filter(|o| !old.contains(o))
        .collect();
    (f, k, old.into_iter().collect(), new)
}

fn update_of(f: &Fixture, k: &Kernel) -> (bool, usize) {
    let context = k
        .effective_context(&f.proj, &ToolId::from(ToolId::CLAUDE_CODE))
        .unwrap();
    let item = context.items.iter().find(|i| i.name == "harness").unwrap();
    let update = item.update.as_ref().expect("可更新");
    (update.scripts, update.files.len())
}

#[test]
fn a_missing_old_version_still_asks_for_a_script_review() {
    let (f, k, old, _) = behind("lost-old");
    assert!(!old.is_empty());
    for object in &old {
        fs::remove_dir_all(object).unwrap();
    }

    // 检查器：按「全部新增」出差异，带脚本。
    let (scripts, files) = update_of(&f, &k);
    assert!(scripts);
    assert!(files >= 3, "{files}");
    let project = k
        .projects()
        .unwrap()
        .into_iter()
        .find(|p| p.name == "proj")
        .unwrap();
    assert_eq!(project.state, Some(AssetState::ScriptChanged));
    // 上游检查的归组同一个口径。
    let report = k.check_upstream().unwrap();
    assert!(report.items[0].scripts);
    assert!(!report.items[0].files.is_empty());
}

#[test]
fn a_missing_new_version_blocks_the_upgrade_and_says_why() {
    let (f, k, _, new) = behind("lost-new");
    assert!(!new.is_empty());
    for object in &new {
        fs::remove_dir_all(object).unwrap();
    }

    let (scripts, files) = update_of(&f, &k);
    assert!(!scripts);
    assert_eq!(files, 0);
    let id = ProjectId(f.proj.to_string_lossy().into_owned());
    match k.plan_update(Some("harness"), &[id]) {
        Err(Error::Blocked(text)) => assert!(text.contains("取不到新版本内容"), "{text}"),
        other => panic!("应当拦下升级，得到 {other:?}"),
    }
}
