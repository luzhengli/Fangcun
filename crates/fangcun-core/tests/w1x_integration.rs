//! Wave 1 整合时补的：预览不写来源表、读不了的 `.gitignore` 不覆盖。

mod w1c_common;

use std::fs;
use std::os::unix::fs::symlink;

use fangcun_core::model::SyncMode;
use w1c_common::*;

/// 按现状反推时认出的本机来源只写在计划里：预览不动 `sources.toml`，应用才写，回滚带走。
#[test]
fn previewing_init_does_not_bind_a_local_source() {
    let f = Fixture::new("x-bind");
    let repo = f.home.join("code/my-skills");
    skill(&repo.join("skills/tdd"), "tdd", "body");
    git(&repo, &["init", "-q", "-b", "main"]);
    git(&repo, &["add", "-A"]);
    git(&repo, &["commit", "-q", "-m", "init"]);
    let root = f.project_dir("demo");
    fs::create_dir_all(root.join(".claude/skills")).unwrap();
    symlink(repo.join("skills/tdd"), root.join(".claude/skills/tdd")).unwrap();
    let table = f.fangcun().root().join("sources.toml");

    let kernel = f.kernel(&[&root]);
    let plan = kernel.plan_init(&root, true, Some(SyncMode::Link)).unwrap();
    assert!(!table.exists(), "预览写了 sources.toml");
    kernel.apply(&plan).unwrap();
    assert!(read(&root.join("fangcun.toml")).contains("local:my-skills"));
    assert!(read(&table).contains("my-skills"));

    let kernel = f.kernel(&[&root]);
    let record = kernel.log(&Default::default()).unwrap()[0].id.clone();
    let undo = kernel.plan_rollback_record(&record).unwrap();
    kernel.apply(&undo).unwrap();
    assert!(!table.exists());
}

/// `.gitignore` 不是 UTF-8 时停下说明，不能当成空文件整份覆盖。
#[test]
fn an_unreadable_gitignore_is_never_overwritten() {
    let f = Fixture::new("x-ignore");
    let root = f.project("demo", "\"claude-code\"", SyncMode::Link);
    let repo = f.base.join("src");
    skill(&repo.join("tdd"), "tdd", "body");
    git(&repo, &["init", "-q", "-b", "main"]);
    git(&repo, &["add", "-A"]);
    git(&repo, &["commit", "-q", "-m", "init"]);
    let bytes = b"node_modules\n# \xff\xfe caf\xe9\n".to_vec();
    fs::write(root.join(".gitignore"), &bytes).unwrap();
    let kernel = f.kernel(&[&root]);
    kernel.add_local_source("mine", &repo).unwrap();
    let result = kernel
        .plan_add(&root, "local:mine@tdd")
        .and_then(|plan| kernel.apply(&plan).map(|_| ()));
    assert_eq!(fs::read(root.join(".gitignore")).unwrap(), bytes);
    let error = result.unwrap_err().to_string();
    assert!(error.contains(".gitignore"), "{error}");
}
