//! 第二轮审查修复 FIX2-WRITE。假密钥只用来比对，断言失败时不打印内容。

mod w1b_common;
mod w1c_common;

use std::fs;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::Path;

use fangcun_core::Error;
use fangcun_core::global::GlobalItemRef;
use fangcun_core::kernel::GlobalRemoveScope;
use fangcun_core::library::{Library, Origin};
use fangcun_core::materializer::ChangePlan;
use fangcun_core::materializer::drift::DriftChoice;
use fangcun_core::model::{AssetKind, SyncMode};
use fangcun_core::secrets::SecretStore as _;
use w1b_common as b;
use w1c_common as c;

fn mode_of(path: &Path) -> u32 {
    fs::metadata(path).unwrap().permissions().mode() & 0o777
}

/// 目录里直接子项的实际名字（大小写照盘上记的）。
fn names(dir: &Path) -> Vec<String> {
    let mut out: Vec<String> = fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    out.sort();
    out
}

/// 只改大小写的改名：经一个中间名字，两种盘上都成立。
fn rename_case(dir: &Path, from: &str, to: &str) {
    let tmp = dir.join("renaming.tmp");
    fs::rename(dir.join(from), &tmp).unwrap();
    fs::rename(tmp, dir.join(to)).unwrap();
}

// ───────────── 1：写回源仓库的提交清单预览后变了就作废 ─────────────

fn promote_with_ignore(before: &str, after: &str, name: &str) {
    let f = b::fixture(name);
    b::write(&f.mine.join(".gitignore"), before);
    b::commit_all(&f.mine, "ignore");
    let k = b::kernel(&f);
    b::lock_and_sync(&k, &f.proj, &b::manifest("vendor", b::HARNESS));
    let copy = f.proj.join(".agents/skills/harness");
    b::write(&copy.join("SKILL.md"), &format!("{}agent line\n", b::SKILL));
    b::write(&copy.join("notes.log"), "mine only\n");
    let plan = k
        .plan_drift(&f.proj, "harness", DriftChoice::Promote)
        .unwrap();
    // 忽略规则在 skill 目录外面，这一项的工作区仍是干净的。
    b::write(&f.mine.join(".gitignore"), after);
    let head = b::git(&f.mine, &["rev-parse", "HEAD"]);
    let skill_before = b::read(&f.mine.join("harness/SKILL.md"));
    let snapshots = f.home.snapshots_dir();
    let count = |dir: &Path| fs::read_dir(dir).map(|d| d.count()).unwrap_or(0);
    let taken = (count(&snapshots), count(&snapshots.join("objects")));
    let err = k.apply(&plan).unwrap_err();
    assert!(matches!(err, Error::StalePlan(_)), "{err:?}");
    assert_eq!(b::git(&f.mine, &["rev-parse", "HEAD"]), head);
    assert_eq!(b::read(&f.mine.join("harness/SKILL.md")), skill_before);
    assert!(!f.mine.join("harness/notes.log").exists());
    assert_eq!(
        (count(&snapshots), count(&snapshots.join("objects"))),
        taken,
        "留快照之前就该停下"
    );
}

#[test]
fn promote_is_stale_when_an_ignored_file_stops_being_ignored() {
    promote_with_ignore("*.log\n", "*.tmp\n", "f2-1-unignored");
}

#[test]
fn promote_is_stale_when_a_new_file_becomes_ignored() {
    promote_with_ignore("*.tmp\n", "*.log\n", "f2-1-ignored");
}

// ───────────── 2：只改大小写的改名 ─────────────

fn cased(name: &str) -> (b::Fixture, fangcun_core::Kernel) {
    let f = b::fixture(name);
    b::write(&f.mine.join("harness/Sub/file.txt"), "one\n");
    b::write(&f.mine.join("harness/Sub/Deep/leaf.txt"), "leaf\n");
    b::commit_all(&f.mine, "sub");
    let k = b::kernel(&f);
    b::lock_and_sync(&k, &f.proj, &b::manifest("vendor", b::HARNESS));
    (f, k)
}

fn tracked(f: &b::Fixture) -> Vec<String> {
    b::git(
        &f.mine,
        &["ls-tree", "-r", "--name-only", "HEAD", "harness"],
    )
    .lines()
    .map(str::to_owned)
    .collect()
}

fn assert_written_back(f: &b::Fixture, dir: &str, file: &str) {
    let source = f.mine.join("harness");
    assert!(
        names(&source).contains(&dir.to_owned()),
        "{:?}",
        names(&source)
    );
    assert!(
        names(&source.join(dir)).contains(&file.to_owned()),
        "{:?}",
        names(&source.join(dir))
    );
    assert_eq!(b::read(&source.join(dir).join(file)), "one\n");
    let all = tracked(f);
    assert!(all.contains(&format!("harness/{dir}/{file}")), "{all:?}");
}

#[test]
fn promote_writes_back_a_directory_renamed_only_by_case() {
    let (f, k) = cased("f2-2-dir");
    let copy = f.proj.join(".agents/skills/harness");
    rename_case(&copy, "Sub", "sub");
    let plan = k
        .plan_drift(&f.proj, "harness", DriftChoice::Promote)
        .unwrap();
    k.apply(&plan).unwrap();
    assert_written_back(&f, "sub", "file.txt");
    assert_eq!(b::read(&f.mine.join("harness/sub/Deep/leaf.txt")), "leaf\n");
    assert!(!tracked(&f).iter().any(|p| p.starts_with("harness/Sub/")));
}

#[test]
fn promote_writes_back_a_renamed_directory_with_a_renamed_file() {
    let (f, k) = cased("f2-2-both");
    let copy = f.proj.join(".agents/skills/harness");
    rename_case(&copy, "Sub", "sub");
    fs::rename(copy.join("sub/file.txt"), copy.join("sub/other.txt")).unwrap();
    let plan = k
        .plan_drift(&f.proj, "harness", DriftChoice::Promote)
        .unwrap();
    k.apply(&plan).unwrap();
    assert_written_back(&f, "sub", "other.txt");
}

#[test]
fn a_failed_case_only_promote_puts_the_source_names_back() {
    let (f, k) = cased("f2-2-undo");
    let copy = f.proj.join(".agents/skills/harness");
    rename_case(&copy, "Sub", "sub");
    let plan = k
        .plan_drift(&f.proj, "harness", DriftChoice::Promote)
        .unwrap();
    b::write(&f.mine.join("README.md"), "moved\n");
    b::commit_all(&f.mine, "someone else");
    k.apply(&plan).unwrap_err();
    let source = f.mine.join("harness");
    assert!(
        names(&source).contains(&"Sub".to_owned()),
        "{:?}",
        names(&source)
    );
    assert!(!names(&source).contains(&"sub".to_owned()));
    assert_eq!(names(&source.join("Sub")), ["Deep", "file.txt"]);
    assert_eq!(b::read(&source.join("Sub/file.txt")), "one\n");
    assert_eq!(b::read(&source.join("Sub/Deep/leaf.txt")), "leaf\n");
}

#[test]
fn discarding_case_only_renames_keeps_every_file_and_can_be_rolled_back() {
    let (f, k) = cased("f2-2-discard");
    let copy = f.proj.join(".agents/skills/harness");
    rename_case(&copy, "Sub", "sub");
    rename_case(&copy.join("docs"), "ref.md", "REF.md");
    let plan = k
        .plan_drift(&f.proj, "harness", DriftChoice::Discard)
        .unwrap();
    let applied = k.apply(&plan).unwrap();
    assert!(
        names(&copy).contains(&"Sub".to_owned()),
        "{:?}",
        names(&copy)
    );
    assert_eq!(b::read(&copy.join("Sub/file.txt")), "one\n");
    assert_eq!(b::read(&copy.join("Sub/Deep/leaf.txt")), "leaf\n");
    assert_eq!(names(&copy.join("docs")), ["ref.md"]);

    let back = k.plan_rollback_record(&applied.record).unwrap();
    k.apply(&back).unwrap();
    assert!(
        names(&copy).contains(&"sub".to_owned()),
        "{:?}",
        names(&copy)
    );
    assert_eq!(b::read(&copy.join("sub/file.txt")), "one\n");
    assert_eq!(b::read(&copy.join("sub/Deep/leaf.txt")), "leaf\n");
    assert_eq!(names(&copy.join("docs")), ["REF.md"]);
    assert_eq!(b::read(&copy.join("docs/REF.md")), "ref\n");
}

#[test]
fn syncing_an_upstream_case_only_rename_keeps_the_files() {
    let (f, k) = cased("f2-2-sync");
    b::git(&f.mine, &["mv", "harness/Sub", "harness/tmp"]);
    b::git(&f.mine, &["mv", "harness/tmp", "harness/sub"]);
    b::write(
        &f.mine.join("harness/SKILL.md"),
        &format!("{}two\n", b::SKILL),
    );
    b::commit_all(&f.mine, "rename");
    k.apply(&k.plan_lock(&f.proj).unwrap()).unwrap();
    k.apply(&k.plan_sync(&f.proj).unwrap()).unwrap();
    let copy = f.proj.join(".agents/skills/harness");
    assert!(
        names(&copy).contains(&"sub".to_owned()),
        "{:?}",
        names(&copy)
    );
    assert_eq!(b::read(&copy.join("sub/file.txt")), "one\n");
    assert_eq!(b::read(&copy.join("sub/Deep/leaf.txt")), "leaf\n");
}

#[test]
fn promote_can_swap_a_file_and_a_directory_across_a_case_change() {
    let (f, k) = cased("f2-2-swap");
    b::write(&f.mine.join("harness/Plain"), "plain\n");
    b::commit_all(&f.mine, "plain");
    k.apply(&k.plan_lock(&f.proj).unwrap()).unwrap();
    k.apply(&k.plan_sync(&f.proj).unwrap()).unwrap();
    let copy = f.proj.join(".agents/skills/harness");
    fs::remove_dir_all(copy.join("Sub")).unwrap();
    b::write(&copy.join("sub"), "now a file\n");
    fs::remove_file(copy.join("Plain")).unwrap();
    b::write(&copy.join("plain/inner.txt"), "now a directory\n");
    let plan = k
        .plan_drift(&f.proj, "harness", DriftChoice::Promote)
        .unwrap();
    k.apply(&plan).unwrap();
    let source = f.mine.join("harness");
    assert_eq!(b::read(&source.join("sub")), "now a file\n");
    assert_eq!(
        b::read(&source.join("plain/inner.txt")),
        "now a directory\n"
    );
    let found = names(&source);
    for name in ["plain", "sub"] {
        assert!(found.contains(&name.to_owned()), "{found:?}");
    }
    assert!(!found.contains(&"Sub".to_owned()) && !found.contains(&"Plain".to_owned()));
}

// ───────────── 3：拷入仓库时的软链上级与可执行位 ─────────────

fn takeover(name: &str, prepare: impl Fn(&Path)) -> std::path::PathBuf {
    let f = b::fixture(name);
    let k = b::kernel(&f);
    b::write(
        &f.proj.join("fangcun.toml"),
        &b::manifest("vendor", b::HARNESS),
    );
    k.apply(&k.plan_lock(&f.proj).unwrap()).unwrap();
    let dest = f.proj.join(".agents/skills/harness");
    prepare(&dest);
    k.apply(&k.plan_sync(&f.proj).unwrap()).unwrap();
    let kept = f.base.join("kept");
    fs::create_dir_all(&kept).unwrap();
    // 夹具销毁前把结果挪出来。
    let script = dest.join("scripts/run.sh");
    assert!(
        !fs::symlink_metadata(dest.join("scripts"))
            .unwrap()
            .file_type()
            .is_symlink(),
        "scripts 应该是实体目录"
    );
    assert_eq!(b::read(&script), "echo one\n");
    assert_eq!(mode_of(&script), 0o755);
    dest
}

#[test]
fn sync_fills_a_directory_that_replaces_a_link_to_the_same_bytes() {
    takeover("f2-3-same", |dest| {
        b::write(&dest.join("SKILL.md"), "old\n");
        b::write(&dest.join("real/run.sh"), "echo one\n");
        symlink("real", dest.join("scripts")).unwrap();
    });
}

#[test]
fn sync_fills_a_directory_that_replaces_a_link_to_other_bytes() {
    takeover("f2-3-other", |dest| {
        b::write(&dest.join("SKILL.md"), "old\n");
        b::write(&dest.join("real/run.sh"), "echo old\n");
        symlink("real", dest.join("scripts")).unwrap();
    });
}

#[test]
fn sync_restores_the_executable_bit_when_the_bytes_already_match() {
    takeover("f2-3-mode", |dest| {
        b::write(&dest.join("SKILL.md"), "old\n");
        b::write(&dest.join("scripts/run.sh"), "echo one\n");
        fs::set_permissions(
            dest.join("scripts/run.sh"),
            fs::Permissions::from_mode(0o644),
        )
        .unwrap();
    });
}

// ───────────── 4：索引在文件和提交写成之后才记 ─────────────

fn library_names(home: &fangcun_core::paths::FangcunHome) -> Vec<String> {
    Library::open(home)
        .unwrap()
        .entries()
        .unwrap()
        .into_iter()
        .map(|e| e.name)
        .collect()
}

/// 改一下权限做完再改回来。
fn with_mode<T>(path: &Path, mode: u32, run: impl FnOnce() -> T) -> T {
    let before = fs::metadata(path).unwrap().permissions();
    fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
    let out = run();
    fs::set_permissions(path, before).unwrap();
    out
}

fn removal(f: &c::Fixture, names: &[&str]) -> (fangcun_core::Kernel, ChangePlan) {
    let kernel = f.kernel(&[]);
    let items: Vec<GlobalItemRef> = names
        .iter()
        .map(|n| GlobalItemRef {
            kind: None,
            name: (*n).to_owned(),
        })
        .collect();
    let plan = kernel
        .plan_adopt_and_remove_global(GlobalRemoveScope::AllFullTools, &items)
        .unwrap();
    assert!(!plan.blocked, "{:?}", plan.notes);
    (kernel, plan)
}

#[test]
fn a_failed_apply_leaves_no_mcp_in_the_library_index() {
    let f = c::Fixture::new("f2-4-mcp");
    let config = f.home.join(".claude.json");
    c::write(
        &config,
        r#"{ "mcpServers": { "tool": { "command": "npx" } } }"#,
    );
    let (kernel, plan) = removal(&f, &["tool"]);
    let before = c::read(&config);
    with_mode(&f.home, 0o555, || kernel.apply(&plan).unwrap_err());
    assert_eq!(c::read(&config), before);
    assert!(library_names(&f.fangcun()).is_empty());
}

#[test]
fn a_failed_apply_leaves_no_skill_in_the_library_index() {
    let f = c::Fixture::new("f2-4-skill");
    let skills = f.home.join(".claude/skills");
    c::skill(&skills.join("foo"), "foo", "body");
    let (kernel, plan) = removal(&f, &["foo"]);
    with_mode(&skills, 0o555, || kernel.apply(&plan).unwrap_err());
    assert!(skills.join("foo/SKILL.md").is_file());
    assert!(library_names(&f.fangcun()).is_empty());
}

#[test]
fn a_failed_apply_leaves_no_locked_skill_in_the_library_index() {
    let f = b::fixture("f2-4-files");
    let k = b::kernel(&f);
    b::write(
        &f.proj.join("fangcun.toml"),
        &b::manifest("vendor", b::HARNESS),
    );
    let plan = k.plan_lock(&f.proj).unwrap();
    with_mode(&f.proj, 0o555, || k.apply(&plan).unwrap_err());
    assert!(library_names(&f.home).is_empty());
}

#[test]
fn one_asset_that_cannot_be_indexed_does_not_skip_the_others() {
    let f = c::Fixture::new("f2-4-rest");
    let skills = f.home.join(".claude/skills");
    for name in ["aaa", "bbb", "ccc"] {
        c::skill(&skills.join(name), name, name);
    }
    let seed = f.base.join("seed");
    c::skill(&seed, "seed", "seed");
    Library::open(&f.fangcun())
        .unwrap()
        .ingest("seed", AssetKind::Skill, &seed, &Origin::default())
        .unwrap();
    rusqlite::Connection::open(f.fangcun().index_db())
        .unwrap()
        .execute_batch(
            "CREATE TRIGGER refuse BEFORE INSERT ON assets WHEN NEW.name = 'aaa'
             BEGIN SELECT RAISE(ABORT, 'refused'); END;",
        )
        .unwrap();
    let (kernel, plan) = removal(&f, &["aaa", "bbb", "ccc"]);
    let applied = kernel.apply(&plan).unwrap();
    assert_eq!(library_names(&f.fangcun()), ["bbb", "ccc", "seed"]);
    let record = kernel
        .log(&Default::default())
        .unwrap()
        .into_iter()
        .find(|r| r.id == applied.record)
        .unwrap();
    assert!(record.summary.contains("索引没记上"), "{}", record.summary);
}

#[test]
fn a_read_only_library_index_stops_the_apply_before_any_write() {
    let f = c::Fixture::new("f2-4-readonly");
    let skills = f.home.join(".claude/skills");
    c::skill(&skills.join("foo"), "foo", "body");
    let seed = f.base.join("seed");
    c::skill(&seed, "seed", "seed");
    Library::open(&f.fangcun())
        .unwrap()
        .ingest("seed", AssetKind::Skill, &seed, &Origin::default())
        .unwrap();
    let (kernel, plan) = removal(&f, &["foo"]);
    with_mode(&f.fangcun().index_db(), 0o444, || {
        kernel.apply(&plan).unwrap_err()
    });
    assert!(skills.join("foo/SKILL.md").is_file());
}

// ───────────── 5：解析失败的临时绑定不影响后面的同名目录 ─────────────

#[test]
fn a_failed_local_source_does_not_hide_a_later_one_of_the_same_name() {
    let f = c::Fixture::new("f2-5-bound");
    let root = f.project_dir("demo");
    fs::create_dir_all(root.join(".agents/skills")).unwrap();
    // 两个仓库目录都叫 `skills`；先解析到的那个解析不了：仓库里有两份同名的，链着的那份
    // 目录名又不能写进 `path`。
    let one = f.home.join("code/one/skills");
    c::skill(&one.join("-a/aaa"), "aaa", "linked");
    c::skill(&one.join("b/aaa"), "aaa", "other");
    let two = f.home.join("code/two/skills");
    c::skill(&two.join("bbb"), "bbb", "body");
    for (repo, at, name) in [(&one, "-a/aaa", "aaa"), (&two, "bbb", "bbb")] {
        c::git(repo, &["init", "-q"]);
        symlink(repo.join(at), root.join(".agents/skills").join(name)).unwrap();
    }
    let kernel = f.kernel(&[]);
    let plan = kernel.plan_init(&root, true, Some(SyncMode::Link)).unwrap();
    assert!(
        plan.notes.iter().any(|n| n.text.starts_with("aaa：")),
        "{:?}",
        plan.notes
    );
    kernel.apply(&plan).unwrap();
    let manifest = c::read(&root.join("fangcun.toml"));
    assert!(manifest.contains("bbb"), "{:?}", plan.notes);
    let sources = c::read(&f.fangcun().sources_file());
    assert!(sources.contains("code/two/skills"), "{sources}");
    assert!(!sources.contains("code/one/skills"), "{sources}");
}

// ───────────── 6：移出全局时 TOML 配置里的请求头与 oauth 明文 ─────────────

const AUTH: &str = "Bearer fix2-auth-0123456789abcdef";
const CLIENT: &str = "fix2-client-secret-0123456789";
const ACCESS: &str = "fix2-access-token-0123456789";
const REFRESH: &str = "fix2-refresh-token-0123456789";
const QUERY: &str = "fix2-query-secret-0123456789";

fn assert_hidden(label: &str, text: &str) {
    for (i, secret) in [AUTH, CLIENT, ACCESS, REFRESH, QUERY].iter().enumerate() {
        assert!(!text.contains(secret), "{label} 里出现了第 {i} 个假密钥");
    }
}

fn remove_and_restore(name: &str, file: &str, config: &str, stored: &[(&str, &str)]) {
    let f = c::Fixture::new(name);
    let path = f.home.join(file);
    c::write(&path, config);
    let (kernel, plan) = removal(&f, &["tool"]);
    assert_hidden("计划", &serde_json::to_string(&plan).unwrap());
    let applied = kernel.apply(&plan).unwrap();
    assert!(!c::read(&path).contains("tool"), "应从全局配置移出");
    for (key, value) in stored {
        let kept = f.store.get(key).unwrap();
        assert!(
            kept.is_some_and(|v| v.expose() == *value),
            "钥匙串里应有 {key}"
        );
    }
    assert_hidden("活动记录与快照", &f.state_text());
    let record = kernel
        .log(&Default::default())
        .unwrap()
        .into_iter()
        .find(|r| r.id == applied.record)
        .unwrap();
    let kernel = f.kernel(&[]);
    let back = kernel.plan_rollback_record(&record.id).unwrap();
    assert_hidden("回滚计划", &serde_json::to_string(&back).unwrap());
    kernel.apply(&back).unwrap();
    assert!(c::read(&path) == config, "回滚应逐字节一致");
}

#[test]
fn a_global_codex_server_with_secret_headers_and_oauth_can_be_removed() {
    remove_and_restore(
        "f2-6-tables",
        ".codex/config.toml",
        &format!(
            "[mcp_servers.tool]\ncommand = \"npx\"\n\n[mcp_servers.tool.http_headers]\nAuthorization = \"{AUTH}\"\n\n[mcp_servers.tool.oauth]\nclientSecret = \"{CLIENT}\"\nclientId = \"public-id\"\n"
        ),
        &[
            ("tool-authorization", AUTH),
            ("tool-oauth-client-secret", CLIENT),
        ],
    );
}

#[test]
fn inline_toml_tables_are_read_too() {
    remove_and_restore(
        "f2-6-inline",
        ".codex/config.toml",
        &format!(
            "[mcp_servers.tool]\ncommand = \"npx\"\nheaders = {{ Authorization = \"{AUTH}\" }}\noauth = {{ accessToken = \"{ACCESS}\" }}\n"
        ),
        &[
            ("tool-authorization", AUTH),
            ("tool-oauth-accesstoken", ACCESS),
        ],
    );
}

#[test]
fn a_json_config_with_http_headers_can_be_removed() {
    remove_and_restore(
        "f2-6-json",
        ".claude.json",
        &format!(
            r#"{{
  "mcpServers": {{
    "tool": {{
      "command": "npx",
      "http_headers": {{
        "Authorization": "{AUTH}"
      }}
    }}
  }}
}}
"#
        ),
        &[("tool-authorization", AUTH)],
    );
}

#[test]
fn two_headers_with_one_name_and_different_values_block() {
    let f = c::Fixture::new("f2-6-clash");
    let path = f.home.join(".codex/config.toml");
    c::write(
        &path,
        &format!(
            "[mcp_servers.tool]\ncommand = \"npx\"\nheaders = {{ Authorization = \"{AUTH}\" }}\nhttp_headers = {{ Authorization = \"Bearer {ACCESS}\" }}\n"
        ),
    );
    let before = c::read(&path);
    let kernel = f.kernel(&[]);
    let items = [GlobalItemRef {
        kind: None,
        name: "tool".to_owned(),
    }];
    let plan = kernel
        .plan_adopt_and_remove_global(GlobalRemoveScope::AllFullTools, &items)
        .unwrap();
    assert!(plan.blocked, "{:?}", plan.notes);
    assert_hidden("计划", &serde_json::to_string(&plan).unwrap());
    assert!(kernel.apply(&plan).is_err());
    assert!(c::read(&path) == before);
}

// ───────────── 7：oauth 的其他密钥字段，体检、迁移、快照核验同一口径 ─────────────

fn oauth_config() -> String {
    format!(
        r#"{{
  "mcpServers": {{
    "gh": {{
      "command": "npx",
      "env": {{ "GITHUB_TOKEN": "{CLIENT}" }},
      "oauth": {{
        "clientId": "public-id",
        "accessToken": "{ACCESS}",
        "nested": {{ "refreshToken": "{REFRESH}" }},
        "tokenEndpoint": "https://auth.example.invalid/token?client_secret={QUERY}"
      }}
    }}
  }}
}}"#
    )
}

const OAUTH_FIELDS: [&str; 3] = [
    "oauth.accessToken",
    "oauth.nested.refreshToken",
    "oauth.tokenEndpoint",
];

#[test]
fn every_secret_oauth_field_is_found_listed_as_manual_and_left_in_place() {
    let f = c::Fixture::new("f2-7-project");
    let root = f.project("demo", "\"claude-code\"", SyncMode::Link);
    let file = root.join(".mcp.json");
    c::write(&file, &oauth_config());
    let kernel = f.kernel(&[&root]);

    let id = format!("secret:mcp:{}:gh", root.display());
    let status = kernel.secret_finding_status(&id).unwrap();
    for field in OAUTH_FIELDS {
        let item = status.iter().find(|s| s.field == field);
        assert!(item.is_some_and(|s| s.manual), "{field} 应列为手动处理");
    }
    assert!(!status.iter().any(|s| s.field.contains("clientId")));
    assert_hidden("状态", &serde_json::to_string(&status).unwrap());

    let plan = kernel.plan_secret_migrate(&id, &[]).unwrap();
    assert!(!plan.blocked, "{:?}", plan.notes);
    for field in OAUTH_FIELDS {
        assert!(
            plan.notes
                .iter()
                .any(|n| n.text.contains("需要手动处理") && n.text.contains(field)),
            "{field}：{:?}",
            plan.notes
        );
    }
    assert_hidden("计划", &serde_json::to_string(&plan).unwrap());
    kernel.apply(&plan).unwrap();
    let after: serde_json::Value = serde_json::from_str(&c::read(&file)).unwrap();
    let oauth = &after["mcpServers"]["gh"]["oauth"];
    assert!(oauth["accessToken"] == ACCESS, "oauth 不应被改");
    assert!(oauth["nested"]["refreshToken"] == REFRESH);
    assert_hidden("活动记录与快照", &f.state_text());
}

#[test]
fn the_checkup_reports_a_codex_oauth_token() {
    let f = c::Fixture::new("f2-7-checkup");
    let root = f.project("demo", "\"codex\"", SyncMode::Link);
    c::write(
        &root.join(".codex/config.toml"),
        &format!(
            "[mcp_servers.gh]\ncommand = \"npx\"\noauth = {{ refreshToken = \"{REFRESH}\" }}\n"
        ),
    );
    c::write(
        &f.home.join(".codex/config.toml"),
        &format!(
            "[projects.\"{}\"]\ntrust_level = \"trusted\"\n",
            root.display()
        ),
    );
    let kernel = f.kernel(&[&root]);
    let id = format!("secret:mcp:{}:gh", root.display());
    let status = kernel.secret_finding_status(&id).unwrap();
    assert!(
        status.iter().any(|s| s.field == "oauth.refreshToken"),
        "{status:?}"
    );
    let report = kernel.doctor().unwrap();
    let shown = serde_json::to_string(&report).unwrap();
    assert!(shown.contains("oauth.refreshToken"), "体检应报出");
    assert_hidden("体检报告", &shown);
}

// ───────────── 8：活动记录写不进时一个文件都不写 ─────────────

fn lockable(name: &str) -> (b::Fixture, fangcun_core::Kernel, ChangePlan) {
    let f = b::fixture(name);
    let k = b::kernel(&f);
    b::write(
        &f.proj.join("fangcun.toml"),
        &b::manifest("vendor", b::HARNESS),
    );
    let plan = k.plan_lock(&f.proj).unwrap();
    (f, k, plan)
}

fn assert_nothing_written(f: &b::Fixture) {
    assert!(!f.proj.join("fangcun.lock").exists());
    assert!(!f.home.snapshots_dir().exists());
}

#[test]
fn a_read_only_journal_file_stops_the_apply() {
    let (f, k, plan) = lockable("f2-8-file");
    let records = f.home.journal_dir().join("records.jsonl");
    b::write(&records, "");
    with_mode(&records, 0o444, || k.apply(&plan).unwrap_err());
    assert_nothing_written(&f);
    assert_eq!(b::read(&records), "");
}

#[test]
fn a_read_only_journal_directory_stops_the_first_apply() {
    let (f, k, plan) = lockable("f2-8-dir");
    let journal = f.home.journal_dir();
    fs::create_dir_all(&journal).unwrap();
    with_mode(&journal, 0o555, || k.apply(&plan).unwrap_err());
    assert_nothing_written(&f);
    assert_eq!(names(&journal), Vec::<String>::new());
    // 改回可写后照常写，记录落了盘。
    k.apply(&k.plan_lock(&f.proj).unwrap()).unwrap();
    assert_eq!(names(&journal), ["records.jsonl"]);
}

// ───────────── 9：记录读不了和没有记录分开 ─────────────

#[test]
fn a_journal_that_became_unreadable_is_not_served_from_the_cache() {
    let (f, k, plan) = lockable("f2-9-file");
    k.apply(&plan).unwrap();
    assert_eq!(k.log(&Default::default()).unwrap().len(), 1);
    let records = f.home.journal_dir().join("records.jsonl");
    let read = with_mode(&records, 0o000, || k.log(&Default::default()));
    assert!(matches!(read, Err(Error::Io { .. })), "{read:?}");
    assert_eq!(k.log(&Default::default()).unwrap().len(), 1);
}

#[test]
fn a_journal_directory_that_turns_unreadable_is_not_an_empty_journal() {
    let f = b::fixture("f2-9-dir");
    let k = b::kernel(&f);
    let journal = f.home.journal_dir();
    fs::create_dir_all(&journal).unwrap();
    assert!(k.log(&Default::default()).unwrap().is_empty());
    let read = with_mode(&journal, 0o000, || k.log(&Default::default()));
    assert!(matches!(read, Err(Error::Io { .. })), "{read:?}");
    // 目录被换成了普通文件。
    fs::remove_dir(&journal).unwrap();
    fs::write(&journal, "x").unwrap();
    assert!(k.log(&Default::default()).is_err());
}
