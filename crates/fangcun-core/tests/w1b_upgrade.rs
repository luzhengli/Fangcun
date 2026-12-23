//! K-13：升级不再静默跳过。

mod w1b_common;

use std::fs;

use fangcun_core::model::ProjectId;
use fangcun_core::{Error, Kernel};
use w1b_common::*;

fn id(path: &std::path::Path) -> ProjectId {
    ProjectId(path.to_string_lossy().into_owned())
}

/// 拷入仓库的项目装好 harness，来源之后有了新版本，检查过上游。
fn behind(name: &str) -> (Fixture, Kernel) {
    let f = fixture(name);
    let k = kernel(&f);
    lock_and_sync(&k, &f.proj, &manifest("vendor", HARNESS));
    write(&f.mine.join("harness/SKILL.md"), &format!("{SKILL}v2\n"));
    commit_all(&f.mine, "two");
    k.check_upstream().unwrap();
    (f, k)
}

fn blocked(result: fangcun_core::Result<fangcun_core::materializer::ChangePlan>) -> String {
    match result {
        Err(Error::Blocked(text)) => text,
        other => panic!("应当返回错误，得到 {other:?}"),
    }
}

#[test]
fn a_locally_changed_project_is_an_error_not_an_empty_plan() {
    let (f, k) = behind("skip-drift");
    write(&f.proj.join(".agents/skills/harness/SKILL.md"), "mine\n");
    let text = blocked(k.plan_update(Some("harness"), &[id(&f.proj)]));
    assert!(text.contains("proj") && text.contains("本地修改"), "{text}");
    let text = blocked(k.plan_update(None, &[id(&f.proj)]));
    assert!(text.contains("本地修改"), "{text}");
}

#[test]
fn a_dev_mode_project_is_skipped_and_named() {
    let (f, k) = behind("skip-dev");
    write(
        &f.proj.join("fangcun.local.toml"),
        "[dev]\nskills = [\"harness\"]\n",
    );
    let text = blocked(k.plan_update(Some("harness"), &[id(&f.proj)]));
    assert!(text.contains("开发模式"), "{text}");
}

#[test]
fn nothing_to_upgrade_is_an_error_when_asked_for_by_name() {
    let f = fixture("skip-none");
    let k = kernel(&f);
    lock_and_sync(&k, &f.proj, &manifest("vendor", HARNESS));
    for asset in [Some("harness"), None] {
        let text = blocked(k.plan_update(asset, &[id(&f.proj)]));
        assert!(text.contains("没有可升级的版本"), "{text}");
    }
    // 命令行没有任何可更新项时仍拿到一份空计划。
    assert!(k.plan_update(None, &[]).unwrap().changes.is_empty());
}

#[test]
fn a_version_pinned_by_a_bundle_is_skipped() {
    let f = fixture("skip-bundle");
    let first = git(&f.mine, &["rev-parse", "HEAD"]);
    write(
        &f.home.bundle_file("base"),
        &format!(
            "[bundle]\nname = \"base\"\n\n[skills]\nharness = {{ source = \"local:mine\", pin = \"{}\" }}\n",
            &first[..7]
        ),
    );
    let k = kernel(&f);
    lock_and_sync(
        &k,
        &f.proj,
        "[project]\ntargets = [\"claude-code\"]\nmode = \"vendor\"\nbundles = [\"base\"]\n",
    );
    write(&f.mine.join("harness/SKILL.md"), &format!("{SKILL}v2\n"));
    commit_all(&f.mine, "two");
    k.check_upstream().unwrap();
    let text = blocked(k.plan_update(Some("harness"), &[id(&f.proj)]));
    assert!(text.contains("套装"), "{text}");
}

#[test]
fn the_plan_names_the_skipped_project_and_upgrades_the_rest() {
    let f = fixture("skip-one");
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

    let plan = k
        .plan_update(Some("harness"), &[id(&f.proj), id(&other)])
        .unwrap();
    assert!(
        plan.notes
            .iter()
            .any(|n| n.text.starts_with("other：harness") && n.text.contains("本地修改")),
        "{:?}",
        plan.notes
    );
    assert_eq!(plan.title, "升级 harness（1 个项目）");
    k.apply(&plan).unwrap();
    assert!(read(&f.proj.join(".agents/skills/harness/SKILL.md")).ends_with("v2\n"));
    assert_eq!(
        read(&other.join(".agents/skills/harness/SKILL.md")),
        "mine\n"
    );
}
