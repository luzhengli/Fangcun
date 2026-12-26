//! 审查修复 FIX-WRITE：会丢用户数据的写入路径。假密钥只用来比对，断言失败时不打印内容。

mod w1b_common;
mod w1c_common;

use std::fs;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::Path;

use fangcun_core::Error;
use fangcun_core::global::GlobalItemRef;
use fangcun_core::kernel::GlobalRemoveScope;
use fangcun_core::library::Library;
use fangcun_core::materializer::ChangePlan;
use fangcun_core::materializer::drift::DriftChoice;
use fangcun_core::model::{NoteTone, SyncMode};
use fangcun_core::secrets::SecretStore as _;
use w1b_common as b;
use w1c_common as c;

// ───────────── a1-2：同名密钥在两个工具里值不同 ─────────────

const ONE: &str = "ghp_fixwrite_one_0123456789abcdef";
const TWO: &str = "ghp_fixwrite_two_0123456789abcdef";

fn two_tools(f: &c::Fixture, claude: &str, codex: &str) {
    c::write(
        &f.home.join(".claude.json"),
        &format!(r#"{{ "mcpServers": {{ "github": {claude} }} }}"#),
    );
    c::write(&f.home.join(".codex/config.toml"), codex);
}

fn items(names: &[&str]) -> Vec<GlobalItemRef> {
    names
        .iter()
        .map(|n| GlobalItemRef {
            kind: None,
            name: (*n).to_owned(),
        })
        .collect()
}

fn assert_blocked_for_mismatch(f: &c::Fixture, plan: &ChangePlan, secrets: &[&str]) {
    assert!(plan.blocked, "两处值不同应阻止：{:?}", plan.notes);
    assert!(
        plan.notes
            .iter()
            .any(|n| n.tone == NoteTone::Danger && n.text.contains("改成一致")),
        "{:?}",
        plan.notes
    );
    let shown = serde_json::to_string(plan).unwrap();
    for secret in secrets {
        assert!(!shown.contains(secret), "计划里出现了假密钥");
    }
    let claude = c::read(&f.home.join(".claude.json"));
    let codex = c::read(&f.home.join(".codex/config.toml"));
    let kernel = f.kernel(&[]);
    assert!(kernel.apply(plan).is_err());
    assert!(c::read(&f.home.join(".claude.json")) == claude);
    assert!(c::read(&f.home.join(".codex/config.toml")) == codex);
}

#[test]
fn differing_values_of_one_secret_block_removing_from_global() {
    let f = c::Fixture::new("fw-a1-2-env");
    two_tools(
        &f,
        &format!(r#"{{ "command": "npx", "env": {{ "GITHUB_TOKEN": "{ONE}" }} }}"#),
        &format!(
            "[mcp_servers.github]\ncommand = \"npx\"\n\n[mcp_servers.github.env]\nGITHUB_TOKEN = \"{TWO}\"\n"
        ),
    );
    let kernel = f.kernel(&[]);
    // 一步完成的收录并移出。
    let plan = kernel
        .plan_adopt_and_remove_global(GlobalRemoveScope::AllFullTools, &items(&["github"]))
        .unwrap();
    assert_blocked_for_mismatch(&f, &plan, &[ONE, TWO]);
    // 先收录再移出也一样。
    let adopt = kernel.plan_adopt("github").unwrap();
    kernel.apply(&adopt).unwrap();
    let plan = kernel
        .plan_remove_global(None, &items(&["github"]))
        .unwrap();
    assert_blocked_for_mismatch(&f, &plan, &[ONE, TWO]);
    assert!(f.store.names().unwrap().is_empty());
}

#[test]
fn two_variables_with_one_reference_name_and_different_values_block_too() {
    let f = c::Fixture::new("fw-a1-2-slug");
    c::write(
        &f.home.join(".claude.json"),
        &format!(
            r#"{{ "mcpServers": {{ "github": {{ "command": "npx", "env": {{ "API_TOKEN": "{ONE}", "api_token": "{TWO}" }} }} }} }}"#
        ),
    );
    let kernel = f.kernel(&[]);
    let plan = kernel
        .plan_adopt_and_remove_global(GlobalRemoveScope::AllFullTools, &items(&["github"]))
        .unwrap();
    assert!(plan.blocked, "{:?}", plan.notes);
}

// ───────────── a2-1：写回源仓库只动提交里改的文件 ─────────────

fn mode_of(path: &Path) -> u32 {
    fs::metadata(path).unwrap().permissions().mode() & 0o777
}

/// 源仓库里有被忽略的本地文件、指向目录外的软链、指向目录内的软链。锁定并同步后再放忽略文件。
fn guarded(name: &str) -> (b::Fixture, fangcun_core::Kernel) {
    let f = b::fixture(name);
    b::write(&f.mine.join(".gitignore"), "*.local\n");
    b::write(&f.mine.join("shared.md"), "shared\n");
    symlink("../shared.md", f.mine.join("harness/out.md")).unwrap();
    symlink("docs/ref.md", f.mine.join("harness/alias.md")).unwrap();
    b::commit_all(&f.mine, "links");
    let k = b::kernel(&f);
    b::lock_and_sync(&k, &f.proj, &b::manifest("vendor", b::HARNESS));
    b::write(&f.mine.join("harness/env.local"), "mine only\n");
    (f, k)
}

fn head_files(f: &b::Fixture) -> Vec<String> {
    b::git(&f.mine, &["show", "--name-status", "--format=", "HEAD"])
        .lines()
        .map(str::to_owned)
        .collect()
}

#[test]
fn promote_leaves_ignored_files_and_symlinks_in_the_source_alone() {
    let (f, k) = guarded("fw-a2-1-keep");
    let skill = f.proj.join(".agents/skills/harness");
    b::write(
        &skill.join("SKILL.md"),
        &format!("{}agent line\n", b::SKILL),
    );
    // 只改权限的脚本：提交和源仓库工作区要一起改。
    fs::set_permissions(
        skill.join("scripts/run.sh"),
        fs::Permissions::from_mode(0o644),
    )
    .unwrap();

    let plan = k
        .plan_drift(&f.proj, "harness", DriftChoice::Promote)
        .unwrap();
    assert!(!plan.blocked, "{:?}", plan.notes);
    b::apply_exactly(&f, &k, &plan);

    assert_eq!(b::read(&f.mine.join("harness/env.local")), "mine only\n");
    for link in ["harness/out.md", "harness/alias.md"] {
        assert!(
            fs::symlink_metadata(f.mine.join(link))
                .unwrap()
                .file_type()
                .is_symlink(),
            "{link} 应还是软链"
        );
    }
    assert_eq!(mode_of(&f.mine.join("harness/scripts/run.sh")) & 0o111, 0);
    assert_eq!(
        head_files(&f),
        ["M\tharness/SKILL.md", "M\tharness/scripts/run.sh"]
    );
    assert_eq!(b::git(&f.mine, &["status", "--porcelain"]), "");
}

#[test]
fn promote_does_not_commit_an_ignored_file_that_came_with_the_copy() {
    let f = b::fixture("fw-a2-1-ignored");
    b::write(&f.mine.join(".gitignore"), "*.local\n");
    b::commit_all(&f.mine, "ignore");
    b::write(&f.mine.join("harness/env.local"), "mine only\n");
    let k = b::kernel(&f);
    b::lock_and_sync(&k, &f.proj, &b::manifest("vendor", b::HARNESS));
    let skill = f.proj.join(".agents/skills/harness");
    assert!(skill.join("env.local").is_file());
    b::write(&skill.join("env.local"), "changed in project\n");
    b::write(
        &skill.join("SKILL.md"),
        &format!("{}agent line\n", b::SKILL),
    );

    let plan = k
        .plan_drift(&f.proj, "harness", DriftChoice::Promote)
        .unwrap();
    assert!(!plan.blocked, "{:?}", plan.notes);
    assert!(
        plan.notes
            .iter()
            .any(|n| n.tone == NoteTone::Warning && n.text.contains("env.local")),
        "{:?}",
        plan.notes
    );
    k.apply(&plan).unwrap();
    assert_eq!(b::read(&f.mine.join("harness/env.local")), "mine only\n");
    assert_eq!(head_files(&f), ["M\tharness/SKILL.md"]);
    assert_eq!(b::read(&skill.join("env.local")), "changed in project\n");
}

#[test]
fn promote_is_refused_when_the_edit_is_on_a_symlink_in_the_source() {
    for (name, link) in [("fw-a2-1-in", "alias.md"), ("fw-a2-1-out", "out.md")] {
        let (f, k) = guarded(name);
        let skill = f.proj.join(".agents/skills/harness");
        b::write(
            &skill.join("SKILL.md"),
            &format!("{}agent line\n", b::SKILL),
        );
        b::write(&skill.join(link), "edited through the copy\n");
        let head = b::git(&f.mine, &["rev-parse", "HEAD"]);
        let existing = b::objects(&f);
        let before = b::tree(&f, &existing);

        let error = k
            .plan_drift(&f.proj, "harness", DriftChoice::Promote)
            .unwrap_err();
        assert!(matches!(error, Error::Blocked(_)), "{error:?}");
        assert!(error.to_string().contains(link), "{error}");
        assert_eq!(b::tree(&f, &existing), before);
        assert_eq!(b::git(&f.mine, &["rev-parse", "HEAD"]), head);
    }
}

#[test]
fn promote_of_a_symlink_target_keeps_the_link() {
    let (f, k) = guarded("fw-a2-1-target");
    let skill = f.proj.join(".agents/skills/harness");
    b::write(&skill.join("docs/ref.md"), "new ref\n");
    let plan = k
        .plan_drift(&f.proj, "harness", DriftChoice::Promote)
        .unwrap();
    b::apply_exactly(&f, &k, &plan);
    assert_eq!(head_files(&f), ["M\tharness/docs/ref.md"]);
    assert_eq!(
        fs::read_link(f.mine.join("harness/alias.md")).unwrap(),
        Path::new("docs/ref.md")
    );
}

#[test]
fn promote_can_swap_a_file_and_a_directory() {
    let f = b::fixture("fw-a2-1-swap");
    let k = b::kernel(&f);
    b::lock_and_sync(&k, &f.proj, &b::manifest("vendor", b::HARNESS));
    let skill = f.proj.join(".agents/skills/harness");
    fs::remove_dir_all(skill.join("docs")).unwrap();
    b::write(&skill.join("docs"), "now a file\n");
    fs::remove_file(skill.join("scripts/run.sh")).unwrap();
    fs::remove_dir(skill.join("scripts")).unwrap();
    b::write(&skill.join("scripts"), "also a file\n");
    let plan = k
        .plan_drift(&f.proj, "harness", DriftChoice::Promote)
        .unwrap();
    b::apply_exactly(&f, &k, &plan);
    assert_eq!(b::read(&f.mine.join("harness/docs")), "now a file\n");
    assert_eq!(b::git(&f.mine, &["status", "--porcelain"]), "");

    // 反过来：文件换成目录。
    fs::remove_file(skill.join("docs")).unwrap();
    b::write(&skill.join("docs/deep/ref.md"), "back\n");
    let plan = k
        .plan_drift(&f.proj, "harness", DriftChoice::Promote)
        .unwrap();
    b::apply_exactly(&f, &k, &plan);
    assert_eq!(b::read(&f.mine.join("harness/docs/deep/ref.md")), "back\n");
    assert_eq!(b::git(&f.mine, &["status", "--porcelain"]), "");
}

#[test]
fn discard_restores_the_executable_bit() {
    let f = b::fixture("fw-a2-1-discard-mode");
    let k = b::kernel(&f);
    b::lock_and_sync(&k, &f.proj, &b::manifest("vendor", b::HARNESS));
    let skill = f.proj.join(".agents/skills/harness");
    b::write(
        &skill.join("SKILL.md"),
        &format!("{}agent line\n", b::SKILL),
    );
    fs::set_permissions(
        skill.join("scripts/run.sh"),
        fs::Permissions::from_mode(0o644),
    )
    .unwrap();
    let plan = k
        .plan_drift(&f.proj, "harness", DriftChoice::Discard)
        .unwrap();
    b::apply_exactly(&f, &k, &plan);
    assert_ne!(mode_of(&skill.join("scripts/run.sh")) & 0o111, 0);
}

// ───────────── a2-2：软链子目录换成实体目录 ─────────────

#[test]
fn replacing_a_linked_subdirectory_writes_the_files_into_the_new_one() {
    let f = b::fixture("fw-a2-2");
    let k = b::kernel(&f);
    b::lock_and_sync(&k, &f.proj, &b::manifest("vendor", b::HARNESS));
    let skill = f.proj.join(".agents/skills/harness");
    let elsewhere = f.base.join("elsewhere");
    fs::create_dir_all(&elsewhere).unwrap();
    fs::copy(skill.join("scripts/run.sh"), elsewhere.join("run.sh")).unwrap();
    fs::remove_dir_all(skill.join("scripts")).unwrap();
    symlink(&elsewhere, skill.join("scripts")).unwrap();

    let plan = k
        .plan_drift(&f.proj, "harness", DriftChoice::Discard)
        .unwrap();
    k.apply(&plan).unwrap();
    assert!(
        !fs::symlink_metadata(skill.join("scripts"))
            .unwrap()
            .file_type()
            .is_symlink()
    );
    assert_eq!(b::read(&skill.join("scripts/run.sh")), "echo one\n");
    assert_eq!(b::read(&elsewhere.join("run.sh")), "echo one\n");
    assert!(k.drift_report(&f.proj, None).unwrap().is_empty());
}

// ───────────── a1-8：预览之后又改了，什么都不许写 ─────────────

#[test]
fn promote_is_stale_before_anything_is_written_when_the_copy_changes() {
    for (name, mode, change) in [
        ("fw-a1-8-edit", "vendor", "edit"),
        ("fw-a1-8-add", "vendor", "add"),
        ("fw-a1-8-mode", "vendor", "mode"),
        ("fw-a1-8-link", "link", "edit"),
    ] {
        let f = b::fixture(name);
        let k = b::kernel(&f);
        b::lock_and_sync(&k, &f.proj, &b::manifest(mode, b::HARNESS));
        let skill = fs::canonicalize(f.proj.join(".agents/skills/harness")).unwrap();
        b::write(
            &skill.join("SKILL.md"),
            &format!("{}agent line\n", b::SKILL),
        );
        let plan = k
            .plan_drift(&f.proj, "harness", DriftChoice::Promote)
            .unwrap();
        match change {
            "edit" => b::write(&skill.join("SKILL.md"), &format!("{}later\n", b::SKILL)),
            "add" => b::write(&skill.join("later.md"), "later\n"),
            _ => fs::set_permissions(
                skill.join("scripts/run.sh"),
                fs::Permissions::from_mode(0o644),
            )
            .unwrap(),
        }
        let objects = b::objects(&f);
        let index = fs::read(f.home.index_db()).unwrap();
        let git_objects = b::git(&f.mine, &["count-objects"]);
        let before = b::tree(&f, &objects);
        let records = k.log(&Default::default()).unwrap().len();
        let snapshots = count_files(&f.home.root().join("snapshots"));

        let error = k.apply(&plan).unwrap_err();
        assert!(matches!(error, Error::StalePlan(_)), "{name}: {error:?}");
        assert_eq!(b::objects(&f), objects, "{name}");
        assert_eq!(fs::read(f.home.index_db()).unwrap(), index, "{name}");
        assert_eq!(b::git(&f.mine, &["count-objects"]), git_objects, "{name}");
        assert_eq!(b::tree(&f, &objects), before, "{name}");
        assert_eq!(k.log(&Default::default()).unwrap().len(), records, "{name}");
        assert_eq!(
            count_files(&f.home.root().join("snapshots")),
            snapshots,
            "{name}"
        );
    }
}

fn count_files(dir: &Path) -> usize {
    fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| {
            if e.path().is_dir() {
                count_files(&e.path())
            } else {
                1
            }
        })
        .sum()
}

// ───────────── a2-7：分支没挪成，索引里不留那个提交 ─────────────

fn indexed_commits(f: &b::Fixture) -> Vec<String> {
    Library::open(&f.home)
        .unwrap()
        .entries()
        .unwrap()
        .into_iter()
        .flat_map(|e| e.versions)
        .filter_map(|v| v.commit)
        .collect()
}

#[test]
fn a_failed_branch_move_leaves_no_orphan_commit_in_the_library_index() {
    let f = b::fixture("fw-a2-7");
    let k = b::kernel(&f);
    b::lock_and_sync(&k, &f.proj, &b::manifest("vendor", b::HARNESS));
    b::write(
        &f.proj.join(".agents/skills/harness/SKILL.md"),
        &format!("{}agent line\n", b::SKILL),
    );
    let plan = k
        .plan_drift(&f.proj, "harness", DriftChoice::Promote)
        .unwrap();
    b::write(&f.mine.join("README.md"), "moved\n");
    b::commit_all(&f.mine, "someone else");
    let before = indexed_commits(&f);
    k.apply(&plan).unwrap_err();
    assert_eq!(indexed_commits(&f), before);

    // 成功时照样记上新提交。
    let plan = k
        .plan_drift(&f.proj, "harness", DriftChoice::Promote)
        .unwrap();
    k.apply(&plan).unwrap();
    let head = b::git(&f.mine, &["rev-parse", "HEAD"]);
    assert!(indexed_commits(&f).contains(&head));
}

// ───────────── a2-5：哈希没对上的内容不随计划入库 ─────────────

#[test]
fn content_that_fails_the_hash_check_is_not_ingested_with_the_plan() {
    let f = b::fixture("fw-a2-5");
    b::write(
        &f.mine.join("good/SKILL.md"),
        "---\nname: good\n---\ngood\n",
    );
    b::commit_all(&f.mine, "good");
    let k = b::kernel(&f);
    let skills = format!("{}\ngood = {{ source = \"local:mine\" }}", b::HARNESS);
    b::write(
        &f.proj.join("fangcun.toml"),
        &b::manifest("vendor", &skills),
    );
    k.apply(&k.plan_lock(&f.proj).unwrap()).unwrap();
    // 换一台机器的样子：资产库里没有，锁里的提交取不到，来源目录已经变了。
    let locked = b::lock(&f.proj).skills["harness"].clone();
    let text = b::read(&f.proj.join("fangcun.lock")).replace(
        locked.commit.as_deref().unwrap(),
        "0123456789012345678901234567890123456789",
    );
    b::write(&f.proj.join("fangcun.lock"), &text);
    let _ = fs::remove_dir_all(f.home.library_dir());
    let _ = fs::remove_file(f.home.index_db());
    b::write(
        &f.mine.join("harness/SKILL.md"),
        &format!("{}rewritten\n", b::SKILL),
    );

    let plan = k.plan_sync(&f.proj).unwrap();
    assert!(
        plan.notes.iter().any(|n| n.text.contains("对不上")),
        "{:?}",
        plan.notes
    );
    k.apply(&plan).unwrap();
    let names: Vec<String> = Library::open(&f.home)
        .unwrap()
        .entries()
        .unwrap()
        .into_iter()
        .map(|e| e.name)
        .collect();
    assert_eq!(names, ["good"]);
    assert_eq!(b::objects(&f).len(), 1);
}

// ───────────── a2-3：本机来源绑定 ─────────────

fn sources_text(f: &c::Fixture) -> String {
    fs::read_to_string(f.fangcun().sources_file()).unwrap_or_default()
}

fn linked_skill(f: &c::Fixture, repo: &Path) -> std::path::PathBuf {
    c::skill(&repo.join("foo"), "foo", "body");
    // 来源目录按最近的 `.git` 认。
    c::git(repo, &["init", "-q"]);
    let root = f.project_dir("demo");
    fs::create_dir_all(root.join(".agents/skills")).unwrap();
    symlink(repo.join("foo"), root.join(".agents/skills/foo")).unwrap();
    root
}

#[test]
fn a_refused_directory_is_not_recorded_as_a_local_source() {
    let f = c::Fixture::new("fw-a2-3-forbidden");
    let root = linked_skill(&f, &f.home.join(".config/my-skills"));
    let kernel = f.kernel(&[]);
    let plan = kernel.plan_init(&root, true, Some(SyncMode::Link)).unwrap();
    kernel.apply(&plan).unwrap();
    assert!(
        !sources_text(&f).contains("my-skills"),
        "{}",
        sources_text(&f)
    );
    assert!(!c::read(&root.join("fangcun.toml")).contains("local:my-skills"));
}

#[test]
fn a_new_directory_replaces_a_same_named_source_that_is_gone() {
    let f = c::Fixture::new("fw-a2-3-moved");
    let repo = f.base.join("new/my-skills");
    let root = linked_skill(&f, &repo);
    c::write(
        &f.fangcun().sources_file(),
        &format!(
            "[local]\nmy-skills = \"{}\"\n",
            f.base.join("old/my-skills").display()
        ),
    );
    let kernel = f.kernel(&[]);
    let plan = kernel.plan_init(&root, true, Some(SyncMode::Link)).unwrap();
    kernel.apply(&plan).unwrap();
    assert!(
        c::read(&root.join("fangcun.toml")).contains("local:my-skills"),
        "{:?}",
        plan.notes
    );
    assert!(
        sources_text(&f).contains("new/my-skills"),
        "{}",
        sources_text(&f)
    );
}

// ───────────── a2-4：oauth 里只有像密钥的才算明文 ─────────────

const HEADER: &str = "Bearer fixwrite-header-0123456789abcdef";
const REFRESH: &str = "fixwrite-refresh-0123456789";

#[test]
fn public_oauth_fields_do_not_block_later_writes() {
    let f = c::Fixture::new("fw-a2-4");
    let root = f.project("demo", "\"claude-code\"", SyncMode::Link);
    c::write(
        &root.join(".mcp.json"),
        &format!(
            r#"{{ "mcpServers": {{ "remote": {{ "type": "http", "url": "https://example.invalid/mcp",
  "headers": {{ "Authorization": "{HEADER}" }},
  "oauth": {{ "clientId": "my-app", "authServerMetadataUrl": "https://auth.example.invalid/x",
             "tokenEndpoint": "https://auth.example.invalid/token", "refreshToken": "{REFRESH}" }} }} }} }}"#
        ),
    );
    let kernel = f.kernel(&[&root]);
    let id = format!("secret:mcp:{}:remote", root.display());
    let plan = kernel.plan_secret_migrate(&id, &[]).unwrap();
    assert!(!plan.blocked, "{:?}", plan.notes);
    kernel.apply(&plan).unwrap();

    // 之后每次改写 ~/.claude.json 都要留得下快照。
    let personal = f.home.join(".claude.json");
    let text = c::read(&personal).replacen('{', "{\n  \"theme\": \"dark\",", 1);
    c::write(&personal, &text);
    c::write(
        &root.join("fangcun.toml"),
        &format!(
            "{}\n[mcp.local-tool]\ncommand = \"npx\"\n",
            c::read(&root.join("fangcun.toml"))
        ),
    );
    c::write(
        &root.join("fangcun.local.toml"),
        "[mcp.mine]\ncommand = \"npx\"\n",
    );
    let kernel = f.kernel(&[&root]);
    kernel.apply(&kernel.plan_lock(&root).unwrap()).unwrap();
    let sync = kernel.plan_sync(&root).unwrap();
    assert!(!sync.blocked, "{:?}", sync.notes);
    assert!(
        sync.changes
            .iter()
            .any(|ch| ch.path.ends_with(".claude.json")),
        "{:?}",
        sync.changes
    );
    kernel.apply(&sync).unwrap();
    let state = f.state_text();
    assert!(!state.contains(REFRESH) && !state.contains("fixwrite-header"));
}

// ───────────── a2-6：活动记录读不了时停下 ─────────────

#[test]
fn an_unreadable_journal_is_an_error_and_stops_writes() {
    let f = c::Fixture::new("fw-a2-6");
    let root = f.project("demo", "\"claude-code\"", SyncMode::Vendor);
    c::skill(&f.home.join("code/repo/foo"), "foo", "body");
    c::write(
        &f.fangcun().sources_file(),
        &format!(
            "[local]\nrepo = \"{}\"\n",
            f.home.join("code/repo").display()
        ),
    );
    c::write(
        &root.join("fangcun.toml"),
        "[project]\ntargets = [\"claude-code\"]\nmode = \"vendor\"\n\n[skills]\nfoo = { source = \"local:repo\" }\n",
    );
    let kernel = f.kernel(&[&root]);
    let plan = kernel.plan_lock(&root).unwrap();
    let records = f.fangcun().journal_dir().join("records.jsonl");
    fs::set_permissions(&records, fs::Permissions::from_mode(0o000)).unwrap();
    let lock_before = fs::read(root.join("fangcun.lock")).ok();

    let fresh = f.kernel(&[&root]);
    let log = fresh.log(&Default::default());
    let skipped = fresh.journal_skipped_lines();
    let applied = kernel.apply(&plan);
    fs::set_permissions(&records, fs::Permissions::from_mode(0o644)).unwrap();

    assert!(matches!(log, Err(Error::Io { .. })), "{log:?}");
    assert!(skipped.is_err(), "{skipped:?}");
    assert!(applied.is_err(), "读不了活动记录时不该写入");
    assert_eq!(fs::read(root.join("fangcun.lock")).ok(), lock_before);
    // 恢复可读后照常写。
    kernel.apply(&kernel.plan_lock(&root).unwrap()).unwrap();
}
