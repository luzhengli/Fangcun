//! 审查修复（读取、上游、换回一侧）：编号见各测试的注释。

mod w1b_common;
mod w1c_common;

use std::collections::BTreeSet;
use std::fs;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};

use fangcun_core::model::{AssetKind, ProjectId, SyncMode, ToolId};
use fangcun_core::scanner::{FindingCategory, FindingStatus, FindingTarget};
use fangcun_core::{Error, Kernel};
use w1b_common as b;
use w1c_common as c;

const CLAUDE: &str = "\"claude-code\"";
/// 带 `sk-` 前缀、够长的假密钥，不是任何真实 token 的形状。
const FAKE: &str = "sk-test-fake-value-for-unit-test";

fn id(path: &Path) -> ProjectId {
    ProjectId(path.to_string_lossy().into_owned())
}

// ───────────── a1-1、a1-12：发给 skills.sh 的输入 ─────────────

#[test]
fn a_pasted_key_is_neither_searched_nor_echoed() {
    let f = c::Fixture::new("fr-secret-search");
    let root = f.project("demo", CLAUDE, SyncMode::Link);
    let kernel = f.kernel(&[&root]);
    let inputs = [
        FAKE.to_owned(),
        format!("GITHUB_TOKEN={FAKE}"),
        format!("find {FAKE}"),
        format!("https://me:{FAKE}@example.com/x@name"),
    ];
    for input in &inputs {
        let error = kernel.plan_add(&root, input).unwrap_err().to_string();
        assert!(!error.contains(FAKE), "add 回显了输入");
        assert!(error.contains("像密钥"), "{error}");
        let error = kernel.search_assets(input, true).unwrap_err().to_string();
        assert!(!error.contains(FAKE), "search 回显了输入");
        assert!(error.contains("像密钥"), "{error}");
    }
    // 只查资产库时照常返回。
    assert!(kernel.search_assets(FAKE, false).unwrap().is_empty());
}

#[test]
fn a_name_that_exists_in_the_working_directory_says_so() {
    let f = c::Fixture::new("fr-cwd-name");
    let root = f.project("demo", CLAUDE, SyncMode::Link);
    let kernel = f.kernel(&[&root]);
    // 集成测试的工作目录是 crate 根目录，里面有 `tests`。
    assert!(Path::new("tests").is_dir());
    let error = kernel.plan_add(&root, "tests").unwrap_err().to_string();
    assert!(error.contains("当前目录里有同名的 tests"), "{error}");
    assert!(error.contains("<owner>/<repo>@tests"), "{error}");
}

// ───────────── a1-3、a1-4、a1-5、a1-11、按起始版本分组 ─────────────

/// 第二个项目（和 `fixture` 的 `proj` 并列），两个都登记。
fn second_project(f: &b::Fixture) -> PathBuf {
    let other = f.user_home.join("other");
    fs::create_dir_all(other.join(".git")).unwrap();
    b::write(&other.join("AGENTS.md"), "# 规则\n");
    b::register(f, &[f.proj.clone(), other.clone()]);
    other
}

/// `follower` 跟着工作目录，`pinned` 固定在当前提交；来源目录里有没提交的新内容。
fn follower_and_pinned(name: &str, pinned_first: bool) -> (b::Fixture, Kernel, PathBuf, PathBuf) {
    let f = b::fixture(name);
    let other = second_project(&f);
    let (follower, pinned) = if pinned_first {
        (other.clone(), f.proj.clone())
    } else {
        (f.proj.clone(), other.clone())
    };
    let commit = b::git(&f.mine, &["rev-parse", "HEAD"]);
    let k = b::kernel(&f).with_project(&other);
    b::lock_and_sync(&k, &follower, &b::manifest("vendor", b::HARNESS));
    b::lock_and_sync(
        &k,
        &pinned,
        &b::manifest(
            "vendor",
            &format!("harness = {{ source = \"local:mine\", pin = \"{commit}\" }}"),
        ),
    );
    b::write(
        &f.mine.join("harness/SKILL.md"),
        &format!("{}working copy\n", b::SKILL),
    );
    (f, k, follower, pinned)
}

#[test]
fn a_pinned_project_never_borrows_the_working_tree_result() {
    // 两种登记顺序：先扫到哪个都不能影响另一个。
    for pinned_first in [false, true] {
        let name = format!("fr-checkkey-{pinned_first}");
        let (_f, k, follower, pinned) = follower_and_pinned(&name, pinned_first);
        let report = k.check_upstream().unwrap();
        let names: Vec<&str> = report
            .items
            .iter()
            .flat_map(|i| i.projects.iter().map(String::as_str))
            .collect();
        let follower_name = follower.file_name().unwrap().to_str().unwrap();
        let pinned_name = pinned.file_name().unwrap().to_str().unwrap();
        assert!(names.contains(&follower_name), "{pinned_first}: {names:?}");
        assert!(!names.contains(&pinned_name), "{pinned_first}: {names:?}");
    }
}

#[test]
fn a_content_hash_is_never_written_into_a_pin() {
    let (f, k, _, pinned) = follower_and_pinned("fr-hash-pin", false);
    k.check_upstream().unwrap();
    // 旧版本写下的上游状态：固定项目拿到了一个没有提交的版本。
    let state = f.home.state_dir().join("upstream.toml");
    let text = b::read(&state);
    let follower_block = text
        .split("[[entry]]")
        .nth(1)
        .unwrap()
        .replace(f.proj.to_str().unwrap(), pinned.to_str().unwrap());
    b::write(&state, &format!("{text}\n[[entry]]{follower_block}"));
    let before = b::read(&pinned.join("fangcun.toml"));

    match k.plan_update(Some("harness"), &[id(&pinned)]) {
        Err(Error::Blocked(why)) => assert!(why.contains("没有对应的提交"), "{why}"),
        Ok(plan) => {
            k.apply(&plan).unwrap();
            panic!(
                "应当拦下，清单现在是：{}",
                b::read(&pinned.join("fangcun.toml"))
            );
        }
        Err(other) => panic!("{other}"),
    }
    assert_eq!(b::read(&pinned.join("fangcun.toml")), before);
}

/// 装好 harness 和 extra 两项的项目，来源之后两项都有了新版本。
fn two_skills_behind(name: &str) -> (b::Fixture, Kernel, PathBuf) {
    let f = b::fixture(name);
    let extra = "---\nname: extra\n---\nbody\n";
    b::write(&f.mine.join("extra/SKILL.md"), extra);
    b::commit_all(&f.mine, "extra");
    let other = second_project(&f);
    let k = b::kernel(&f).with_project(&other);
    let skills = format!("{}\nextra = {{ source = \"local:mine\" }}", b::HARNESS);
    b::lock_and_sync(&k, &f.proj, &b::manifest("vendor", &skills));
    b::lock_and_sync(&k, &other, &b::manifest("vendor", &skills));
    b::write(
        &f.mine.join("harness/SKILL.md"),
        &format!("{}v2\n", b::SKILL),
    );
    b::write(&f.mine.join("extra/SKILL.md"), &format!("{extra}v2\n"));
    b::commit_all(&f.mine, "two");
    k.check_upstream().unwrap();
    (f, k, other)
}

#[test]
fn an_upgrade_goes_stale_when_a_target_declaration_changes() {
    for file in ["fangcun.toml", "fangcun.local.toml", "fangcun.lock"] {
        let name = format!("fr-basis-{}", file.replace('.', "-"));
        let (f, k, _) = two_skills_behind(&name);
        let plan = k.plan_update(Some("harness"), &[id(&f.proj)]).unwrap();
        let path = f.proj.join(file);
        let mut text = fs::read_to_string(&path).unwrap_or_default();
        text.push_str("# edited after preview\n");
        b::write(&path, &text);
        assert!(
            matches!(k.apply(&plan), Err(Error::StalePlan(_))),
            "{file} 改了以后计划还能应用"
        );
    }
}

fn upgraded(f: &b::Fixture, root: &Path) -> (bool, bool) {
    let lock = b::lock(root);
    let current = |asset: &str| {
        let text = b::read(&root.join(format!(".agents/skills/{asset}/SKILL.md")));
        text.ends_with("v2\n") && lock.skills[asset].commit.as_deref() == Some(&head(f))
    };
    (current("harness"), current("extra"))
}

fn head(f: &b::Fixture) -> String {
    b::git(&f.mine, &["rev-parse", "HEAD"])
}

#[test]
fn two_upgrades_of_one_other_project_are_both_kept() {
    let (f, k, other) = two_skills_behind("fr-merge-sync");
    let upgrade = |asset: &str| fangcun_core::manifest::ManifestEdit::Upgrade {
        asset: asset.to_owned(),
        projects: vec![id(&other)],
    };
    let plan = k
        .plan_sync_with(&f.proj, &[upgrade("harness"), upgrade("extra")])
        .unwrap();
    k.apply(&plan).unwrap();
    assert_eq!(upgraded(&f, &other), (true, true));
    assert_eq!(upgraded(&f, &f.proj), (true, true));
}

#[test]
fn a_project_listed_twice_is_upgraded_once() {
    let (f, k, other) = two_skills_behind("fr-merge-update");
    let alias = f.user_home.join("alias");
    symlink(&other, &alias).unwrap();
    let plan = k
        .plan_update(None, &[id(&other), id(&alias), id(&other)])
        .unwrap();
    assert!(
        plan.title.starts_with("升级 extra、harness"),
        "{}",
        plan.title
    );
    assert!(!plan.title.contains("个项目"), "{}", plan.title);
    k.apply(&plan).unwrap();
    assert_eq!(upgraded(&f, &other), (true, true));
}

#[test]
fn a_skipped_first_project_gets_no_snapshot() {
    let (f, k, other) = two_skills_behind("fr-primary");
    b::write(&f.proj.join(".agents/skills/harness/SKILL.md"), "mine\n");
    let plan = k
        .plan_update(Some("harness"), &[id(&f.proj), id(&other)])
        .unwrap();
    assert!(plan.notes.iter().any(|n| n.text.contains("proj")));
    let applied = k.apply(&plan).unwrap();
    assert_eq!(applied.snapshots.len(), 1, "只有一个项目改了");
    let records = k.log(&Default::default()).unwrap();
    let record = records.iter().find(|r| r.id == applied.record).unwrap();
    let scopes = fangcun_core::materializer::rollback::scopes_of(record);
    assert_eq!(scopes.len(), 1, "{scopes:?}");
    assert!(format!("{:?}", scopes[0].0).contains("other"), "{scopes:?}");
}

#[test]
fn projects_on_different_old_versions_get_their_own_diff() {
    let f = b::fixture("fr-from-hash");
    let other = second_project(&f);
    let k = b::kernel(&f).with_project(&other);
    b::lock_and_sync(&k, &f.proj, &b::manifest("vendor", b::HARNESS));
    let one = head(&f);
    b::write(
        &f.mine.join("harness/SKILL.md"),
        "---\nname: harness\n---\nline one\nline two\nsecond\n",
    );
    b::commit_all(&f.mine, "two");
    b::lock_and_sync(&k, &other, &b::manifest("vendor", b::HARNESS));
    let two = head(&f);
    b::write(
        &f.mine.join("harness/SKILL.md"),
        "---\nname: harness\n---\nline one\nline two\nsecond\nthird\n",
    );
    b::commit_all(&f.mine, "three");

    let report = k.check_upstream().unwrap();
    assert_eq!(report.items.len(), 2, "{:?}", report.items.len());
    for item in &report.items {
        let added: u32 = item.files.iter().map(|f| f.added).sum();
        let (from, expected) = if item.projects == ["proj"] {
            (&one, 2)
        } else {
            assert_eq!(item.projects, ["other"]);
            (&two, 1)
        };
        assert!(from.starts_with(&item.from), "{} {}", item.from, from);
        assert_eq!(added, expected, "{}", item.projects[0]);
    }
    // 活动记录仍是一项资产的一个版本一条。
    let records = k.log(&Default::default()).unwrap();
    let updatable: Vec<_> = records
        .iter()
        .filter(|r| r.kind == fangcun_core::journal::RecordKind::Updatable)
        .collect();
    assert_eq!(updatable.len(), 1);
    assert!(updatable[0].summary.contains(&one[..7]));
    assert!(updatable[0].summary.contains(&two[..7]));
}

// ───────────── a1-6：换回实体文件 ─────────────

/// 全局层和两个项目里都有收录成软链的 `tdd`。
fn adopted_everywhere(name: &str) -> (c::Fixture, [PathBuf; 3], Vec<PathBuf>) {
    let f = c::Fixture::new(name);
    let one = f.project("one", CLAUDE, SyncMode::Link);
    let two = f.project("two", CLAUDE, SyncMode::Link);
    let dirs = [
        f.home.join(".claude/skills/tdd"),
        one.join(".claude/skills/tdd"),
        two.join(".claude/skills/tdd"),
    ];
    for dir in &dirs {
        c::skill(dir, "tdd", "body");
    }
    let projects = vec![one, two];
    let k = kernel_for(&f, &projects);
    k.apply(&k.plan_adopt("tdd").unwrap()).unwrap();
    assert!(dirs.iter().all(|d| c::is_symlink(d)));
    (f, dirs, projects)
}

fn kernel_for(f: &c::Fixture, projects: &[PathBuf]) -> Kernel {
    f.kernel(&projects.iter().map(PathBuf::as_path).collect::<Vec<_>>())
}

fn adopted_file(f: &c::Fixture) -> String {
    c::read(&f.home.join(".fangcun/state/adopted.toml"))
}

#[test]
fn releasing_several_scopes_is_one_plan_that_undoes_as_one() {
    let (f, dirs, projects) = adopted_everywhere("fr-release-one");
    let before = adopted_file(&f);
    let k = kernel_for(&f, &projects);
    let plans = k.plan_release(None).unwrap();
    assert_eq!(plans.len(), 1);
    let applied = k.apply(&plans[0]).unwrap();
    assert_eq!(applied.snapshots.len(), 3);
    assert!(dirs.iter().all(|d| !c::is_symlink(d)));
    assert!(!adopted_file(&f).contains("skills/tdd"));

    // 用任一范围的编号撤销，撤的都是整条。
    let k = kernel_for(&f, &projects);
    let undo = k.plan_rollback(&projects[1], applied.snapshots[0]).unwrap();
    k.apply(&undo).unwrap();
    assert!(dirs.iter().all(|d| c::is_symlink(d)));
    assert_eq!(adopted_file(&f), before);
}

#[test]
fn a_release_that_fails_midway_restores_every_scope_and_the_ledger() {
    let (f, dirs, projects) = adopted_everywhere("fr-release-fail");
    let before = adopted_file(&f);
    let k = kernel_for(&f, &projects);
    let plans = k.plan_release(None).unwrap();
    // 最后一个项目里写不进去。
    let locked = projects[1].join(".claude/skills");
    let mode = |mode: u32| {
        fs::set_permissions(&locked, fs::Permissions::from_mode(mode)).unwrap();
    };
    mode(0o555);
    let results: Vec<_> = plans.iter().map(|p| k.apply(p)).collect();
    mode(0o755);
    assert!(results.iter().any(Result::is_err));
    assert!(dirs.iter().all(|d| c::is_symlink(d)), "有范围没有还原");
    assert_eq!(adopted_file(&f), before);
}

#[test]
fn release_matches_ledger_paths_through_a_symlinked_parent() {
    let (f, dirs, projects) = adopted_everywhere("fr-release-alias");
    let alias = f.base.join("alias-home");
    symlink(&f.home, &alias).unwrap();
    let file = f.home.join(".fangcun/state/adopted.toml");
    let text = c::read(&file).replace(
        dirs[0].to_str().unwrap(),
        alias.join(".claude/skills/tdd").to_str().unwrap(),
    );
    c::write(&file, &text);
    let k = kernel_for(&f, &projects);
    for plan in k.plan_release(None).unwrap() {
        k.apply(&plan).unwrap();
    }
    assert!(
        !adopted_file(&f).contains("skills/tdd"),
        "{}",
        adopted_file(&f)
    );
}

// ───────────── a1-7、a1-9、a1-10 ─────────────

#[test]
fn a_vendored_skill_read_through_the_claude_link_counts_as_adopted() {
    let f = c::Fixture::new("fr-vendor-link");
    let root = f.project("demo", "\"claude-code\", \"codex\"", SyncMode::Vendor);
    let real = root.join(".agents/skills/foo");
    c::skill(&real, "foo", "body");
    fs::create_dir_all(root.join(".claude/skills")).unwrap();
    symlink("../../.agents/skills/foo", root.join(".claude/skills/foo")).unwrap();
    let k = f.kernel(&[&root]);
    k.apply(&k.plan_adopt("foo").unwrap()).unwrap();
    assert!(!c::is_symlink(&real), "拷入仓库保留实体");

    let k = f.kernel(&[&root]);
    let context = k
        .effective_context(&root, &ToolId::from(ToolId::CLAUDE_CODE))
        .unwrap();
    let item = context.items.iter().find(|i| i.name == "foo").unwrap();
    assert!(item.in_library, "{}", item.reason);
    assert_eq!(item.label, "来源未知");
}

fn server(version: &str) -> String {
    format!(
        "{{\"mcpServers\":{{\"github\":{{\"command\":\"npx\",\"args\":[\"@mcp/github@{version}\"]}}}}}}"
    )
}

#[test]
fn demoting_an_mcp_server_writes_the_current_global_config() {
    let f = c::Fixture::new("fr-demote-mcp");
    let root = f.project("demo", CLAUDE, SyncMode::Link);
    let config = f.home.join(".claude.json");
    c::write(&config, &server("1"));
    let k = f.kernel(&[&root]);
    k.apply(&k.plan_adopt("github").unwrap()).unwrap();
    c::write(&config, &server("2"));

    for asset in ["github", "git*"] {
        let k = f.kernel(&[&root]);
        let plan = k
            .plan_demote_global(&[asset.to_owned()], std::slice::from_ref(&root))
            .unwrap();
        k.apply(&plan).unwrap();
        let manifest = c::read(&root.join("fangcun.toml"));
        assert!(manifest.contains("@mcp/github@2"), "{manifest}");
        let latest = k.log(&Default::default()).unwrap()[0].id.clone();
        k.apply(&k.plan_rollback_record(&latest).unwrap()).unwrap();
    }
}

#[test]
fn deleting_a_project_keeps_the_findings_that_also_concern_the_global_layer() {
    let f = c::Fixture::new("fr-gone-project");
    let root = f.project("gone", CLAUDE, SyncMode::Link);
    c::write(&f.home.join(".claude.json"), "{ not json");
    c::write(&root.join(".mcp.json"), "{ not json");
    c::write(&root.join(".agents/rules/bad.md"), "no frontmatter\n");
    c::write(
        &f.home.join(".gemini/config/rules/bad.md"),
        "no frontmatter\n",
    );
    let k = f.kernel(&[&root]);
    let before = k.doctor().unwrap();
    let count = |report: &fangcun_core::scanner::CheckupReport, id: &str| {
        report
            .findings
            .iter()
            .find(|x| x.id == id)
            .map(|x| (x.locations.len(), x.projects.len(), x.title.clone()))
    };
    let unreadable = count(&before, "unreadable:files").unwrap();
    assert_eq!((unreadable.0, unreadable.1), (2, 1), "{unreadable:?}");
    let rules = count(&before, "invalid-rule:antigravity").unwrap();
    assert_eq!((rules.0, rules.1), (2, 1), "{rules:?}");

    fs::remove_dir_all(&root).unwrap();
    let after = k.doctor().unwrap();
    let unreadable = count(&after, "unreadable:files").expect("全局那份还读不出来");
    assert_eq!((unreadable.0, unreadable.1), (1, 0), "{unreadable:?}");
    assert!(unreadable.2.starts_with("1 个"), "{}", unreadable.2);
    let rules = count(&after, "invalid-rule:antigravity").expect("全局那份规则还是错的");
    assert_eq!((rules.0, rules.1), (1, 0), "{rules:?}");
    assert!(rules.2.starts_with("1 份"), "{}", rules.2);
}

// ───────────── b-2 至 b-7 ─────────────

#[test]
fn a_one_click_adopt_stays_listed_as_handled_and_can_be_undone() {
    let f = c::Fixture::new("fr-handled-link");
    let root = f.project("demo", CLAUDE, SyncMode::Link);
    for dir in [
        f.home.join(".claude/skills/tdd"),
        root.join(".claude/skills/tdd"),
    ] {
        c::skill(&dir, "tdd", "body");
    }
    c::write(
        &root.join(".mcp.json"),
        &format!(
            "{{\"mcpServers\":{{\"api\":{{\"command\":\"npx\",\"env\":{{\"API_TOKEN\":\"{FAKE}\"}}}}}}}}"
        ),
    );
    let k = f.kernel(&[&root]);
    let report = k.doctor().unwrap();
    let ids: Vec<String> = ["duplicate:tdd", "secret:"]
        .iter()
        .map(|prefix| {
            report
                .findings
                .iter()
                .find(|x| x.id.starts_with(prefix))
                .unwrap_or_else(|| panic!("没有 {prefix}"))
                .id
                .clone()
        })
        .collect();
    let records: Vec<String> = ids
        .iter()
        .map(|id| k.apply(&k.plan_finding(id).unwrap()).unwrap().record)
        .collect();

    let report = k.doctor().unwrap();
    assert_eq!(report.progress.handled, 2, "{:?}", report.progress);
    for (id, record) in ids.iter().zip(&records) {
        let finding = report
            .findings
            .iter()
            .find(|x| &x.id == id)
            .expect("消失了");
        assert_eq!(finding.status, FindingStatus::Resolved);
        assert_eq!(finding.record.as_ref(), Some(record));
        assert!(!finding.title.is_empty());
    }
    let pending: Vec<&str> = report
        .findings
        .iter()
        .filter(|x| x.status == FindingStatus::Pending)
        .map(|x| x.id.as_str())
        .collect();
    assert!(
        ids.iter().all(|id| !pending.contains(&id.as_str())),
        "{pending:?}"
    );
    assert_eq!(
        k.overview().unwrap().pending as usize,
        pending.len(),
        "{pending:?}"
    );

    // 撤销后回到待处理，不留重复的一条。
    k.apply(&k.plan_rollback_record(&records[0]).unwrap())
        .unwrap();
    let report = k.doctor().unwrap();
    let again: Vec<_> = report.findings.iter().filter(|x| x.id == ids[0]).collect();
    assert_eq!(again.len(), 1);
    assert_eq!(again[0].status, FindingStatus::Pending);
}

#[test]
fn findings_that_only_concern_projects_do_not_point_at_the_global_page() {
    let f = c::Fixture::new("fr-target");
    let one = f.project("one", CLAUDE, SyncMode::Link);
    let two = f.project("two", CLAUDE, SyncMode::Link);
    for root in [&one, &two] {
        c::write(&root.join(".agents/rules/bad.md"), "no frontmatter\n");
    }
    let k = f.kernel(&[&one, &two]);
    let report = k.doctor().unwrap();
    let finding = report
        .findings
        .iter()
        .find(|x| x.category == FindingCategory::InvalidRule)
        .unwrap();
    assert_eq!(finding.projects.len(), 2);
    assert_eq!(finding.target, Some(FindingTarget::Project));
}

#[test]
fn a_broken_lock_or_rule_link_is_reported_as_unreadable() {
    let f = c::Fixture::new("fr-unreadable");
    let root = f.project("demo", CLAUDE, SyncMode::Link);
    c::write(&f.home.join(".agents/.skill-lock.json"), "{ not json");
    fs::create_dir_all(root.join(".agents/rules")).unwrap();
    symlink("nowhere.md", root.join(".agents/rules/dangling.md")).unwrap();
    let denied = f.home.join(".gemini/config/rules");
    fs::create_dir_all(&denied).unwrap();
    let mode = |mode: u32| {
        fs::set_permissions(&denied, fs::Permissions::from_mode(mode)).unwrap();
    };
    mode(0o000);
    let report = f.kernel(&[&root]).doctor();
    mode(0o755);
    let report = report.unwrap();
    let paths: BTreeSet<String> = report
        .findings
        .iter()
        .find(|x| x.id == "unreadable:files")
        .expect("三处都读不出来")
        .locations
        .iter()
        .map(|l| l.path.clone())
        .collect();
    for wanted in [".skill-lock.json", "dangling.md", ".gemini/config/rules"] {
        assert!(
            paths.iter().any(|p| p.ends_with(wanted)),
            "{wanted}: {paths:?}"
        );
    }
}

#[test]
fn a_duplicate_title_counts_copies_and_forks_the_same_way() {
    let f = c::Fixture::new("fr-forked-title");
    let roots: Vec<PathBuf> = ["one", "two", "three"]
        .iter()
        .map(|n| f.project_dir(n))
        .collect();
    let copies = [
        f.home.join(".claude/skills/tdd"),
        roots[0].join(".claude/skills/tdd"),
        roots[1].join(".claude/skills/tdd"),
        roots[2].join(".claude/skills/tdd"),
    ];
    for (dir, body) in copies.iter().zip(["a", "a", "b", "c"]) {
        c::skill(dir, "tdd", body);
    }
    let adapters = fangcun_core::adapter::AdapterRegistry::builtin().unwrap();
    let scan = fangcun_core::scanner::scan(
        &adapters,
        &f.home,
        &fangcun_core::scanner::ScanOptions {
            project_roots: roots.clone(),
        },
    );
    // 三个项目里的那份是方寸同步写下的。
    let facts = fangcun_core::scanner::Facts {
        synced: copies[1..]
            .iter()
            .map(|d| d.canonicalize().unwrap())
            .collect(),
        ..Default::default()
    };
    let report = fangcun_core::scanner::diagnose(&scan, &facts);
    let finding = report
        .findings
        .iter()
        .find(|x| x.id == "duplicate:tdd")
        .unwrap();
    assert_eq!(finding.locations.len(), 4);
    assert_eq!(finding.title, "tdd 有 4 份副本，2 份内容已分化");
}

#[test]
fn codex_static_headers_are_reported_under_their_real_table() {
    let f = c::Fixture::new("fr-headers");
    let root = f.project("demo", "\"codex\"", SyncMode::Link);
    c::write(
        &root.join(".codex/config.toml"),
        &format!(
            "[mcp_servers.api]\nurl = \"https://example.com/mcp\"\n\n[mcp_servers.api.http_headers]\nAuthorization = \"Bearer {FAKE}\"\n"
        ),
    );
    let report = f.kernel(&[&root]).doctor().unwrap();
    let details: Vec<String> = report
        .findings
        .iter()
        .filter(|x| x.category == FindingCategory::Secret)
        .flat_map(|x| x.locations.iter())
        .map(|l| format!("{} {}", l.path, l.detail))
        .collect();
    assert!(
        details
            .iter()
            .any(|d| d.contains("http_headers.Authorization")),
        "{details:?}"
    );
    assert!(!format!("{report:?}").contains(FAKE));
}

#[test]
fn a_moved_local_skill_updates_the_locked_path() {
    let f = b::fixture("fr-moved");
    let k = b::kernel(&f);
    b::lock_and_sync(&k, &f.proj, &b::manifest("vendor", b::HARNESS));
    assert_eq!(b::lock(&f.proj).skills["harness"].path, "harness");
    fs::create_dir_all(f.mine.join("skills")).unwrap();
    fs::rename(f.mine.join("harness"), f.mine.join("skills/harness")).unwrap();
    let commit = b::commit_all(&f.mine, "move");

    k.apply(&k.plan_lock(&f.proj).unwrap()).unwrap();
    let locked = b::lock(&f.proj).skills["harness"].clone();
    assert_eq!(locked.path, "skills/harness");
    assert_eq!(locked.commit.as_deref(), Some(commit.as_str()));
}

#[test]
fn asking_for_an_mcp_by_a_pasted_key_does_not_echo_it() {
    let f = c::Fixture::new("fr-secret-mcp");
    let root = f.project("demo", CLAUDE, SyncMode::Link);
    let error = f
        .kernel(&[&root])
        .plan_add_kind(&root, FAKE, Some(AssetKind::Mcp))
        .unwrap_err()
        .to_string();
    assert!(!error.contains(FAKE), "回显了输入");
}

// ───────────── 接入：同名密钥值不同 ─────────────

/// 同一个引用名两处的值不同：说清是哪两处并挡住，不悄悄丢掉后一个。
#[test]
fn adopting_a_project_with_two_values_for_one_secret_says_where_and_blocks() {
    const ONE: &str = "sk-test-fake-value-number-one";
    const TWO: &str = "sk-test-fake-value-number-two";
    let server = |name: &str, value: &str| {
        format!("\"{name}\":{{\"command\":\"npx\",\"env\":{{\"GITHUB_TOKEN\":\"{value}\"}}}}")
    };
    let toml = |value: &str| {
        format!(
            "[mcp_servers.one]\ncommand = \"npx\"\n\n[mcp_servers.one.env]\nGITHUB_TOKEN = \"{value}\"\n"
        )
    };
    // 两个配置文件里的同名服务；同一个文件里两个变量共用一个引用名。
    let cases: [(&str, String, Option<String>, [&str; 2]); 2] = [
        (
            "two-files",
            format!("{{\"mcpServers\":{{{}}}}}", server("one", ONE)),
            Some(toml(TWO)),
            [".mcp.json", ".codex/config.toml"],
        ),
        (
            "one-file",
            // 服务 github 的 `TOKEN` 和 `GITHUB_TOKEN` 取的引用名都是 github-token。
            format!(
                "{{\"mcpServers\":{{\"github\":{{\"command\":\"npx\",\"env\":{{\"TOKEN\":\"{ONE}\",\"GITHUB_TOKEN\":\"{TWO}\"}}}}}}}}"
            ),
            None,
            ["github 的 TOKEN", "github 的 GITHUB_TOKEN"],
        ),
    ];
    for (case, mcp, codex, places) in cases {
        let f = c::Fixture::new(&format!("fr-infer-{case}"));
        let root = f.project_dir("demo");
        c::write(&root.join(".mcp.json"), &mcp);
        if let Some(codex) = &codex {
            c::write(&root.join(".codex/config.toml"), codex);
        }
        let k = f.kernel(&[&root]);
        let plan = k.plan_init(&root, true, Some(SyncMode::Link)).unwrap();
        assert!(plan.blocked, "{case}: {:?}", plan.notes);
        let note = plan
            .notes
            .iter()
            .find(|n| n.text.contains("值不同"))
            .unwrap_or_else(|| panic!("{case}: {:?}", plan.notes));
        assert_eq!(note.tone, fangcun_core::model::NoteTone::Danger);
        for place in places {
            assert!(note.text.contains(place), "{case}: {}", note.text);
        }
        let shown = format!("{:?}{}", plan.notes, plan.title);
        assert!(
            !shown.contains(ONE) && !shown.contains(TWO),
            "{case}: 打印了值"
        );
        assert!(matches!(k.apply(&plan), Err(Error::Blocked(_))), "{case}");
        assert!(!root.join("fangcun.toml").exists(), "{case}");
    }

    // 两处的值一样时照常接入。
    let f = c::Fixture::new("fr-infer-same");
    let root = f.project_dir("demo");
    c::write(
        &root.join(".mcp.json"),
        &format!("{{\"mcpServers\":{{{}}}}}", server("one", ONE)),
    );
    c::write(&root.join(".codex/config.toml"), &toml(ONE));
    let plan = f
        .kernel(&[&root])
        .plan_init(&root, true, Some(SyncMode::Link))
        .unwrap();
    assert!(!plan.blocked, "{:?}", plan.notes);
}
