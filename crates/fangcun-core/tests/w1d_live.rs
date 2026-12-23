//! W1-D：待处理只有一个来源。「本地已改」「可更新」实时并进体检发现，各处数到的是同一个数。

mod w1b_common;

use std::fs;

use serde_json::Value;
use w1b_common::*;

fn pending(report: &Value) -> Vec<&Value> {
    report["findings"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|f| f["status"] == "pending")
        .collect()
}

fn affects(finding: &Value, project: &str) -> bool {
    finding["projects"]
        .as_array()
        .is_some_and(|all| all.iter().any(|p| p == project))
}

fn of<'a>(report: &'a Value, category: &str) -> Vec<&'a Value> {
    pending(report)
        .into_iter()
        .filter(|f| f["category"] == category)
        .collect()
}

#[test]
fn drift_and_update_are_live_findings_and_every_count_agrees() {
    let f = fixture("w1d-live");
    let second = f.user_home.join("second");
    fs::create_dir_all(second.join(".git")).unwrap();
    register(&f, &[f.proj.clone(), second.clone()]);
    let k = kernel(&f).with_command_dirs(Vec::new());
    lock_and_sync(&k, &f.proj, &manifest("vendor", HARNESS));
    lock_and_sync(&k, &second, &manifest("vendor", HARNESS));
    // 先扫一次，之后的磁盘变化和上游检查都不重扫。
    k.doctor().unwrap();

    write(&f.mine.join("harness/SKILL.md"), &format!("{SKILL}v2\n"));
    commit_all(&f.mine, "two");
    k.check_upstream().unwrap();
    let edited = second.join(".agents/skills/harness/SKILL.md");
    let original = read(&edited);
    write(&edited, "mine\n");

    let report = serde_json::to_value(k.doctor().unwrap()).unwrap();
    let drift = of(&report, "drift");
    assert_eq!(drift.len(), 1, "{drift:#?}");
    assert_eq!(drift[0]["asset"], "harness");
    assert_eq!(drift[0]["kind"], "skill");
    assert_eq!(drift[0]["project"], second.to_str().unwrap());
    assert_eq!(drift[0]["target"], "drift");

    // 同一资产两个项目可更新：合成一条，列出两个项目。
    let update = of(&report, "update");
    assert_eq!(update.len(), 1, "{update:#?}");
    assert_eq!(update[0]["asset"], "harness");
    assert_eq!(update[0]["target"], "upgrade");
    assert!(update[0]["project"].is_null());
    assert_eq!(update[0]["locations"].as_array().unwrap().len(), 2);

    // 三处同一个数：总数按发现条数，项目角标按 `projects` 里有没有它。
    let total = pending(&report).len();
    assert_eq!(k.overview().unwrap().pending as usize, total);
    for project in &k.projects().unwrap() {
        let own = pending(&report)
            .iter()
            .filter(|f| affects(f, &project.id.0))
            .count();
        assert_eq!(project.pending as usize, own, "{}", project.name);
    }

    // 实时结果不进扫描缓存：改回去就没了。
    write(&edited, &original);
    let report = serde_json::to_value(k.doctor().unwrap()).unwrap();
    assert!(of(&report, "drift").is_empty());

    // 项目目录没了：不重扫也不再计数。
    write(&edited, "mine\n");
    fs::remove_dir_all(&second).unwrap();
    let report = serde_json::to_value(k.doctor().unwrap()).unwrap();
    assert_eq!(
        k.overview().unwrap().pending as usize,
        pending(&report).len()
    );
    let projects = k.projects().unwrap();
    let gone = projects.iter().find(|p| p.name == "second").unwrap();
    assert!(gone.missing);
    assert_eq!(gone.pending, 0);
}

#[test]
fn an_update_shared_by_two_projects_counts_on_both_badges() {
    let f = fixture("w1d-shared-update");
    let second = f.user_home.join("second");
    fs::create_dir_all(second.join(".git")).unwrap();
    register(&f, &[f.proj.clone(), second.clone()]);
    let k = kernel(&f).with_command_dirs(Vec::new());
    lock_and_sync(&k, &f.proj, &manifest("vendor", HARNESS));
    lock_and_sync(&k, &second, &manifest("vendor", HARNESS));
    write(&f.mine.join("harness/SKILL.md"), &format!("{SKILL}v2\n"));
    commit_all(&f.mine, "two");
    k.check_upstream().unwrap();

    let report = serde_json::to_value(k.doctor().unwrap()).unwrap();
    assert_eq!(of(&report, "update").len(), 1);
    assert_eq!(k.overview().unwrap().pending, 1, "{report:#}");
    let projects = k.projects().unwrap();
    assert_eq!(projects.len(), 2);
    for project in &projects {
        assert_eq!(project.pending, 1, "{}", project.name);
        assert!(affects(of(&report, "update")[0], &project.id.0));
    }
}
