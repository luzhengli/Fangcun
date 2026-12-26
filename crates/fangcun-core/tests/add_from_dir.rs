//! 「添加 → 本机目录」：列出目录里的技能，选中的加进项目，来源登记在同一份计划里。

mod w1c_common;

use std::fs;
use std::path::{Path, PathBuf};

use fangcun_core::Kernel;
use fangcun_core::journal::RecordFilter;
use fangcun_core::model::SyncMode;
use w1c_common::*;

const CLAUDE: &str = "\"claude-code\"";

fn repo(f: &Fixture, name: &str, skills: &[&str]) -> PathBuf {
    let dir = f.home.join("code").join(name);
    for s in skills {
        skill(&dir.join("skills").join(s), s, "body");
    }
    dir
}

fn picks(names: &[&str]) -> Vec<String> {
    names.iter().map(|n| format!("skills/{n}")).collect()
}

fn sources_text(f: &Fixture) -> String {
    fs::read_to_string(f.home.join(".fangcun/sources.toml")).unwrap_or_default()
}

/// 主目录里的全部文件。活动记录除外：第一次扫描会记一条体检。
fn user_files(f: &Fixture) -> Vec<(String, Vec<u8>)> {
    let mut files = tree(&f.home);
    files.retain(|(path, _)| !path.starts_with(".fangcun/journal"));
    files
}

fn error(k: &Kernel, root: &Path, dir: &Path, source: &str, paths: &[String]) -> String {
    k.plan_add_from_dir(root, dir, source, paths)
        .unwrap_err()
        .to_string()
}

#[test]
fn scanning_lists_skills_and_writes_nothing() {
    let f = Fixture::new("dir-scan");
    let dir = repo(&f, "my skills", &["tdd", "review"]);
    write(&dir.join("bad/SKILL.md"), "---\nname: ../x\n---\n");
    let k = f.kernel(&[]);
    let before = user_files(&f);

    let scan = k.scan_local_dir(&dir).unwrap();
    assert_eq!(scan.dir, "~/code/my skills");
    assert_eq!(scan.source, "my-skills");
    assert!(!scan.registered);
    let rows: Vec<_> = scan
        .skills
        .iter()
        .map(|s| (s.name.as_str(), s.path.as_str(), s.blocked.is_some()))
        .collect();
    assert_eq!(
        rows,
        [
            ("../x", "bad", true),
            ("review", "skills/review", false),
            ("tdd", "skills/tdd", false),
        ]
    );
    assert_eq!(scan.skills[1].description.as_deref(), Some("review"));
    // 展示路径能原样传回来。
    assert_eq!(k.scan_local_dir(Path::new(&scan.dir)).unwrap(), scan);
    assert!(user_files(&f) == before);

    for bad in ["relative/dir", "~", "~/.ssh", "/"] {
        assert!(k.scan_local_dir(Path::new(bad)).is_err(), "{bad}");
    }
}

#[test]
fn adding_registers_the_source_in_the_same_plan() {
    let f = Fixture::new("dir-add");
    let root = f.project("demo", CLAUDE, SyncMode::Link);
    let dir = repo(&f, "team", &["tdd", "review", "other"]);
    let k = f.kernel(&[&root]);
    let before = user_files(&f);

    let plan = k
        .plan_add_from_dir(&root, &dir, "team", &picks(&["tdd", "review"]))
        .unwrap();
    assert!(!plan.blocked, "{:?}", plan.notes);
    assert_eq!(plan.title, "把 review、tdd 加进 demo");
    assert!(
        plan.changes
            .iter()
            .any(|c| c.path.ends_with("sources.toml")),
        "{:?}",
        plan.changes
    );
    assert!(user_files(&f) == before, "出计划时不写任何文件");

    k.apply(&plan).unwrap();
    assert!(sources_text(&f).contains("team"));
    let manifest = read(&root.join("fangcun.toml"));
    assert!(manifest.contains("local:team") && !manifest.contains("other"));
    for name in ["tdd", "review"] {
        assert!(
            root.join(".claude/skills")
                .join(name)
                .join("SKILL.md")
                .is_file()
        );
    }
    let scan = k.scan_local_dir(&dir).unwrap();
    assert!(scan.registered);

    // 登记过的再加一项：不再写来源表，活动里记下同样效果的命令。
    let k = f.kernel(&[&root]);
    let plan = k
        .plan_add_from_dir(&root, &dir, "team", &picks(&["other"]))
        .unwrap();
    assert!(
        !plan
            .changes
            .iter()
            .any(|c| c.path.ends_with("sources.toml"))
    );

    k.apply(&plan).unwrap();
    let record = k.log(&RecordFilter::default()).unwrap().remove(0);
    assert_eq!(
        record.command.as_deref(),
        Some("fangcun add local:team@other")
    );

    // 已在清单里的不重复写。
    let plan = k
        .plan_add_from_dir(&root, &dir, "team", &picks(&["tdd"]))
        .unwrap();
    assert!(plan.changes.is_empty());
    assert_eq!(plan.title, "tdd 已在 demo 的清单里");
}

#[test]
fn rolling_back_takes_the_skill_and_the_source_out() {
    let f = Fixture::new("dir-undo");
    let root = f.project("demo", CLAUDE, SyncMode::Link);
    let dir = repo(&f, "team", &["tdd"]);
    let k = f.kernel(&[&root]);
    let manifest = read(&root.join("fangcun.toml"));
    let plan = k
        .plan_add_from_dir(&root, &dir, "team", &picks(&["tdd"]))
        .unwrap();
    k.apply(&plan).unwrap();
    let latest = k.log(&RecordFilter::default()).unwrap()[0].id.clone();
    let undo = k.plan_rollback_record(&latest).unwrap();
    assert!(!undo.blocked, "{:?}", undo.notes);
    k.apply(&undo).unwrap();
    assert_eq!(read(&root.join("fangcun.toml")), manifest);
    assert!(!root.join(".claude/skills/tdd").exists());
    assert!(!sources_text(&f).contains("team"));
}

#[test]
fn a_source_name_never_silently_moves_to_another_directory() {
    let f = Fixture::new("dir-names");
    let root = f.project("demo", CLAUDE, SyncMode::Link);
    let first = repo(&f, "a/team", &["tdd"]);
    let second = repo(&f, "b/team", &["review"]);
    let k = f.kernel(&[&root]);
    k.add_local_source("team", &first).unwrap();

    assert_eq!(k.scan_local_dir(&second).unwrap().source, "team-2");
    let taken = error(&k, &root, &second, "team", &picks(&["review"]));
    assert!(taken.contains("已经用于 ~/code/a/team"), "{taken}");
    let renamed = error(&k, &root, &first, "mine", &picks(&["tdd"]));
    assert!(renamed.contains("已经登记为来源 team"), "{renamed}");
    assert!(error(&k, &root, &first, "team", &[]).contains("要加的技能"));

    // 原目录不在了：名字可以改指到新目录，计划里写明。
    fs::remove_dir_all(&first).unwrap();
    assert_eq!(k.scan_local_dir(&second).unwrap().source, "team");
    let plan = k
        .plan_add_from_dir(&root, &second, "team", &picks(&["review"]))
        .unwrap();
    assert!(
        plan.changes
            .iter()
            .any(|c| c.detail.contains("本机来源 team 改为 ~/code/b/team")),
        "{:?}",
        plan.changes
    );
}

/// 克隆来的项目清单里已经写了 `local:team@tdd`，本机还没有这个来源：选目录、填同一个名字就补上。
#[test]
fn a_missing_source_can_be_supplied_for_a_declared_skill() {
    let f = Fixture::new("dir-missing");
    let root = f.project("demo", CLAUDE, SyncMode::Link);
    let dir = repo(&f, "elsewhere", &["tdd"]);
    let manifest = root.join("fangcun.toml");
    let text = format!(
        "{}\n[skills]\ntdd = {{ source = \"local:team\" }}\n",
        read(&manifest)
    );
    fs::write(&manifest, &text).unwrap();
    let k = f.kernel(&[&root]);
    let plan = k
        .plan_add_from_dir(&root, &dir, "team", &picks(&["tdd"]))
        .unwrap();
    assert!(!plan.blocked, "{:?}", plan.notes);
    k.apply(&plan).unwrap();
    assert_eq!(read(&manifest), text);
    assert!(sources_text(&f).contains("team"));
    assert!(root.join(".claude/skills/tdd/SKILL.md").is_file());
}

/// 目录里有两份同名的：清单写明选的是哪一份；两份一起选不行。
#[test]
fn same_named_skills_are_told_apart_by_path() {
    let f = Fixture::new("dir-same");
    let root = f.project("demo", CLAUDE, SyncMode::Link);
    let dir = repo(&f, "team", &["tdd"]);
    skill(&dir.join("old/tdd"), "tdd", "old body");
    let k = f.kernel(&[&root]);
    let both = ["skills/tdd".to_owned(), "old/tdd".to_owned()];
    assert!(error(&k, &root, &dir, "team", &both).contains("两个叫 tdd"));
    let plan = k
        .plan_add_from_dir(&root, &dir, "team", &both[1..])
        .unwrap();
    k.apply(&plan).unwrap();
    assert!(read(&root.join("fangcun.toml")).contains("path = \"old/tdd\""));
    assert!(read(&root.join(".claude/skills/tdd/SKILL.md")).contains("old body"));
}
