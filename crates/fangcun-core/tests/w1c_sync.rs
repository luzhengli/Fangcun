//! W1-C：拷入仓库同步（C-02）与释放受管软链。

mod w1c_common;

use std::fs;
use std::os::unix::fs::symlink;

use fangcun_core::journal::RecordFilter;
use fangcun_core::model::SyncMode;
use w1c_common::*;

const CLAUDE: &str = "\"claude-code\"";

/// C-02：目标是指向本地仓库的软链时，换掉软链本身，软链指向的内容逐字节不变。
#[test]
fn vendor_sync_replaces_symlink_to_local_repo_without_touching_it() {
    let f = Fixture::new("c02");
    let repo = f.base.join("skill-repo");
    skill(&repo.join("tdd"), "tdd", "from repo");
    write(&repo.join("tdd/notes.md"), "keep\n");
    git(&repo, &["init", "-q", "-b", "main"]);
    git(&repo, &["add", "-A"]);
    git(&repo, &["commit", "-q", "-m", "init"]);
    let root = f.project("demo", CLAUDE, SyncMode::Vendor);
    let kernel = f.kernel(&[&root]);
    kernel.add_local_source("mine", &repo).unwrap();
    let add = kernel.plan_add(&root, "local:mine@tdd").unwrap();
    kernel.apply(&add).unwrap();

    let target = root.join(".agents/skills/tdd");
    fs::remove_dir_all(&target).unwrap();
    symlink(repo.join("tdd"), &target).unwrap();
    let before = tree(&repo.join("tdd"));

    let kernel = f.kernel(&[&root]);
    let plan = kernel.plan_sync(&root).unwrap();
    assert!(!plan.blocked, "{:?}", plan.notes);
    kernel.apply(&plan).unwrap();
    assert!(!is_symlink(&target));
    assert!(target.join("notes.md").is_file());
    assert_eq!(tree(&repo.join("tdd")), before);
    let files = tree(&target);

    // 回滚把软链放回去，再撤销这次回滚又换成实体目录，软链指向的内容始终不变。
    for linked in [true, false, true, false] {
        let latest = kernel.log(&RecordFilter::default()).unwrap()[0].id.clone();
        let undo = kernel.plan_rollback_record(&latest).unwrap();
        assert!(!undo.blocked, "{:?}", undo.notes);
        kernel.apply(&undo).unwrap();
        assert_eq!(is_symlink(&target), linked);
        assert_eq!(tree(&repo.join("tdd")), before);
    }
    assert_eq!(tree(&target), files);

    // 中间目录是指向仓库外的软链时照样拒绝。
    let outside = f.base.join("outside");
    fs::create_dir_all(&outside).unwrap();
    fs::remove_dir_all(root.join(".agents/skills")).unwrap();
    symlink(&outside, root.join(".agents/skills")).unwrap();
    let refused = kernel
        .plan_sync(&root)
        .and_then(|plan| kernel.apply(&plan).map(|_| plan.blocked));
    assert!(!matches!(refused, Ok(false)), "{refused:?}");
    assert!(tree(&outside).is_empty());
}

/// 释放受管软链：全局层和本机软链项目换回实体文件，内容一致，可回滚。
#[test]
fn release_turns_managed_links_back_into_files_and_can_be_rolled_back() {
    let f = Fixture::new("release");
    let root = f.project("demo", CLAUDE, SyncMode::Link);
    let in_global = f.home.join(".claude/skills/tdd");
    let in_project = root.join(".claude/skills/tdd");
    for dir in [&in_global, &in_project] {
        skill(dir, "tdd", "body");
        write(&dir.join("scripts/run.sh"), "#!/bin/sh\necho ok\n");
    }
    skill(&f.home.join(".claude/skills/other"), "other", "body");
    let original = tree(&in_global);
    let kernel = f.kernel(&[&root]);
    for name in ["tdd", "other"] {
        let plan = kernel.plan_adopt(name).unwrap();
        kernel.apply(&plan).unwrap();
    }
    assert!(is_symlink(&in_global) && is_symlink(&in_project));
    let objects = f.home.join(".fangcun/library/objects");
    let library = tree(&objects);

    // 只处理一项。
    let kernel = f.kernel(&[&root]);
    let plans = kernel.plan_release(Some("tdd")).unwrap();
    assert_eq!(plans.len(), 1, "全局层与项目合成一份");
    let mut records = Vec::new();
    for plan in &plans {
        assert!(!plan.blocked, "{:?}", plan.notes);
        records.push(kernel.apply(plan).unwrap().record);
    }
    for dir in [&in_global, &in_project] {
        assert!(!is_symlink(dir));
        assert_eq!(tree(dir), original);
    }
    assert!(is_symlink(&f.home.join(".claude/skills/other")));
    assert_eq!(tree(&objects), library, "资产库不动");
    use std::os::unix::fs::PermissionsExt;
    let kernel = f.kernel(&[&root]);
    let rest = kernel.plan_release(None).unwrap();
    assert_eq!(rest.len(), 1);
    records.push(kernel.apply(&rest[0]).unwrap().record);
    assert!(!is_symlink(&f.home.join(".claude/skills/other")));
    assert!(f.kernel(&[&root]).plan_release(None).unwrap().is_empty());
    let mode = fs::metadata(in_global.join("SKILL.md"))
        .unwrap()
        .permissions()
        .mode();
    assert_ne!(mode & 0o200, 0, "换回的文件可写");

    for record in records.iter().rev() {
        let kernel = f.kernel(&[&root]);
        let undo = kernel.plan_rollback_record(record).unwrap();
        assert!(!undo.blocked, "{:?}", undo.notes);
        kernel.apply(&undo).unwrap();
    }
    assert!(is_symlink(&in_global) && is_symlink(&in_project));
    assert!(is_symlink(&f.home.join(".claude/skills/other")));
    assert_eq!(tree(&objects), library);
}

/// 释放受管软链：同步出来的项目软链也换回实体文件。
#[test]
fn release_covers_synced_project_links() {
    let f = Fixture::new("release-sync");
    let repo = f.base.join("skill-repo");
    skill(&repo.join("tdd"), "tdd", "from repo");
    git(&repo, &["init", "-q", "-b", "main"]);
    git(&repo, &["add", "-A"]);
    git(&repo, &["commit", "-q", "-m", "init"]);
    let root = f.project("demo", CLAUDE, SyncMode::Link);
    let kernel = f.kernel(&[&root]);
    kernel.add_local_source("mine", &repo).unwrap();
    let add = kernel.plan_add(&root, "local:mine@tdd").unwrap();
    kernel.apply(&add).unwrap();
    let target = root.join(".agents/skills/tdd");
    assert!(is_symlink(&target));

    let kernel = f.kernel(&[&root]);
    for plan in kernel.plan_release(None).unwrap() {
        kernel.apply(&plan).unwrap();
    }
    assert!(!is_symlink(&target));
    assert_eq!(tree(&target), tree(&repo.join("tdd")));
    let claude = root.join(".claude/skills/tdd");
    assert!(claude.join("SKILL.md").is_file(), "工具链接仍然有效");
}
