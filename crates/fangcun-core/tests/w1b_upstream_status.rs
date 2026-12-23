//! 上游检查：没查过和查过没有更新分得开；一个来源失败不影响别的；原因查得到，不带凭据。

mod w1b_common;

use std::fs;

use fangcun_core::library::source::Sources;
use w1b_common::*;

#[test]
fn never_checked_differs_from_checked_and_up_to_date() {
    let f = fixture("never");
    let k = kernel(&f);
    lock_and_sync(&k, &f.proj, &manifest("vendor", HARNESS));
    assert_eq!(k.last_upstream_check().unwrap(), None);
    assert!(k.check_upstream().unwrap().items.is_empty());
    assert!(k.last_upstream_check().unwrap().is_some());
    assert!(k.upstream_errors().unwrap().is_empty());
}

#[test]
fn one_broken_source_leaves_the_others_checked_and_keeps_the_reason() {
    let f = fixture("broken");
    let second = f.base.join("second");
    write(&second.join("other/SKILL.md"), "---\nname: other\n---\no\n");
    init_repo(&second);
    commit_all(&second, "one");
    Sources::open(&f.home)
        .remember_local("second", &second)
        .unwrap();
    let k = kernel(&f);
    let skills = format!("{HARNESS}\nother = {{ source = \"local:second\" }}");
    lock_and_sync(&k, &f.proj, &manifest("vendor", &skills));

    fs::rename(&second, f.base.join("moved")).unwrap();
    write(&f.mine.join("harness/SKILL.md"), &format!("{SKILL}v2\n"));
    commit_all(&f.mine, "two");
    let report = k.check_upstream().unwrap();
    assert_eq!(report.items.len(), 1, "{report:?}");
    assert_eq!(report.items[0].asset, "harness");
    let errors = k.upstream_errors().unwrap();
    assert_eq!(errors, report.errors);
    assert!(
        errors.len() == 1 && errors[0].contains("local:second"),
        "{errors:?}"
    );
}

#[test]
fn a_failed_fetch_does_not_show_the_credentials_in_its_reason() {
    let f = fixture("creds");
    let k = kernel(&f);
    write(
        &f.proj.join("fangcun.toml"),
        &manifest("vendor", "tdd = { source = \"github:acme/skills\" }"),
    );
    write(
        &f.proj.join("fangcun.lock"),
        "version = 1\n\n[skills.tdd]\nsource = \"github:acme/skills\"\ncommit = \"0000000000000000000000000000000000000000\"\npath = \"tdd\"\nhash = \"00\"\n",
    );
    let k = k.with_github_base("http://bob:s3cr3t-pw@127.0.0.1:1");
    k.check_upstream().unwrap();
    let errors = k.upstream_errors().unwrap().join("\n");
    assert!(!errors.is_empty());
    assert!(!errors.contains("s3cr3t-pw"), "报错里带了凭据");
}
