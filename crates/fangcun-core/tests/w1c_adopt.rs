//! W1-C：收录（C-09、K-01、K-02）。

mod w1c_common;

use std::fs;

use fangcun_core::model::SyncMode;
use fangcun_core::scanner::FindingStatus;
use w1c_common::*;

const CLAUDE: &str = "\"claude-code\"";

/// C-09：拷入仓库的项目收录后实体文件原样不动，只收进资产库；全局层照旧换成软链；
/// 之后认作已收录，被改过时能识别。
#[test]
fn vendor_project_adopt_keeps_real_files_and_remembers_them() {
    let f = Fixture::new("c09-vendor");
    let root = f.project("demo", CLAUDE, SyncMode::Vendor);
    let in_project = root.join(".claude/skills/tdd");
    let in_global = f.home.join(".claude/skills/tdd");
    skill(&in_project, "tdd", "body");
    skill(&in_global, "tdd", "body");
    let before = tree(&in_project);

    let kernel = f.kernel(&[&root]);
    let plan = kernel.plan_adopt("tdd").unwrap();
    assert!(
        plan.changes
            .iter()
            .all(|c| !c.path.to_string_lossy().contains("demo/.claude/skills")),
        "拷入仓库的项目里不应有任何改动：{:?}",
        plan.changes
    );
    kernel.apply(&plan).unwrap();
    assert!(!is_symlink(&in_project));
    assert_eq!(tree(&in_project), before);
    assert!(is_symlink(&in_global));

    let kernel = f.kernel(&[&root]);
    assert!(kernel.plan_adopt("tdd").is_err(), "两处都已收录");
    let overview = kernel.library_overview().unwrap();
    assert_eq!(overview.unknown, 0);
    let row = overview.rows.iter().find(|r| r.name == "tdd").unwrap();
    let text = serde_json::to_string(row).unwrap();
    assert!(text.contains("demo"), "资产库里能看到项目在用：{text}");

    fs::write(
        in_project.join("SKILL.md"),
        "---\nname: tdd\n---\nchanged\n",
    )
    .unwrap();
    let kernel = f.kernel(&[&root]);
    let row = kernel
        .library_overview()
        .unwrap()
        .rows
        .into_iter()
        .find(|r| r.name == "tdd")
        .unwrap();
    assert!(
        serde_json::to_value(&row).unwrap()["status"] == "drift",
        "改过的保留副本要能识别：{row:?}"
    );
    let again = kernel.plan_adopt("tdd").unwrap();
    assert!(!again.changes.is_empty(), "改过的可以再收录一版");
}

/// C-09：被 git 跟踪且队友拿不到来源的 skill 换成软链前要说明；没跟踪的不说。
#[test]
fn link_project_warns_when_git_tracked_skill_has_no_shareable_source() {
    let f = Fixture::new("c09-git");
    let root = f.project_dir("demo");
    fs::remove_dir_all(root.join(".git")).unwrap();
    git(&root, &["init", "-q"]);
    write(
        &root.join("fangcun.toml"),
        "[project]\ntargets = [\"claude-code\"]\nmode = \"link\"\n",
    );
    let kernel = f.kernel(&[&root]);
    let init = kernel
        .plan_init(&root, false, Some(SyncMode::Link))
        .unwrap();
    kernel.apply(&init).unwrap();
    skill(&root.join(".claude/skills/tracked"), "tracked", "body");
    skill(&root.join(".claude/skills/scratch"), "scratch", "body");
    git(&root, &["add", ".claude/skills/tracked"]);

    let kernel = f.kernel(&[&root]);
    let warned = |name: &str| {
        kernel
            .plan_adopt(name)
            .unwrap()
            .notes
            .iter()
            .any(|n| n.text.contains("git") && n.text.contains("队友"))
    };
    assert!(warned("tracked"));
    assert!(!warned("scratch"));
}

/// K-01：分叉副本一键收录后，「重复」不再算待处理。
#[test]
fn forked_duplicate_is_not_pending_after_all_copies_are_managed() {
    let f = Fixture::new("k01-fork");
    let root = f.project("demo", CLAUDE, SyncMode::Vendor);
    skill(&f.home.join(".claude/skills/tdd"), "tdd", "one");
    skill(&root.join(".claude/skills/tdd"), "tdd", "two");

    let kernel = f.kernel(&[&root]);
    let plan = kernel.plan_finding("duplicate:tdd").unwrap();
    kernel.apply(&plan).unwrap();

    // 活动记录的时间精确到秒：隔开一秒，这次重新体检就不再把它当作「刚处理过」。
    std::thread::sleep(std::time::Duration::from_millis(1100));
    let report = f.kernel(&[&root]).rescan().unwrap();
    assert!(
        !report
            .findings
            .iter()
            .any(|x| x.id == "duplicate:tdd" && x.status == FindingStatus::Pending),
        "{:#?}",
        report.findings
    );
    let pending = report
        .findings
        .iter()
        .filter(|x| x.status != FindingStatus::NotScanned)
        .count();
    assert_eq!(report.progress.total as usize, pending);
}

/// K-01：仓库 `skills/` 源目录里的副本不能收录，单独说明；不能一键收录的原因永远非空。
#[test]
fn repo_source_copy_is_explained_separately() {
    let f = Fixture::new("k01-repo");
    let root = f.project("demo", CLAUDE, SyncMode::Link);
    skill(&f.home.join(".claude/skills/tdd"), "tdd", "one");
    skill(&root.join("skills/tdd"), "tdd", "one");

    let kernel = f.kernel(&[&root]);
    let plan = kernel.plan_adopt("tdd").unwrap();
    assert!(
        plan.notes.iter().any(|n| n.text.contains("skills/")),
        "{:?}",
        plan.notes
    );
    kernel.apply(&plan).unwrap();

    // 安装的副本都已受管，只剩源目录：不再算重复。
    let report = f.kernel(&[&root]).rescan().unwrap();
    assert!(
        !report
            .findings
            .iter()
            .any(|x| x.id == "duplicate:tdd" && x.status == FindingStatus::Pending),
        "{:#?}",
        report.findings
    );
    let error = f.kernel(&[&root]).plan_adopt("tdd").unwrap_err();
    assert!(error.to_string().contains("skills/"), "{error}");
}

/// K-02：只收录某个项目里的那一份，全局和别的项目不动。
#[test]
fn adopt_one_project_copy_only() {
    let f = Fixture::new("k02");
    let one = f.project("one", CLAUDE, SyncMode::Link);
    let two = f.project("two", CLAUDE, SyncMode::Link);
    for dir in [
        f.home.join(".claude/skills/tdd"),
        one.join(".claude/skills/tdd"),
        two.join(".claude/skills/tdd"),
    ] {
        skill(&dir, "tdd", "body");
    }

    let kernel = f.kernel(&[&one, &two]);
    let plan = kernel.plan_adopt_in("tdd", Some(&one), false).unwrap();
    kernel.apply(&plan).unwrap();
    assert!(is_symlink(&one.join(".claude/skills/tdd")));
    assert!(!is_symlink(&two.join(".claude/skills/tdd")));
    assert!(!is_symlink(&f.home.join(".claude/skills/tdd")));
}

/// C-09：旧收录台账没有 `kept` 键，照样读得懂，原有条目原样写回。
#[test]
fn old_adopted_ledger_still_loads() {
    let f = Fixture::new("c09-old-ledger");
    let ledger = f.home.join(".fangcun/state/adopted.toml");
    write(
        &ledger,
        "[[link]]\npath = \"/nowhere/skills/old\"\nasset = \"old\"\nhash = \"abc\"\n",
    );
    skill(&f.home.join(".claude/skills/tdd"), "tdd", "body");
    let kernel = f.kernel(&[]);
    let plan = kernel.plan_adopt("tdd").unwrap();
    kernel.apply(&plan).unwrap();
    let text = read(&ledger);
    assert!(text.contains("asset = \"old\""), "{text}");
    assert!(!text.contains("kept"), "{text}");
}
