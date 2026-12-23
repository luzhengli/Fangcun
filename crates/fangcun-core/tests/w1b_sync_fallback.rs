//! C-03 接线：锁里记的提交这台机器上没有了（来源改写过历史），内容一样时仍能同步。

mod w1b_common;

use std::fs;

use w1b_common::*;

#[test]
fn a_rewritten_source_history_with_the_same_content_still_syncs() {
    let f = fixture("rewritten");
    let k = kernel(&f);
    lock_and_sync(&k, &f.proj, &manifest("vendor", HARNESS));
    git(&f.mine, &["commit", "-q", "--amend", "-m", "rewritten"]);
    git(&f.mine, &["reflog", "expire", "--expire=now", "--all"]);
    git(&f.mine, &["gc", "-q", "--prune=now"]);
    fs::remove_dir_all(f.home.library_dir()).unwrap();
    fs::remove_dir_all(f.proj.join(".agents")).unwrap();

    k.apply(&k.plan_sync(&f.proj).unwrap()).unwrap();
    assert_eq!(read(&f.proj.join(".agents/skills/harness/SKILL.md")), SKILL);
}
