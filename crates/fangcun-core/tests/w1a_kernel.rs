//! 回滚编号、全局层回滚、自动登记、frozen、坏数据、缺失项目、权限失败。
//! 全部经公开接口，用临时目录和内存密钥库。

use std::collections::BTreeMap;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use fangcun_core::Error;
use fangcun_core::journal::{RecordFilter, RecordKind};
use fangcun_core::kernel::{Access, Kernel};
use fangcun_core::model::SnapshotId;
use fangcun_core::paths::FangcunHome;
use fangcun_core::secrets::MemoryStore;

struct Fixture {
    base: PathBuf,
    user_home: PathBuf,
    proj: PathBuf,
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.base);
    }
}

fn write(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

fn register(f: &Fixture, roots: &[&Path]) {
    let text: String = roots
        .iter()
        .map(|r| {
            format!(
                "[[project]]\npath = \"{}\"\nregistered = \"2026-12-01T00:00:00Z\"\n",
                r.display()
            )
        })
        .collect();
    write(&f.user_home.join(".fangcun/projects.toml"), &text);
}

fn fixture(name: &str) -> Fixture {
    let base = std::env::temp_dir().join(format!("fangcun-w1ak-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&base);
    fs::create_dir_all(&base).unwrap();
    let base = base.canonicalize().unwrap();
    let user_home = base.join("home");
    let proj = user_home.join("proj");
    fs::create_dir_all(proj.join(".git")).unwrap();
    fs::create_dir_all(user_home.join(".fangcun")).unwrap();
    Fixture {
        base,
        user_home,
        proj,
    }
}

fn home_of(f: &Fixture) -> FangcunHome {
    FangcunHome::at(f.user_home.join(".fangcun"))
}

fn kernel(f: &Fixture) -> Kernel {
    Kernel::with_home(home_of(f), Access::ReadWrite)
        .unwrap()
        .with_user_home(&f.user_home)
        .with_project(&f.proj)
        .with_secret_store(Arc::new(MemoryStore::default()))
}

fn open_configured(f: &Fixture) -> Kernel {
    Kernel::open_home_configured(home_of(f), false)
        .unwrap()
        .with_user_home(&f.user_home)
        .with_secret_store(Arc::new(MemoryStore::default()))
}

fn tree(root: &Path) -> BTreeMap<PathBuf, String> {
    fn walk(root: &Path, dir: &Path, out: &mut BTreeMap<PathBuf, String>) {
        for entry in fs::read_dir(dir).unwrap().flatten() {
            let path = entry.path();
            if path.file_name().is_some_and(|n| n == ".fangcun") {
                continue;
            }
            let rel = path.strip_prefix(root).unwrap().to_path_buf();
            let meta = fs::symlink_metadata(&path).unwrap();
            if meta.file_type().is_symlink() {
                out.insert(rel, format!("link {:?}", fs::read_link(&path).unwrap()));
            } else if meta.is_dir() {
                out.insert(rel, "dir".to_owned());
                walk(root, &path, out);
            } else {
                out.insert(rel, format!("file {:?}", fs::read(&path).unwrap()));
            }
        }
    }
    let mut out = BTreeMap::new();
    walk(root, root, &mut out);
    out
}

fn mcp_manifest(names: &[&str]) -> String {
    let mut text = "[project]\ntargets = [\"claude-code\"]\nmode = \"link\"\n".to_owned();
    for name in names {
        text.push_str(&format!("\n[mcp.{name}]\ncommand = \"{name}\"\n"));
    }
    text
}

fn lock_and_sync(kernel: &Kernel, root: &Path) {
    let plan = kernel.plan_lock(root).unwrap();
    if !plan.changes.is_empty() {
        kernel.apply(&plan).unwrap();
    }
    let plan = kernel.plan_sync(root).unwrap();
    kernel.apply(&plan).unwrap();
}

fn not_found(result: fangcun_core::Result<fangcun_core::materializer::ChangePlan>) -> String {
    match result {
        Err(e @ Error::NotFound(_)) => e.to_string(),
        other => panic!("{other:?}"),
    }
}

// ───── C-05：编号 ─────

#[test]
fn rollback_n_undoes_the_record_that_left_snapshot_n() {
    let f = fixture("number");
    register(&f, &[&f.proj]);
    write(&f.proj.join("fangcun.toml"), &mcp_manifest(&["a"]));
    let kernel = kernel(&f);
    lock_and_sync(&kernel, &f.proj);
    write(&f.proj.join("fangcun.toml"), &mcp_manifest(&["a", "b"]));
    let before_last = {
        let plan = kernel.plan_lock(&f.proj).unwrap();
        kernel.apply(&plan).unwrap();
        fs::read_to_string(f.proj.join(".mcp.json")).unwrap()
    };
    let plan = kernel.plan_sync(&f.proj).unwrap();
    let applied = kernel.apply(&plan).unwrap();
    let last = *applied.snapshots.first().unwrap();
    assert_eq!(last, SnapshotId(4));

    let undone = kernel
        .log(&RecordFilter::default())
        .unwrap()
        .into_iter()
        .find(|r| r.id == applied.record)
        .unwrap();
    let plan = kernel.plan_rollback(&f.proj, last).unwrap();
    assert!(plan.title.contains("快照 #4"), "{}", plan.title);
    assert!(plan.title.contains(&undone.title), "{}", plan.title);
    let rollback = kernel.apply(&plan).unwrap();
    assert_eq!(
        fs::read_to_string(f.proj.join(".mcp.json")).unwrap(),
        before_last
    );
    let record = kernel
        .log(&RecordFilter::default())
        .unwrap()
        .into_iter()
        .find(|r| r.id == rollback.record)
        .unwrap();
    assert_eq!(record.kind, RecordKind::Rollback);
    assert_eq!(record.command.as_deref(), Some("fangcun rollback 4"));
}

#[test]
fn a_missing_snapshot_number_says_what_exists() {
    let f = fixture("missing-number");
    register(&f, &[&f.proj]);
    write(&f.proj.join("fangcun.toml"), &mcp_manifest(&["a"]));
    write(&f.user_home.join(".claude/skills/gamma/SKILL.md"), "g\n");
    let kernel = kernel(&f);

    let empty = not_found(kernel.plan_rollback_global(SnapshotId(7)));
    assert!(empty.contains("全局层还没有快照"), "{empty}");

    lock_and_sync(&kernel, &f.proj);
    let message = not_found(kernel.plan_rollback(&f.proj, SnapshotId(999)));
    assert!(message.contains("#999"), "{message}");
    assert!(message.contains("最新的快照是 #2"), "{message}");

    let plan = kernel.plan_adopt_with_scope("gamma", true).unwrap();
    kernel.apply(&plan).unwrap();
    let message = not_found(kernel.plan_rollback_global(SnapshotId(2)));
    assert!(message.contains("全局层现在最新的快照是 #1"), "{message}");
    assert!(message.contains("proj"), "同号快照在项目里：{message}");
}

// ───── C-04：全局层 ─────

#[test]
fn global_writes_can_be_rolled_back_by_number() {
    let f = fixture("global");
    write(&f.user_home.join(".claude/skills/gamma/SKILL.md"), "g\n");
    let kernel = kernel(&f);
    let before = tree(&f.user_home);
    let plan = kernel.plan_adopt_with_scope("gamma", true).unwrap();
    let applied = kernel.apply(&plan).unwrap();
    assert_ne!(tree(&f.user_home), before);

    let plan = kernel.plan_rollback_global(applied.snapshots[0]).unwrap();
    assert!(!plan.blocked, "{:?}", plan.notes);
    assert!(plan.title.contains("快照 #1"), "{}", plan.title);
    kernel.apply(&plan).unwrap();
    assert_eq!(tree(&f.user_home), before);
}

// ───── C-18：涉及全局的收录，撤销可以再撤销 ─────

fn adopted_both_layers(name: &str) -> (Fixture, Kernel, String) {
    let f = fixture(name);
    register(&f, &[&f.proj]);
    for dir in [&f.user_home, &f.proj] {
        write(&dir.join(".claude/skills/alpha/SKILL.md"), "a\n");
    }
    let kernel = kernel(&f);
    let plan = kernel.plan_adopt("alpha").unwrap();
    let adopted = kernel.apply(&plan).unwrap().record;
    (f, kernel, adopted)
}

fn undo(kernel: &Kernel, record: &str) -> String {
    let plan = kernel.plan_rollback_record(record).unwrap();
    assert!(!plan.blocked, "{:?}", plan.notes);
    kernel.apply(&plan).unwrap().record
}

#[test]
fn undoing_the_rollback_of_a_global_adopt_works_repeatedly() {
    let (f, kernel, adopted) = adopted_both_layers("redo");
    let after_adopt = tree(&f.user_home);
    let first = undo(&kernel, &adopted);
    let restored = tree(&f.user_home);
    assert!(
        fs::symlink_metadata(f.user_home.join(".claude/skills/alpha"))
            .unwrap()
            .is_dir()
    );
    let second = undo(&kernel, &first);
    assert_eq!(tree(&f.user_home), after_adopt);
    let third = undo(&kernel, &second);
    assert_eq!(tree(&f.user_home), restored);
    undo(&kernel, &third);
    assert_eq!(tree(&f.user_home), after_adopt);
}

#[test]
fn user_changes_after_a_rollback_still_block_or_survive() {
    let (f, kernel, adopted) = adopted_both_layers("redo-user");
    let rollback = undo(&kernel, &adopted);
    let global = f.user_home.join(".claude/skills/alpha");

    write(&global.join("mine.md"), "keep\n");
    let plan = kernel.plan_rollback_record(&rollback).unwrap();
    assert!(plan.blocked);
    assert!(
        plan.notes.iter().any(|n| n.text.contains("mine.md")),
        "{:?}",
        plan.notes
    );
    fs::remove_file(global.join("mine.md")).unwrap();

    write(&global.join("SKILL.md"), "edited\n");
    let plan = kernel.plan_rollback_record(&rollback).unwrap();
    assert!(plan.blocked, "改过的文件仍要挡住");
    assert_eq!(
        fs::read_to_string(global.join("SKILL.md")).unwrap(),
        "edited\n"
    );
}

// ───── C-01、C-16：新机器 ─────

/// 一台机器上登记并同步好一个带本地来源 skill 的项目，再把提交的两个文件拷到另一台机器。
fn second_machine(name: &str, with_source: bool) -> Fixture {
    let first = fixture(&format!("{name}-first"));
    let manifest = "[project]\ntargets = [\"claude-code\"]\nmode = \"link\"\n\n[skills]\ntdd = { source = \"local:mine\" }\n";
    write(&first.proj.join("fangcun.toml"), manifest);
    let repo = first.user_home.join("my-skills");
    write(&repo.join("tdd/SKILL.md"), "---\nname: tdd\n---\nv1\n");
    register(&first, &[&first.proj]);
    write(
        &first.user_home.join(".fangcun/sources.toml"),
        &format!("[local]\nmine = \"{}\"\n", repo.display()),
    );
    lock_and_sync(&kernel(&first), &first.proj);

    let second = fixture(&format!("{name}-second"));
    for file in ["fangcun.toml", "fangcun.lock"] {
        fs::copy(first.proj.join(file), second.proj.join(file)).unwrap();
    }
    if with_source {
        let repo = second.user_home.join("my-skills");
        write(&repo.join("tdd/SKILL.md"), "---\nname: tdd\n---\nv1\n");
        write(
            &second.user_home.join(".fangcun/sources.toml"),
            &format!("[local]\nmine = \"{}\"\n", repo.display()),
        );
    }
    second
}

#[test]
fn a_cloned_project_is_registered_on_first_use() {
    let f = second_machine("auto", true);
    let kernel = kernel(&f);
    kernel.verify_frozen(&f.proj).unwrap();
    let registry = fs::read_to_string(home_of(&f).projects_file()).unwrap();
    assert!(
        registry.contains(&f.proj.display().to_string()),
        "{registry}"
    );
    let plan = kernel.plan_sync(&f.proj).unwrap();
    kernel.apply(&plan).unwrap();
    assert!(f.proj.join(".agents/skills/tdd/SKILL.md").is_file());
    kernel.verify_frozen(&f.proj).unwrap();
}

#[test]
fn read_only_checks_an_unregistered_clone_without_registering() {
    let f = second_machine("readonly", true);
    let kernel = Kernel::with_home(home_of(&f), Access::ReadOnly)
        .unwrap()
        .with_user_home(&f.user_home)
        .with_secret_store(Arc::new(MemoryStore::default()));
    kernel.verify_frozen(&f.proj).unwrap();
    assert!(!home_of(&f).projects_file().exists());
    assert!(matches!(kernel.plan_sync(&f.proj), Err(Error::ReadOnly(_))));
}

#[test]
fn a_directory_without_a_manifest_or_one_that_was_unregistered_is_not_registered() {
    let f = fixture("nomanifest");
    let kernel_ = kernel(&f);
    let error = kernel_.plan_sync(&f.proj).unwrap_err().to_string();
    assert!(error.contains("还没接入"), "{error}");
    assert!(!home_of(&f).projects_file().exists());

    write(&f.proj.join("fangcun.toml"), &mcp_manifest(&["a"]));
    write(
        &home_of(&f).projects_file(),
        &format!(
            "[[ignored]]\npath = \"{}\"\nignored = \"2026-12-01T00:00:00Z\"\n",
            f.proj.display()
        ),
    );
    let error = kernel_.plan_lock(&f.proj).unwrap_err().to_string();
    assert!(error.contains("还没接入"), "{error}");
}

#[test]
fn frozen_fails_when_a_locked_item_cannot_be_restored() {
    let f = second_machine("nosource", false);
    let kernel = kernel(&f);
    let before = tree(&f.proj);
    let error = kernel.verify_frozen(&f.proj).unwrap_err();
    assert_eq!(error.code(), "frozen", "{error}");
    assert!(error.to_string().contains("tdd"), "{error}");
    assert!(error.to_string().contains("本机没有来源 mine"), "{error}");
    assert_eq!(tree(&f.proj), before);
    // 非 frozen 的同步照旧出计划，只提示没同步的项。
    let plan = kernel.plan_sync(&f.proj).unwrap();
    assert!(plan.notes.iter().any(|n| n.text.contains("没有同步这一项")));
}

#[test]
fn frozen_fails_and_says_why_when_an_edited_vendor_copy_is_kept() {
    let f = fixture("vendordrift");
    register(&f, &[&f.proj]);
    write(
        &f.proj.join("fangcun.toml"),
        "[project]\ntargets = [\"claude-code\"]\nmode = \"vendor\"\n\n[skills]\ntdd = { source = \"local:mine\" }\n",
    );
    let repo = f.user_home.join("my-skills");
    write(&repo.join("tdd/SKILL.md"), "---\nname: tdd\n---\nv1\n");
    write(
        &f.user_home.join(".fangcun/sources.toml"),
        &format!("[local]\nmine = \"{}\"\n", repo.display()),
    );
    let kernel = kernel(&f);
    lock_and_sync(&kernel, &f.proj);
    kernel.verify_frozen(&f.proj).unwrap();

    let copy = f.proj.join(".agents/skills/tdd/SKILL.md");
    write(&copy, "edited\n");
    let error = kernel.verify_frozen(&f.proj).unwrap_err();
    assert_eq!(error.code(), "frozen", "{error}");
    assert!(error.to_string().contains("本地修改"), "{error}");
    assert_eq!(fs::read_to_string(&copy).unwrap(), "edited\n");
}

#[test]
fn frozen_fails_when_the_instruction_source_is_gone() {
    let f = fixture("nocanonical");
    register(&f, &[&f.proj]);
    write(
        &f.proj.join("fangcun.toml"),
        "[project]\ntargets = [\"claude-code\"]\nmode = \"link\"\n\n[instructions]\ncanonical = \"AGENTS.md\"\n",
    );
    write(&f.proj.join("AGENTS.md"), "# r\n");
    let kernel = kernel(&f);
    lock_and_sync(&kernel, &f.proj);
    kernel.verify_frozen(&f.proj).unwrap();
    fs::remove_file(f.proj.join("AGENTS.md")).unwrap();
    let error = kernel.verify_frozen(&f.proj).unwrap_err();
    assert_eq!(error.code(), "frozen", "{error}");
    assert!(error.to_string().contains("AGENTS.md"), "{error}");
}

// ───── 坏数据 ─────

#[test]
fn a_broken_journal_line_is_skipped_and_counted() {
    let f = fixture("journal");
    register(&f, &[&f.proj]);
    write(&f.proj.join("fangcun.toml"), &mcp_manifest(&["a"]));
    lock_and_sync(&kernel(&f), &f.proj);
    let file = home_of(&f).journal_dir().join("records.jsonl");
    let good = fs::read(&file).unwrap();
    // 只数写入记录：体检记录什么时候记和这里无关。
    let writes = RecordFilter {
        kind: Some(RecordKind::Sync),
        project: None,
    };
    let count = kernel(&f).log(&writes).unwrap().len();

    let mut bytes = b"{not json}\n".to_vec();
    bytes.extend_from_slice(&good);
    // 写到一半中断：没有换行，还从一个汉字中间断开。
    bytes.extend_from_slice(b"{\"id\":\"half\",\"title\":\"\xe5\x90");
    fs::write(&file, bytes).unwrap();

    let kernel_ = kernel(&f);
    assert_eq!(kernel_.log(&writes).unwrap().len(), count);
    assert_eq!(kernel_.journal_skipped_lines().unwrap(), 2);

    write(&f.proj.join("fangcun.toml"), &mcp_manifest(&["a", "b"]));
    lock_and_sync(&kernel_, &f.proj);
    for reader in [&kernel_, &kernel(&f)] {
        assert_eq!(
            reader.log(&writes).unwrap().len(),
            count + 2,
            "半行之后追加的记录要完整"
        );
        assert_eq!(reader.journal_skipped_lines().unwrap(), 2);
    }
}

#[test]
fn a_broken_settings_file_opens_read_only_and_is_never_overwritten() {
    let f = fixture("settings");
    let file = home_of(&f).settings_file();
    let broken = "read-only = false\nsnapshot-days = \"private-value\"\n";
    write(&file, broken);
    let kernel = open_configured(&f);
    assert_eq!(kernel.access(), Access::ReadOnly);
    let issue = kernel.settings_issue().unwrap().to_string();
    assert!(issue.contains("settings.toml"), "{issue}");
    assert!(issue.contains("第 2 行"), "{issue}");
    assert!(!issue.contains("private-value"), "{issue}");
    let form = fangcun_core::settings::SettingsForm {
        read_only: false,
        snapshot_days: 30,
        snapshot_keep: 20,
        notify_drift: false,
    };
    let error = kernel.save_settings(&form).unwrap_err().to_string();
    assert!(!error.contains("private-value"), "{error}");
    assert_eq!(fs::read_to_string(&file).unwrap(), broken);
    let error = kernel.settings().unwrap_err().to_string();
    assert!(!error.contains("private-value"), "{error}");

    // 改好以后照常打开、照常保存。
    write(&file, "read-only = false\n");
    let kernel = open_configured(&f);
    assert_eq!(kernel.access(), Access::ReadWrite);
    assert!(kernel.settings_issue().is_none());
    kernel.save_settings(&form).unwrap();
}

// ───── K-19：目录没了的项目 ─────

#[test]
fn a_registered_project_whose_directory_is_gone_is_marked_and_can_be_removed() {
    let f = fixture("gone");
    let gone = f.user_home.join("gone");
    fs::create_dir_all(gone.join(".git")).unwrap();
    register(&f, &[&f.proj, &gone]);
    let kernel = kernel(&f);
    assert_eq!(kernel.overview().unwrap().projects, 2);
    fs::remove_dir_all(&gone).unwrap();

    let listed = kernel.projects().unwrap();
    let missing = listed
        .iter()
        .find(|p| p.name == "gone")
        .expect("仍在列表里");
    assert!(missing.missing);
    assert_eq!(missing.state, None);
    assert_eq!(missing.pending, 0);
    assert!(!listed.iter().find(|p| p.name == "proj").unwrap().missing);
    assert_eq!(kernel.overview().unwrap().projects, 1);

    let plan = kernel.plan_unregister_project(&gone).unwrap();
    kernel.apply(&plan).unwrap();
    assert!(!kernel.projects().unwrap().iter().any(|p| p.name == "gone"));
    assert!(!gone.exists(), "取消接入不把目录建回来");
}

// ───── C-19：权限失败 ─────

#[test]
fn a_permission_failure_says_the_disk_is_unchanged() {
    let f = fixture("perm");
    register(&f, &[&f.proj]);
    write(&f.proj.join("fangcun.toml"), &mcp_manifest(&["a"]));
    let kernel = kernel(&f);
    lock_and_sync(&kernel, &f.proj);
    write(&f.proj.join("fangcun.toml"), &mcp_manifest(&["a", "b"]));
    let plan = kernel.plan_lock(&f.proj).unwrap();
    kernel.apply(&plan).unwrap();
    let plan = kernel.plan_sync(&f.proj).unwrap();
    let before = tree(&f.proj);

    fs::set_permissions(&f.proj, fs::Permissions::from_mode(0o555)).unwrap();
    let outcome = kernel.apply(&plan);
    fs::set_permissions(&f.proj, fs::Permissions::from_mode(0o755)).unwrap();

    let error = outcome.unwrap_err();
    assert_eq!(error.code(), "io", "{error}");
    let message = error.to_string();
    assert!(message.contains("磁盘没有变化"), "{message}");
    assert!(!message.contains("部分回退"), "{message}");
    assert_eq!(tree(&f.proj), before);
}

/// 全新机器：`~/.fangcun` 还不存在时，第一次登记就要成功，并且能回滚。
#[test]
fn the_first_write_on_a_fresh_machine_succeeds() {
    let f = fixture("fresh");
    fs::remove_dir_all(f.user_home.join(".fangcun")).unwrap();
    write(&f.proj.join("AGENTS.md"), "# 规则\n");
    // 命令行来源：顺带的扫描不记体检。桌面应用会先记一条，那时目录已经在了。
    let k = kernel(&f).with_origin(fangcun_core::journal::Trigger::Cli);
    let plan = k.plan_init(&f.proj, true, None).unwrap();
    let own: Vec<_> = fs::read_dir(f.user_home.join(".fangcun"))
        .map(|d| d.flatten().map(|e| e.file_name()).collect())
        .unwrap_or_default();
    assert!(own.is_empty(), "预览阶段写了 {own:?}");
    k.apply(&plan).unwrap();
    assert!(f.proj.join("fangcun.toml").is_file());
    k.apply(&k.plan_rollback(&f.proj, SnapshotId(1)).unwrap())
        .unwrap();
    assert!(!f.proj.join("fangcun.toml").exists());
}
